use super::*;
use crate::arealmap::arrays::player_rows::PlayerRowMemory;
use crate::arealmap::player::event::system_area_count_20300;
use crate::arealmap::system_height::SystemHeightLocal;
use crate::arealmap::system_owner::{
    system_message_1fe00, system_secondary_message_2b0b0, SystemMessageHost,
};
use crate::arealmap::system_resource::SystemExceptionFrame;
use crate::arealmap::system_row::system_row_20310;
use crate::{oracle, property};
use proptest::prelude::*;
use std::path::PathBuf;
use std::process::Command;

const IMAGE: u32 = 0x1000_0000;
const SYSTEM: u32 = 0x4000;
const SCENE: u32 = 0x5000;
const TERRAIN: u32 = 0x6000;
const ROWS: u32 = 0x7000;
const DESCRIPTORS: u32 = 0x9000;
const EXCEPTION: u32 = 0xa000;
const CATCH: u32 = 0xb000;
const SUMMARY: u32 = 0xc000;
const DETAIL: u32 = 0xd000;

fn words(bytes: &[u8]) -> Vec<u32> {
    bytes
        .chunks(4)
        .map(|chunk| {
            let mut value = [0; 4];
            value[..chunk.len()].copy_from_slice(chunk);
            u32::from_le_bytes(value)
        })
        .collect()
}

struct Host {
    mode: u32,
    corners: [u32; 24],
    serial: u32,
    height_calls: u32,
    allocations: Vec<(u32, u32)>,
    caught: Option<Vec<u32>>,
    events: Vec<u32>,
}

impl SystemMessageHost for Host {
    fn query_scene(&mut self, _: &mut Heap, _: u32, _: u32, _: u32, _: u32, _: u32) -> u32 {
        unreachable!()
    }
    fn get_world(&mut self, _: &mut Heap, _: u32) -> u32 {
        unreachable!()
    }
    fn get_queue(&mut self, _: &mut Heap, _: u32) -> u32 {
        unreachable!()
    }
    fn process_error(&mut self, _: &mut Heap, _: u32, _: u32) -> u32 {
        unreachable!()
    }
}

fn fixture(mode: u32) -> (Heap, Host) {
    let mut heap = Heap::default();
    let mut system = vec![0; 0x2ac / 4];
    system[0] = IMAGE + 0x39810;
    system[0x10 / 4] = SCENE;
    system[0x18 / 4] = TERRAIN;
    system[0x30 / 4] = ROWS;
    system[0x1c4 / 4] = DESCRIPTORS;
    let counts = [0, 1, 3, 2, 1, 2, 1, 1, 2, 1, 2, 1, 0];
    let vertices = [
        [0, 0, 0],
        [2, 0, 0],
        [3, 0, 2],
        [1, 2, 0],
        [2, 0, 0],
        [2, 2, 0],
        [0, 0, 0],
        [1, 0, 0],
        [3, 1, 0],
        [2, 0, 0],
        [1, 2, 0],
        [2, 0, 0],
    ];
    system[0x28 / 4] = counts[mode as usize];
    system[0x3c / 4] = counts[mode as usize];
    system[0x1bc / 4] = if mode == 0 { 0 } else { 3 };
    system[0x1c0 / 4] = if mode == 0 { 0 } else { 2 };
    if mode == 10 {
        system[0x1bc / 4] = u32::MAX;
        system[0x1c0 / 4] = u32::MAX;
    }
    if mode == 11 {
        system[0x1bc / 4] = 1;
        system[0x1c0 / 4] = 1;
    }
    heap.blocks.insert(SYSTEM, system);
    let mut table = vec![0; 7];
    table[5] = IMAGE + 0x20300;
    table[6] = IMAGE + 0x20310;
    heap.blocks.insert(IMAGE + 0x39810, table);
    heap.blocks
        .insert(IMAGE + 0x39340, vec![0, 0, IMAGE + 0x42d0]);
    heap.blocks.insert(SCENE, vec![0x5100]);
    let mut table = vec![0; 11];
    table[10] = 0x5200;
    heap.blocks.insert(0x5100, table);
    heap.blocks.insert(TERRAIN, vec![0x6100]);
    let mut table = vec![0; 9];
    table[8] = 0x6200;
    heap.blocks.insert(0x6100, table);
    let mut rows = vec![0; 4 * 0x78 / 4];
    for i in 0..4 {
        let row = &mut rows[i * (0x78 / 4)..(i + 1) * (0x78 / 4)];
        row[1] = 0xe000 + i as u32 * 0x100;
        row[2] = vertices[mode as usize][if i < 3 { i } else { 0 }];
        row[3] = 0xf000 + i as u32 * 0x100;
        row[0x64 / 4] = IMAGE + 0x39340;
        row[0x74 / 4] = 16;
        let mut record = vec![0; 9];
        record[8] = u32::from(i % 2 == 0);
        heap.blocks.insert(row[1], record);
        let mut points = vec![0; 12];
        for j in 0..4 {
            points[j * 3] = 0x3f80_0000 + i as u32 * 0x100000 + j as u32 * 0x10000;
            points[j * 3 + 1] = 0xbf80_0000 + i as u32 * 0x100000 + j as u32 * 0x10000;
        }
        heap.blocks.insert(row[3], points);
    }
    heap.blocks.insert(ROWS, rows);
    let mut descriptors = vec![0; 64];
    if mode != 0 && mode != 6 {
        let hits = [1, if mode == 7 { 20 } else { 2 }, 3, 4, 5, 6];
        for (slot, value) in descriptors.iter_mut().zip(hits) {
            *slot = value << 22;
        }
    }
    if mode == 6 {
        descriptors[0] = 1 << 22;
    }
    heap.blocks.insert(DESCRIPTORS, descriptors);
    for (address, length) in [(EXCEPTION, 66), (CATCH, 66), (SUMMARY, 64), (DETAIL, 64)] {
        heap.blocks.insert(address, vec![0; length]);
    }
    for address in [IMAGE + 0x3d264, IMAGE + 0x3d2a8] {
        heap.blocks.insert(address, words(b"oracle allocation\0"));
    }
    heap.blocks.insert(IMAGE + 0x394fc, vec![0x3f40_0000]);
    let mut corners = [
        0xc3160000, 0xc2c80000, 0xc1200000, 0x43160000, 0xc2c80000, 0xc1200000, 0xc3160000,
        0x42c80000, 0xc1200000, 0x43160000, 0x42c80000, 0xc1200000, 0xc3160000, 0xc2c80000,
        0x41200000, 0x43160000, 0xc2c80000, 0x41200000, 0xc3160000, 0x42c80000, 0x41200000,
        0x43160000, 0x42c80000, 0x41200000,
    ];
    if mode == 3 {
        corners[0] = 0x7fc0_1234;
        corners[4] = 0x7f80_0001;
        corners[8] = 0x8000_0000;
    }
    if mode == 9 {
        corners[0] = 0x8000_0000;
        corners[3] = 0;
        corners[6] = 1;
        corners[11] = 0x7f80_0000;
    }
    if mode == 11 {
        corners.fill(0x3f80_0000);
    }
    (
        heap,
        Host {
            mode,
            corners,
            serial: 0,
            height_calls: 0,
            allocations: Vec::new(),
            caught: None,
            events: Vec::new(),
        },
    )
}

