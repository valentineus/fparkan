use super::*;
use crate::{oracle, property};
use proptest::prelude::*;

mod nested;

const IMAGE: u32 = CALL.image;
const POLYGONS: u32 = 0x10000;
const FIRST: u32 = 0x20000;
const SECOND: u32 = 0x30000;
const NESTED: u32 = 0x40000;
const OWNERS: u32 = 0x50000;
const DESC: u32 = 0x60000;
const LIST: u32 = 0x70000;
const RAW: u32 = 0x80000;
const LINKS: u32 = 0x90000;
const OVERLAP: u32 = 0xa0000;
const REQUEST: usize = 56 * 4;
const RESPONSE: usize = (90 + 640 * 5 + 257) * 4;

struct PositionHost {
    request: [u32; 56],
    events: Vec<[u32; 5]>,
    next: u32,
}

impl PositionHost {
    fn event(&mut self, event: [u32; 5]) {
        self.events.push(event);
    }

    fn index(object: u32) -> u32 {
        (object - OBJECT_BASE) / 0x100
    }

    fn field(&self, index: u32, field: usize) -> u32 {
        self.request[8 + index as usize * 12 + field]
    }
}

impl PlayerRowMemory for PositionHost {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, _: u32) -> u32 {
        let at = self.next;
        self.next += 0x1000;
        assert!(bytes <= 0x1000);
        assert!(heap
            .blocks
            .insert(at, vec![GUARD; bytes.div_ceil(4) as usize])
            .is_none());
        at
    }

    fn delete(&mut self, heap: &mut Heap, address: u32, _: u32) -> u32 {
        assert!(heap.blocks.remove(&address).is_some());
        0
    }
}

impl SystemAreaLinkHost for PositionHost {
    fn get_queue_5230(&mut self, _: &mut Heap, site: u32) -> u32 {
        self.event([1, site, 0, 0, 0]);
        QUEUE
    }

    fn class_objects_7a00(
        &mut self,
        _: &mut Heap,
        _: u32,
        class: u32,
        count: &mut u32,
        site: u32,
    ) -> u32 {
        *count = if self.request[0] == 2 {
            0
        } else {
            self.request[7]
        };
        self.event([2, site, class, *count, 0]);
        OBJECTS
    }

    fn link_query(&mut self, _: &mut Heap, object: u32, iid: u32, out: &mut u32, site: u32) -> u32 {
        let index = Self::index(object);
        let mask = if iid == 0x303 { 2 } else { 4 };
        let success = u32::from(self.field(index, 0) & mask != 0);
        self.event([3, site, index, iid, success]);
        *out = if success != 0 { object } else { 0 };
        success
    }

    fn link_id(&mut self, _: &mut Heap, object: u32, site: u32) -> u32 {
        let index = Self::index(object);
        let id = self.field(index, 1);
        self.event([4, site, index, id, 0]);
        id
    }

    fn link_count(&mut self, _: &mut Heap, object: u32, site: u32) -> u32 {
        let index = Self::index(object);
        let count = self.field(index, 2);
        self.event([5, site, index, count, 0]);
        count
    }

    fn link_item(&mut self, _: &mut Heap, object: u32, item: u32, site: u32) -> u32 {
        let index = Self::index(object);
        self.event([6, site, index, item, 0]);
        ITEM_BASE + (index * 3 + item) * 4
    }

    fn link_position(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        object: u32,
        item: u32,
        out: &mut [u32; 4],
        site: u32,
    ) {
        let index = Self::index(object);
        assert!(item < 3);
        self.event([7, site, index, item, 0]);
        *out = [
            self.field(index, 3 + item as usize * 3),
            self.field(index, 4 + item as usize * 3),
            0,
            self.field(index, 5 + item as usize * 3),
        ];
    }

    fn link_log(&mut self, _: &mut Heap, rva: u32, receiver: u32, arg: u32, site: u32) -> u32 {
        self.event([8, site, rva, receiver, arg]);
        receiver
    }
}

fn rectangle(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<u32> {
    [x0, y0, 0.0, x1, y0, 0.0, x1, y1, 0.0, x0, y1, 0.0]
        .map(f32::to_bits)
        .to_vec()
}

fn setup(request: [u32; 56]) -> (Heap, X87Stack, PositionHost) {
    let mut heap = Heap::default();
    heap.blocks.insert(SYSTEM, vec![0; 0x1d0 / 4]);
    heap.blocks.insert(ROWS, vec![0; 3 * 0x78 / 4]);
    heap.blocks.insert(SCRATCH, vec![0; 4]);
    heap.blocks.insert(QUEUE, vec![0]);
    heap.blocks.insert(CALL.exception, vec![0; 66]);
    heap.blocks
        .insert(IMAGE + 0x3d0c0, vec![0x11223344, 0x55667788]);
    heap.blocks.insert(IMAGE + 0x42fc8, vec![0; 12]);
    for (offset, value) in [
        (0, IMAGE + 0x39810),
        (0x28, 3),
        (0x30, ROWS),
        (0x1a4, 20.0f32.to_bits()),
        (0x1a8, 20.0f32.to_bits()),
        (0x1b0, 0.05f32.to_bits()),
        (0x1b4, 0.05f32.to_bits()),
        (0x1bc, 1),
        (0x1c0, 1),
        (0x1c4, DESC),
        (0x1c8, LIST),
    ] {
        heap.set_word(SYSTEM + offset, value, 0);
    }
    heap.blocks.insert(DESC, vec![request[3] << 22]);
    let candidates = [request[4] & 3, (request[4] >> 2) & 3, (request[4] >> 4) & 3];
    heap.blocks.insert(
        LIST,
        vec![candidates[0] | (candidates[1] << 16), candidates[2]],
    );
    for (i, bounds) in [
        (1.0, 1.0, 9.0, 9.0),
        (7.0, 1.0, 15.0, 9.0),
        (1.0, 10.0, 19.0, 19.0),
    ]
    .into_iter()
    .enumerate()
    {
        let i = i as u32;
        let row = ROWS + i * 0x78;
        construct_system_area_29900(&mut heap, row, IMAGE);
        let raw = RAW + i * 0x100;
        let links = LINKS + i * 0x100;
        let poly = POLYGONS + i * 0x100;
        heap.blocks.insert(raw, vec![0; 9]);
        heap.set_word(raw + 0x20, 1, 0);
        heap.blocks.insert(links, vec![u32::MAX; 8]);
        heap.blocks
            .insert(poly, rectangle(bounds.0, bounds.1, bounds.2, bounds.3));
        for (offset, value) in [(4, raw), (8, 4), (0xc, poly), (0x10, links)] {
            heap.set_word(row + offset, value, 0);
        }
        if request[5] & (1 << i) != 0 {
            let owner = OWNERS + i * 0x100;
            let first = FIRST + i * 0x1000;
            let overlap = OVERLAP + i * 0x1000;
            let second = SECOND + i * 0x1000;
            heap.blocks.insert(owner, vec![0; 0x68 / 4]);
            heap.blocks.insert(first, vec![0; 2 * 0xa0 / 4]);
            heap.blocks.insert(overlap, vec![0; 2 * 0x14 / 4]);
            heap.blocks.insert(second, vec![0; 2 * 0x14 / 4]);
            heap.set_word(row + 0x4c, owner, 0);
            let overlap_count = if request[5] & (8 << i) != 0 { 2 } else { 0 };
            for (offset, value) in [
                (0x34, 2),
                (0x3c, first),
                (0x48, overlap_count),
                (0x50, overlap),
                (0x5c, 2),
                (0x64, second),
            ] {
                heap.set_word(owner + offset, value, 0);
            }
            for j in 0..2 {
                heap.set_word(first + j * 0xa0 + 0x10, 4, 0);
                heap.set_word(first + j * 0xa0 + 0x14, NESTED + j * 0x100, 0);
                heap.set_word(overlap + j * 0x14 + 4, 4, 0);
                heap.set_word(overlap + j * 0x14 + 0xc, NESTED + (j + 4) * 0x100, 0);
                heap.set_word(second + j * 0x14 + 4, 4, 0);
                heap.set_word(second + j * 0x14 + 0xc, NESTED + (j + 2) * 0x100, 0);
            }
        }
    }
    for (i, bounds) in [
        (2.0, 2.0, 4.0, 4.0),
        (4.0, 4.0, 6.0, 6.0),
        (3.0, 3.0, 5.0, 5.0),
        (6.0, 6.0, 8.0, 8.0),
        (3.0, 3.0, 4.0, 4.0),
        (5.0, 5.0, 6.0, 6.0),
    ]
    .into_iter()
    .enumerate()
    {
        heap.blocks.insert(
            NESTED + i as u32 * 0x100,
            rectangle(bounds.0, bounds.1, bounds.2, bounds.3),
        );
    }
    heap.blocks.insert(
        OBJECTS,
        (0..4u32)
            .map(|i| {
                if request[8 + i as usize * 12] & 1 != 0 {
                    OBJECT_BASE + i * 0x100
                } else {
                    0
                }
            })
            .collect(),
    );
    heap.blocks
        .insert(ITEM_BASE, (0..4u32).flat_map(|_| 0..3u32).collect());
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(1.5f32.to_bits());
    (
        heap,
        stack,
        PositionHost {
            request,
            events: Vec::new(),
            next: 0x30000000,
        },
    )
}

fn setup_neighbor(request: [u32; 56]) -> (Heap, X87Stack, PositionHost) {
    let mut heap = Heap::default();
    heap.blocks.insert(SYSTEM, vec![0; 0x40 / 4]);
    heap.blocks.insert(SCRATCH, vec![0; 4]);
    heap.set_word(SYSTEM + 0x30, ROWS, 0);
    heap.blocks.insert(ROWS, vec![0; 2 * 0x78 / 4]);
    heap.blocks.insert(QUEUE, vec![0]);
    heap.blocks.insert(CALL.exception, vec![0; 66]);
    heap.blocks
        .insert(IMAGE + 0x3d0c0, vec![0x11223344, 0x55667788]);
    heap.blocks.insert(RAW, vec![0; 9]);
    heap.blocks.insert(RAW + 0x100, vec![0; 9]);
    heap.blocks.insert(LINKS, vec![1, 0, 1, 1]);
    heap.blocks.insert(OWNERS, vec![0; 0x80 / 4]);
    heap.blocks.insert(FIRST, vec![0; 2 * 0xa0 / 4]);
    heap.blocks.insert(SECOND, vec![0; 2 * 0x14 / 4]);
    heap.blocks.insert(OVERLAP, vec![request[4], request[5]]);
    for i in 0..2 {
        let row = ROWS + i * 0x78;
        construct_system_area_29900(&mut heap, row, IMAGE);
        heap.set_word(row + 4, RAW + i * 0x100, 0);
        let raw = RAW + i * 0x100;
        heap.set_word(raw, request[6 + i as usize * 2], 0);
        heap.set_word(raw + 4, request[7 + i as usize * 2], 0);
        heap.set_word(raw + 8, request[20 + i as usize], 0);
        heap.set_word(raw + 0x20, if i == 0 { 1 } else { request[14] }, 0);
        let child = FIRST + i * 0xa0;
        for j in 0..3 {
            let value = if j < 2 {
                request[10 + i as usize * 2 + j]
            } else {
                request[22 + i as usize]
            };
            heap.set_word(child + 4 + j as u32 * 4, value, 0);
        }
        let group = SECOND + i * 0x14;
        heap.set_word(group + 4, request[2 + i as usize], 0);
        heap.set_word(group + 0xc, OVERLAP + i * 4, 0);
    }
    heap.set_word(ROWS + 8, request[15], 0);
    heap.set_word(ROWS + 0x10, LINKS, 0);
    if request[1] != 0 {
        heap.set_word(ROWS + 0x78 + 0x4c, OWNERS, 0);
        heap.set_word(OWNERS + 0x3c, FIRST, 0);
        heap.set_word(OWNERS + 0x78, SECOND, 0);
    }
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(1.5f32.to_bits());
    (
        heap,
        stack,
        PositionHost {
            request,
            events: Vec::new(),
            next: 0x30000000,
        },
    )
}

fn rust_result(packet: &mut [u8]) -> u32 {
    if word(packet, 0) == 3 {
        return nested::result(packet);
    }
    let request: [u32; 56] = std::array::from_fn(|i| word(packet, i * 4));
    let (mut heap, mut stack, mut host) = if request[0] == 2 {
        setup_neighbor(request)
    } else {
        setup(request)
    };
    let mut result = [0u32; 90 + 640 * 5];
    if request[0] == 0 {
        let reference = crate::arealmap::system_position::system_reference_24110(
            &mut heap,
            &mut stack,
            SYSTEM,
            [request[1], request[2]],
            IMAGE,
            &mut host,
        );
        result[..2].copy_from_slice(&reference);
    } else {
        let index = if request[0] == 2 { 0 } else { request[6] };
        let row = ROWS + index * 0x78;
        let out = link_system_area_23240(
            &mut heap, &mut stack, SYSTEM, index, SCRATCH, CALL, &mut host,
        )
        .unwrap();
        result[2] = u32::from(out != 0);
        for (i, offset) in [
            0x28, 0x2c, 0x30, 0x34, 0x38, 0x3c, 0x40, 0x44, 0x54, 0x58, 0x5c,
        ]
        .into_iter()
        .enumerate()
        {
            let value = heap.word(row + offset, 0);
            result[11 + i] = if offset == 0x44 || offset == 0x5c {
                u32::from(value != 0)
            } else {
                value
            };
        }
        let length = heap.word(row + 0x54, 0);
        let data = heap.word(row + 0x5c, 0);
        for i in 0..length * 4 {
            result[22 + i as usize] = heap.word(data + i * 4, 0);
        }
    }
    result[3] = heap.word(IMAGE + 0x3d0c0, 0);
    result[4] = heap.word(IMAGE + 0x3d0c4, 0);
    result[5] = u32::from(stack.status);
    result[6] = u32::from(stack.tags);
    for (i, bytes) in stack.st[0].chunks(4).enumerate() {
        let mut word = [0u8; 4];
        word[..bytes.len()].copy_from_slice(bytes);
        result[7 + i] = u32::from_le_bytes(word);
    }
    result[10] = host.events.len() as u32;
    assert!(host.events.len() <= 640);
    for (i, event) in host.events.into_iter().enumerate() {
        result[90 + i * 5..95 + i * 5].copy_from_slice(&event);
    }
    for (dest, value) in packet[REQUEST..].chunks_exact_mut(4).zip(result) {
        dest.copy_from_slice(&value.to_le_bytes());
    }
    0
}

fn command() -> Command {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let exe = std::env::var_os("FPARKAN_AREALMAP_LINK_POSITION_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap_link_position.exe")
        });
    let mut command = Command::new(exe);
    command.arg(root.join("ArealMap.dll"));
    command
}