impl PlayerRowMemory for Host {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, site: u32) -> u32 {
        let serial = self.serial;
        self.serial += 1;
        let fail = (self.mode == 4 && serial == 0)
            || ((self.mode == 5 || self.mode == 6) && serial == 1)
            || (self.mode == 7 && serial == 2);
        if fail {
            self.events.extend([4, site, bytes, 0]);
            return 0;
        }
        let address = 0x10000 + serial * 0x10000;
        heap.blocks
            .insert(address, vec![0xcccc_cccc; (bytes / 4) as usize]);
        self.allocations.push((address, bytes));
        self.events.extend([4, site, bytes, address]);
        address
    }

    fn delete(&mut self, heap: &mut Heap, address: u32, site: u32) -> u32 {
        let index = self
            .allocations
            .iter()
            .position(|&(id, _)| id == address)
            .unwrap();
        let (_, bytes) = self.allocations.remove(index);
        self.events.extend([5, site, address, bytes / 4]);
        self.events.extend(heap.blocks.remove(&address).unwrap());
        0x1234_5678
    }
}

impl SystemHeightHost for Host {
    fn height_log(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        rva: u32,
        receiver: u32,
        argument: u32,
        site: u32,
    ) -> u32 {
        self.events.extend([3, site, rva, receiver, argument]);
        IMAGE + 0x43420
    }

    fn terrain_height(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        terrain: u32,
        method: u32,
        local: &mut SystemHeightLocal,
        site: u32,
    ) -> u32 {
        assert_eq!((terrain, method), (TERRAIN, 0x6200));
        self.events.extend([2, site, terrain, method, 2]);
        self.events.extend(local.words);
        local.tail[2] = Some(0x3f00_0000 + self.height_calls * 0x10000);
        self.height_calls += 1;
        u32::from(self.mode != 8)
    }
}

impl SystemRebuildHost for Host {
    fn area_count(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        system: u32,
        method: u32,
        _: u32,
    ) -> u32 {
        assert_eq!(method, IMAGE + 0x20300);
        system_area_count_20300(heap, system)
    }