fn packet(request: [u32; 56]) -> Vec<u8> {
    let mut packet = vec![0; REQUEST + RESPONSE];
    for (dest, value) in packet[..REQUEST].chunks_exact_mut(4).zip(request) {
        dest.copy_from_slice(&value.to_le_bytes());
    }
    packet
}

fn fixed_requests() -> Vec<[u32; 56]> {
    let mut requests = Vec::new();
    for (x, y, owners) in [
        (0.0f32, 0.0f32, 9),
        (1.0, 1.0, 0),
        (2.5, 2.5, 9),
        (3.5, 3.5, 9),
        (5.5, 5.5, 9),
        (4.5, 4.5, 9),
        (4.5, 3.5, 9),
        (8.5, 8.5, 9),
        (21.0, 21.0, 9),
    ] {
        let mut request = [0; 56];
        request[..8].copy_from_slice(&[0, x.to_bits(), y.to_bits(), 1, 0, owners, 0, 0]);
        requests.push(request);
    }
    for flags in [[0, 1, 1], [1, 1, 0]] {
        let mut request = [0; 56];
        request[..8].copy_from_slice(&[1, 0, 0, 1, 0, 0, 0, 1]);
        request[8..11].copy_from_slice(&[7, 42, 3]);
        for i in 0..3 {
            let x = if flags == [0, 1, 1] && i == 0 {
                21.0f32
            } else {
                1.0f32
            };
            request[11 + i * 3..14 + i * 3].copy_from_slice(&[x.to_bits(), x.to_bits(), flags[i]]);
        }
        requests.push(request);
    }
    // The fourth slot exists even when the first three object slots are null.
    let mut request = [0; 56];
    request[..8].copy_from_slice(&[1, 0, 0, 0, 0, 0, 0, 4]);
    request[44..47].copy_from_slice(&[5, u32::MAX, 0]);
    requests.push(request);
    requests
}