    fn area_row(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        system: u32,
        method: u32,
        index: u32,
        _: u32,
    ) -> u32 {
        assert_eq!(method, IMAGE + 0x20310);
        system_row_20310(
            heap,
            stack,
            system,
            index,
            IMAGE,
            &mut |heap, stack, rva, stream, arg, site| {
                self.height_log(heap, stack, rva, stream, arg, site)
            },
        )
    }

    fn log(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        rva: u32,
        stream: u32,
        arg: u32,
        site: u32,
    ) -> u32 {
        self.height_log(heap, stack, rva, stream, arg, site)
    }
}

impl SystemExceptionFormatHost for Host {
    fn format_2e460(
        &mut self,
        heap: &mut Heap,
        destination: u32,
        format: u32,
        arguments: &[u32],
        site: u32,
    ) {
        self.events
            .extend([7, site, destination, format, arguments.len() as u32]);
        self.events.extend_from_slice(arguments);
        let text: &[u8] = match site {
            0x2ca21 => b"summary\0",
            0x2ca4c => {
                self.caught = Some(
                    (0..263)
                        .map(|i| u32::from(heap.byte(CATCH + i, site)))
                        .collect(),
                );
                b"detail\0"
            }
            _ => panic!("unexpected format call {site:#x}"),
        };
        for i in 0..256 {
            heap.set_byte(
                destination + i,
                text.get(i as usize).copied().unwrap_or(0),
                site,
            );
        }
    }
}

impl SystemBoundsHost for Host {
    fn query_bounds(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        scene: u32,
        method: u32,
        kind: u32,
        corners: &mut [u32; 24],
        site: u32,
    ) -> u32 {
        assert_eq!((scene, method, kind), (SCENE, 0x5200, 2));
        self.events.extend([1, site, scene, method, kind]);
        *corners = self.corners;
        if self.mode == 11 {
            0
        } else {
            0xdead_beef
        }
    }

    fn reset_format(&mut self, _: &mut Heap, _: &mut X87Stack, owner: u32, site: u32) {
        self.events.extend([6, site, owner]);
    }
}

fn case_words(case: u32, request: Option<&[u32; 74]>) -> Vec<u32> {
    let mut result = Vec::new();
    let mode = case % 12;
    let (mut heap, mut host) = fixture(mode);
    if let Some(request) = request {
        host.corners.copy_from_slice(&request[2..26]);
        for i in 0..4 {
            heap.blocks
                .get_mut(&(0xf000 + i * 0x100))
                .unwrap()
                .copy_from_slice(&request[26 + i as usize * 12..38 + i as usize * 12]);
        }
    }
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x3fc0_0000);
    stack.fld_m32(0xc010_0000);
    let call = SystemMessageCall {
        image: IMAGE,
        exception: EXCEPTION,
        catch: SystemExceptionFrame {
            object: CATCH,
            summary: SUMMARY,
            detail: DETAIL,
        },
        corners: [0; 24],
    };
    let eax = if case < 12 {
        system_message_1fe00(
            &mut heap,
            &mut stack,
            SYSTEM,
            4,
            0x1234_0000 + mode,
            call,
            &mut host,
        )
    } else {
        system_secondary_message_2b0b0(
            &mut heap,
            &mut stack,
            SYSTEM + 4,
            4,
            0x1234_0000 + mode,
            call,
            &mut host,
        )
    }
    .unwrap();
    result.extend([case, eax, u32::from(host.caught.is_some())]);
    if host.caught.is_some() {
        result.extend([0; 23]);
    } else {
        result.extend([0x007f, u32::from(stack.status), u32::from(stack.tags)]);
        for bytes in stack.st.as_flattened().chunks_exact(4) {
            result.push(u32::from_le_bytes(bytes.try_into().unwrap()));
        }
    }
    for address in [SYSTEM, ROWS, DESCRIPTORS] {
        result.extend_from_slice(&heap.blocks[&address]);
    }
    for base in [0xe000, 0xf000] {
        for i in 0..4 {
            result.extend_from_slice(&heap.blocks[&(base + i * 0x100)]);
        }
    }
    result.extend(host.corners);
    if let Some(caught) = host.caught {
        result.extend(caught);
    }
    result.push(host.allocations.len() as u32);
    for (address, bytes) in host.allocations {
        result.extend([address, bytes / 4]);
        result.extend_from_slice(&heap.blocks[&address]);
    }
    result.push(host.events.len() as u32);
    result.extend(host.events);
    result
}

fn result_words() -> Vec<u32> {
    (0..24).flat_map(|case| case_words(case, None)).collect()
}

const REQUEST_BYTES: usize = 74 * 4;
const REPLY_BYTES: usize = 4096 * 4;

fn axis() -> impl Strategy<Value = (i32, i32, u8)> {
    (
        -8192_i32..=8192,
        prop_oneof![
            Just(0),
            Just(1),
            Just(49),
            Just(50),
            Just(99),
            Just(100),
            Just(101),
            0_i32..=2048,
        ],
        0_u8..16,
    )
}

fn grid_packet(
    mode: u32,
    secondary: bool,
    axes: Vec<(i32, i32, u8)>,
    order: u8,
    mut seed: u32,
) -> Vec<u8> {
    let mut request = [0_u32; 74];
    request[0] = mode;
    request[1] = u32::from(secondary);
    let bounds: [(i32, i32); 3] = std::array::from_fn(|axis| {
        let (low, span, fraction) = axes[axis];
        let low = low * 16 + i32::from(fraction);
        (low, low + span * 16)
    });
    let bits = |fixed: i32| (fixed as f32 * 0.0625).to_bits();
    for corner in 0..8 {
        for (axis, &(low, high)) in bounds.iter().enumerate() {
            let high_corner = ((corner ^ usize::from(order)) & (1 << axis)) != 0;
            request[2 + corner * 3 + axis] = bits(if high_corner { high } else { low });
        }
    }
    for row in 0..4 {
        for vertex in 0..4 {
            for (axis, &(low, high)) in bounds.iter().enumerate() {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let fraction = (seed >> 28) as i32;
                request[26 + row * 12 + vertex * 3 + axis] =
                    bits(low + (high - low) * fraction / 16);
            }
        }
    }
    let mut packet: Vec<u8> = request.into_iter().flat_map(u32::to_le_bytes).collect();
    packet.resize(REQUEST_BYTES + REPLY_BYTES, 0);
    packet
}

fn run_grid_packet(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST_BYTES + REPLY_BYTES);
    let request: [u32; 74] =
        std::array::from_fn(|i| u32::from_le_bytes(packet[i * 4..i * 4 + 4].try_into().unwrap()));
    let result = case_words(request[0] + 12 * request[1], Some(&request));
    assert!(result.len() * 4 <= REPLY_BYTES);
    let reply = &mut packet[REQUEST_BYTES..];
    reply.fill(0);
    for (chunk, value) in reply.chunks_exact_mut(4).zip(result) {
        chunk.copy_from_slice(&value.to_le_bytes());
    }
    0
}

#[test]
#[ignore = "requires the verified GOG ArealMap.dll and x86 System bounds oracle"]
fn generated_grids_match_native() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let oracle = std::env::var_os("FPARKAN_AREALMAP_SYSTEM_BOUNDS_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-system-bounds.exe")
        });
    let mode = prop_oneof![
        Just(1_u32),
        Just(2),
        Just(4),
        Just(5),
        Just(6),
        Just(7),
        Just(8),
        Just(11)
    ];
    property::compare(
        "ArealMap.dll RVA 0x1fe00, valid System bounds grids",
        property::seed(0x1fe00),
        1024,
        (
            mode,
            any::<bool>(),
            proptest::collection::vec(axis(), 3),
            0_u8..8,
            any::<u32>(),
        ),
        |(mode, secondary, axes, order, seed)| grid_packet(mode, secondary, axes, order, seed),
        |inputs| {
            let mut command = Command::new(&oracle);
            command
                .arg(root.join("ArealMap.dll"))
                .arg("--property")
                .current_dir(&root);
            oracle::standalone_results(command, REQUEST_BYTES, REPLY_BYTES, inputs)
        },
        run_grid_packet,
    );
}

#[test]
fn bounds_rebuilds_heights_and_handles_allocation_failure() {
    assert!(!result_words().is_empty());
}

#[test]
#[ignore = "requires the verified GOG ArealMap.dll and x86 System bounds oracle"]
fn bounds_matches_native() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let oracle = std::env::var_os("FPARKAN_AREALMAP_SYSTEM_BOUNDS_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-system-bounds.exe")
        });
    let native = Command::new(oracle)
        .arg(root.join("ArealMap.dll"))
        .current_dir(&root)
        .output()
        .expect("launch native System bounds oracle");
    assert!(
        native.status.success(),
        "native oracle: {} {}",
        native.status,
        String::from_utf8_lossy(&native.stderr)
    );
    assert_eq!(native.stdout.len() % 4, 0);
    let expected: Vec<u32> = native
        .stdout
        .chunks_exact(4)
        .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
        .collect();
    let actual = result_words();
    if let Some(index) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
        let start = index.saturating_sub(8);
        let end = (index + 9).min(actual.len()).min(expected.len());
        panic!("native System bounds word {index:#x}: expected {:08x}, got {:08x}; expected {:08x?}, actual {:08x?}",
            expected[index], actual[index], &expected[start..end], &actual[start..end]);
    }
    assert_eq!(actual.len(), expected.len());
}