fn neighbor_request(aux: u32, counts: [u32; 2], children: [u32; 2], edges: u32) -> [u32; 56] {
    let mut request = [0; 56];
    request[..16].copy_from_slice(&[
        2,
        aux,
        counts[0],
        counts[1],
        children[0],
        children[1],
        3.0f32.to_bits(),
        4.0f32.to_bits(),
        8.0f32.to_bits(),
        9.0f32.to_bits(),
        6.0f32.to_bits(),
        7.0f32.to_bits(),
        11.0f32.to_bits(),
        12.0f32.to_bits(),
        1,
        edges,
    ]);
    request
}

fn neighbor_requests() -> Vec<[u32; 56]> {
    vec![
        neighbor_request(0, [0, 0], [0, 0], 2),
        neighbor_request(1, [0, 2], [0, 1], 2),
        neighbor_request(1, [1, 1], [0, 0], 2),
        neighbor_request(1, [1, 1], [0, 1], 2),
        neighbor_request(1, [2, 1], [1, 1], 2),
        neighbor_request(1, [1, 1], [1, 0], 1),
    ]
}

#[test]
fn neighbor_links_keep_first_target_and_report_conflicts() {
    let requests = neighbor_requests();
    let expected = [
        0xffff_fff1,
        0,
        0x0000_fff2,
        0x0000_fff2,
        0x0001_fff2,
        0x0001_fff2,
    ];
    for (request, expected) in requests.into_iter().zip(expected) {
        let mut packet = packet(request);
        rust_result(&mut packet);
        let count = word(&packet, REQUEST + 19 * 4);
        if expected == 0 {
            assert_eq!(count, 0);
        } else {
            assert_eq!(count, 1);
            assert_eq!(word(&packet, REQUEST + 22 * 4), expected);
        }
    }
}

#[test]
fn unsupported_link_tables_preserve_neighbor_scratch_without_publishing() {
    for (request, site, record_header) in [
        (neighbor_request(0, [0, 0], [0, 0], 1), 0x234ce, 0xffff_fff1),
        (neighbor_request(1, [1, 1], [0, 1], 1), 0x2344f, 0x0000_fff2),
    ] {
        let (mut heap, mut stack, mut host) = setup_neighbor(request);
        heap.set_word(ROWS + 0x50, 0x1234, 0);
        let tags = stack.tags;
        let top = stack.status & 0x3800;
        let result = super::super::neighbor::primary_neighbor(
            &mut heap,
            &mut stack,
            ROWS,
            0,
            ROWS + 0x78,
            1,
            LINKS,
            0,
            SCRATCH,
            CALL,
            &mut host,
        );
        assert_eq!(result, Err(LinkError::Unported(site)));
        assert_eq!(heap.word(SCRATCH, 0), record_header);
        assert_eq!(heap.word(SCRATCH + 4, 0), 1);
        assert_ne!(heap.word(SCRATCH + 12, 0), 0);
        assert_eq!(stack.tags, tags);
        assert_eq!(stack.status & 0x3800, top);
        assert!(host.events.is_empty());
    }
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the x86 position oracle"]
fn neighbor_links_match_original() {
    let inputs: Vec<_> = neighbor_requests().into_iter().map(packet).collect();
    let original = oracle::standalone_results(command(), REQUEST, RESPONSE, &inputs);
    for (index, (input, (_, expected))) in inputs.iter().zip(original).enumerate() {
        let mut actual = input.clone();
        rust_result(&mut actual);
        if let Some(offset) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
            panic!(
                "neighbor {index}, offset {offset:#x}, original {:02x}, Rust {:02x}",
                expected[offset], actual[offset]
            );
        }
    }
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the x86 position oracle"]
fn neighbor_links_match_original_property() {
    let bits = prop_oneof![
        5 => proptest::sample::select(vec![0.0f32, -0.0, 1.0, -1.0, 2.0, 30.0, 100.0].into_iter().map(f32::to_bits).collect::<Vec<_>>()),
        2 => (-10000i32..=10000).prop_map(|v| (v as f32 / 17.0).to_bits()),
        1 => proptest::sample::select(vec![0x7fc00000, 0x7f800000, 0xff800000, 1]),
    ];
    property::compare(
        "ArealMap.dll RVA 0x23240 nested neighbor",
        property::seed(0x23304),
        1024,
        (
            any::<bool>(),
            0u32..=2,
            0u32..=2,
            0u32..2,
            0u32..2,
            0u32..=2,
            bits.clone(),
            bits.clone(),
            bits.clone(),
            bits,
        ),
        |(aux, a, b, ca, cb, n, x, y, tx, ty)| {
            let mut request = neighbor_request(u32::from(aux), [a, b], [ca, cb], n);
            request[6..10].copy_from_slice(&[x, y, tx, ty]);
            request[10..14].copy_from_slice(&[tx, ty, x, y]);
            packet(request)
        },
        |inputs| oracle::standalone_results(command(), REQUEST, RESPONSE, inputs),
        rust_result,
    );
}

#[test]
fn fixed_position_and_multiple_item_results() {
    let requests = fixed_requests();
    let expected = [
        0xfffffff0, 0xfffffff1, 0x0000fff2, 0x0000fff9, 0x0001fff9, 0x0001fff2, 0x0000fffa,
        0xfffffff8, 0xfffffff0,
    ];
    for (request, expected) in requests.iter().zip(expected) {
        let mut packet = packet(*request);
        rust_result(&mut packet);
        assert_eq!(word(&packet, REQUEST), expected);
        assert_eq!(
            word(&packet, REQUEST + 4),
            if expected == 0xfffffff0 { u32::MAX } else { 0 }
        );
    }
    for (request, indices) in requests[9..].iter().zip([[1, 2], [0, 1]]) {
        let mut packet = packet(*request);
        rust_result(&mut packet);
        assert_eq!(word(&packet, REQUEST + 19 * 4), 2);
        for (i, index) in indices.into_iter().enumerate() {
            assert_eq!(
                word(&packet, REQUEST + (22 + i * 4) * 4),
                0xfff3 | (index << 16)
            );
        }
    }
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the x86 position oracle"]
fn fixed_positions_and_multiple_items_match_original() {
    let inputs: Vec<_> = fixed_requests().into_iter().map(packet).collect();
    let original = oracle::standalone_results(command(), REQUEST, RESPONSE, &inputs);
    for (index, (input, (_, expected))) in inputs.iter().zip(original).enumerate() {
        let mut actual = input.clone();
        rust_result(&mut actual);
        if let Some(offset) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
            panic!(
                "fixed position {index}, offset {offset:#x}, original {:02x}, Rust {:02x}",
                expected[offset], actual[offset]
            );
        }
    }
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the x86 position oracle"]
fn position_and_class_three_match_original_property() {
    let point = prop_oneof![
        5 => proptest::sample::select(vec![0.0f32, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 15.0, 19.0, 20.0, -0.1, 20.1, -0.2, 20.2].into_iter().map(f32::to_bits).collect::<Vec<_>>()),
        2 => (0..=2000u32).prop_map(|x| (x as f32 / 100.0).to_bits()),
        1 => proptest::sample::select(vec![0x80000000, 0x7fc00000, 0x7f800000, 0xff800000]),
    ];
    let position = (point.clone(), point.clone(), 0u32..4);
    let object = (
        0u32..8,
        prop_oneof![Just(u32::MAX), any::<u32>()],
        prop_oneof![Just(0), Just(1), Just(2), Just(3), Just(u32::MAX)],
        proptest::collection::vec(position, 3),
    );
    property::compare(
        "ArealMap.dll RVA 0x23240/0x20370/0x24110",
        property::seed(0x23240),
        1024,
        (
            any::<bool>(),
            point.clone(),
            point,
            0u32..=3,
            0u32..64,
            0u32..64,
            0u32..3,
            0u32..=4,
            proptest::collection::vec(object, 4),
        ),
        |(link, x, y, count, candidates, owners, index, object_count, objects)| {
            let mut request = [0; 56];
            request[..8].copy_from_slice(&[
                u32::from(link),
                x,
                y,
                count,
                candidates,
                if link { owners & !(1 << index) } else { owners },
                index,
                object_count,
            ]);
            // A packed two-bit value of three is not a valid row index.
            for i in 0..3 {
                if (request[4] >> (i * 2)) & 3 == 3 {
                    request[4] &= !(3 << (i * 2));
                }
            }
            for (i, (flags, id, n, positions)) in objects.into_iter().enumerate() {
                let start = 8 + i * 12;
                request[start..start + 3].copy_from_slice(&[flags, id, n]);
                for (j, (x, y, z)) in positions.into_iter().enumerate() {
                    request[start + 3 + j * 3..start + 6 + j * 3].copy_from_slice(&[x, y, z]);
                }
            }
            packet(request)
        },
        |inputs| oracle::standalone_results(command(), REQUEST, RESPONSE, inputs),
        rust_result,
    );
}
