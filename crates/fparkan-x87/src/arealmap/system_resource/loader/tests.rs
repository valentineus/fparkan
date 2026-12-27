use super::*;
use crate::arealmap::arrays::player_rows::PlayerRowMemory;
use crate::arealmap::arrays::system_areas::SystemAreaMemory;
use crate::arealmap::system_labels::{AreaReference, LabelError};
use std::path::PathBuf;
use std::process::Command;

const IMAGE: u32 = 0x1000_0000;
const SYSTEM: u32 = 0x4000;
const LIBRARY: u32 = 0x5000;
const TABLE: u32 = 0x5100;
const DIRECTORY: u32 = 0x6000;
const PAYLOAD: u32 = 0x10_0000;
const QUEUE: u32 = 0x7300;
const CALL: SystemLoadCall = SystemLoadCall {
    rows: PlayerRowCall {
        image: IMAGE,
        exception: 0x8000,
        seh: 0,
    },
    grid_exception: 0x8200,
    cursor_slot: 0x7000,
    log_number_slot: 0x7004,
    link_scratch: 0x7100,
    label_scratch: 0x7200,
    exception_frame: SystemExceptionFrame {
        object: 0x8500,
        summary: 0x8700,
        detail: 0x8b00,
    },
};

struct Host {
    raw: Vec<u8>,
    next: u32,
    events: Vec<(u32, u32)>,
    open: bool,
    fail_grid: bool,
}

impl Host {
    fn allocate_block(&mut self, heap: &mut Heap, bytes: u32, site: u32) -> u32 {
        self.events.push((site, bytes));
        let address = self.next;
        self.next += (bytes + 0xfff) & !0xfff;
        assert!(heap
            .blocks
            .insert(address, vec![0xa5a5_a5a5; bytes.div_ceil(4) as usize])
            .is_none());
        address
    }

    fn free_block(&mut self, heap: &mut Heap, address: u32, site: u32) -> u32 {
        self.events.push((site, address));
        assert!(heap.blocks.remove(&address).is_some());
        0
    }
}

impl PlayerRowMemory for Host {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, site: u32) -> u32 {
        self.allocate_block(heap, bytes, site)
    }

    fn delete(&mut self, heap: &mut Heap, address: u32, site: u32) -> u32 {
        self.free_block(heap, address, site)
    }
}

impl SystemAreaMemory for Host {
    fn release_aux(&mut self, _: &mut Heap, _: u32, _: u32, _: u32, site: u32) -> u32 {
        panic!("unexpected auxiliary release at {site:#x}")
    }
}

impl SystemResourceHost for Host {
    fn open_map(&mut self, _: &mut Heap, name: u32, site: u32) -> u32 {
        self.events.push((site, name));
        if self.open {
            LIBRARY
        } else {
            0
        }
    }

    fn find_type(&mut self, _: &mut Heap, _: u32, _: u32, kind: u32, site: u32) -> u32 {
        self.events.push((site, kind));
        0
    }

    fn data(&mut self, _: &mut Heap, _: u32, _: u32, _: u32, _: u32, site: u32) -> u32 {
        self.events.push((site, 0));
        1
    }

    fn directory(&mut self, _: &mut Heap, _: u32, _: u32, site: u32) -> u32 {
        self.events.push((site, DIRECTORY));
        DIRECTORY
    }

    fn malloc_payload(&mut self, heap: &mut Heap, bytes: u32, site: u32) -> u32 {
        self.events.push((site, bytes));
        assert!(heap
            .blocks
            .insert(PAYLOAD, vec![0; bytes.div_ceil(4) as usize])
            .is_none());
        PAYLOAD
    }

    fn free_payload(&mut self, heap: &mut Heap, payload: u32, site: u32) {
        self.free_block(heap, payload, site);
    }

    fn copy_entry(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: u32,
        destination: u32,
        site: u32,
    ) -> u32 {
        self.events.push((site, destination));
        heap.bytes_mut(destination, site)[..self.raw.len()].copy_from_slice(&self.raw);
        1
    }

    fn close_map(&mut self, heap: &mut Heap, library: u32, _: u32, site: u32) {
        self.free_block(heap, library, site);
    }

    fn release_configuration(&mut self, _: &mut Heap, _: u32, _: u32, site: u32) {
        panic!("unexpected configuration release at {site:#x}")
    }

    fn log_stream(&mut self, _: &mut Heap, _: &mut X87Stack, _: u32, _: u32, site: u32) -> u32 {
        self.events.push((site, 0));
        0x9000
    }

    fn log_string(&mut self, _: &mut Heap, _: &mut X87Stack, _: u32, value: u32, site: u32) {
        self.events.push((site, value));
    }

    fn process_error(&mut self, _: &mut Heap, message: u32, site: u32) {
        self.events.push((site, message));
    }
}

impl SystemGridHost for Host {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, site: u32) -> u32 {
        if self.fail_grid {
            self.events.push((site, bytes));
            0
        } else {
            self.allocate_block(heap, bytes, site)
        }
    }

    fn delete(&mut self, heap: &mut Heap, address: u32, site: u32) {
        self.free_block(heap, address, site);
    }

    fn process_error(&mut self, _: &mut Heap, message: u32, site: u32) {
        self.events.push((site, message));
    }
}

impl SystemAreaLinkHost for Host {
    fn get_queue_5230(&mut self, _: &mut Heap, site: u32) -> u32 {
        self.events.push((site, QUEUE));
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
        self.events.push((site, class));
        *count = 0;
        0
    }
}

impl SystemLabelHost for Host {
    fn zone_owner_21020(
        &mut self,
        _: &mut Heap,
        _: u32,
        _: u32,
        site: u32,
    ) -> Result<u32, LabelError> {
        panic!("unexpected registered zone at {site:#x}")
    }

    fn query_zone_303(
        &mut self,
        _: &mut Heap,
        _: u32,
        _: u32,
        _: &mut u32,
        site: u32,
    ) -> Result<u32, LabelError> {
        panic!("unexpected zone query at {site:#x}")
    }

    fn zone_field(
        &mut self,
        _: &mut Heap,
        _: u32,
        _: u32,
        _: u32,
        _: AreaReference,
        site: u32,
    ) -> Result<u32, LabelError> {
        panic!("unexpected zone field at {site:#x}")
    }

    fn log_stream(&mut self, _: &mut Heap, _: u32, _: u32, site: u32) -> u32 {
        self.events.push((site, 0));
        0x9000
    }

    fn log_string(&mut self, _: &mut Heap, _: u32, text: u32, site: u32) {
        self.events.push((site, text));
    }
}

impl SystemLoadHost for Host {
    fn reset_format_2ce40(&mut self, _: &mut Heap, owner: u32, site: u32) {
        self.events.push((site, owner));
    }

    fn log_text_2ced0(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        stream: u32,
        text: u32,
        site: u32,
    ) -> u32 {
        self.events.push((site, text));
        stream + 1
    }

    fn log_number_2cfe0(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        stream: u32,
        number_slot: u32,
        site: u32,
    ) -> u32 {
        assert_eq!(stream, 0x9001);
        assert_eq!(number_slot, CALL.log_number_slot);
        self.events.push((site, heap.word(number_slot, site)));
        stream + 1
    }
}

impl SystemExceptionFormatHost for Host {
    fn format_2e460(&mut self, _: &mut Heap, _: u32, format: u32, _: &[u32], site: u32) {
        self.events.push((site, format));
    }
}

fn fixture(raw: Vec<u8>, count: u32) -> (Heap, Host) {
    let mut heap = Heap::default();
    heap.blocks.insert(SYSTEM, vec![0; 0x2ac / 4]);
    heap.blocks.insert(LIBRARY, vec![TABLE]);
    heap.blocks.insert(DIRECTORY, vec![0; 16]);
    heap.blocks.insert(CALL.cursor_slot, vec![0]);
    heap.blocks.insert(CALL.log_number_slot, vec![0]);
    heap.blocks.insert(CALL.link_scratch, vec![0; 4]);
    heap.blocks.insert(CALL.label_scratch, vec![0; 2]);
    heap.blocks.insert(QUEUE, vec![0x1234]);
    heap.blocks.insert(CALL.rows.exception, vec![0; 66]);
    heap.blocks.insert(CALL.grid_exception, vec![0; 66]);
    heap.blocks.insert(CALL.exception_frame.object, vec![0; 66]);
    heap.blocks
        .insert(CALL.exception_frame.summary, vec![0; 0xc4]);
    heap.blocks
        .insert(CALL.exception_frame.detail, vec![0; 0xc4]);
    heap.blocks.insert(IMAGE + 0x3ffcc, vec![1]);
    let table = IMAGE + 0x39ae4;
    heap.blocks.insert(
        IMAGE + 0x42fd0,
        vec![table, 0, 0, 0, 16, table, 0, 0, 0, 16],
    );
    heap.set_word(SYSTEM, IMAGE + 0x39810, 0);
    for (offset, table) in [(0x24, 0x39994), (0x38, 0x3997c), (0x1b8, 0x39928)] {
        heap.set_word(SYSTEM + offset, IMAGE + table, 0);
        if offset != 0x1b8 {
            heap.set_word(SYSTEM + offset + 0x10, 16, 0);
        }
    }
    heap.set_word(DIRECTORY + 4, count, 0);
    heap.set_word(DIRECTORY + 0xc, raw.len() as u32, 0);
    let host = Host {
        raw,
        next: 0x0400_0000,
        events: Vec::new(),
        open: true,
        fail_grid: false,
    };
    (heap, host)
}

fn synthetic() -> Vec<u8> {
    let mut raw = Vec::new();
    for (x, y) in [(1.0f32, 1.0f32), (19.0, 21.0)] {
        let mut record = vec![0u8; 0x38];
        record[0..4].copy_from_slice(&x.to_le_bytes());
        record[4..8].copy_from_slice(&y.to_le_bytes());
        record[0x20..0x24].copy_from_slice(&1u32.to_le_bytes());
        record[0x30..0x34].copy_from_slice(&3u32.to_le_bytes());
        let origin = if x == 1.0 { 0.0f32 } else { 20.0 };
        for (vx, vy) in [
            (origin, origin),
            (origin + 10.0, origin),
            (origin, origin + 10.0),
        ] {
            record.extend(vx.to_le_bytes());
            record.extend(vy.to_le_bytes());
            record.extend(0u32.to_le_bytes());
        }
        for _ in 0..3 {
            record.extend(u32::MAX.to_le_bytes());
            record.extend(0u32.to_le_bytes());
        }
        raw.extend(record);
    }
    raw.extend(1u32.to_le_bytes());
    raw.extend(1u32.to_le_bytes());
    raw.extend(0u16.to_le_bytes());
    raw
}

#[test]
fn pre_registration_composes_rows_grid_links_and_labels() {
    let raw = synthetic();
    let (mut heap, mut host) = fixture(raw.clone(), 2);
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        load_system_1e0d0(&mut heap, &mut stack, SYSTEM, 0x1234, CALL, &mut host),
        Ok(1)
    );
    assert_eq!(heap.word(SYSTEM + 0x28, 0), 2);
    assert_eq!(heap.word(SYSTEM + 0x3c, 0), 2);
    assert_eq!(heap.word(SYSTEM + 0x1bc, 0), 1);
    assert_eq!(heap.word(SYSTEM + 0x1c0, 0), 1);
    assert_eq!(heap.word(CALL.cursor_slot, 0), PAYLOAD + raw.len() as u32);
    let rows = heap.word(SYSTEM + 0x30, 0);
    assert_eq!(heap.word(rows + 4, 0), PAYLOAD);
    assert_eq!(heap.word(rows + 0x78 + 4, 0), PAYLOAD + 0x74);
    assert_ne!(heap.word(IMAGE + 0x3ffcc, 0), 1);
    assert_ne!(heap.word(PAYLOAD + 0x74, 0), 19.0f32.to_bits());
    for index in 0..2 {
        assert_eq!(heap.word(rows + index * 0x78 + 0x24, 0), index + 1);
    }
    let calls = &host.events;
    let at = calls.iter().position(|(site, _)| *site == 0x1e45a).unwrap();
    assert_eq!(
        &calls[at..at + 4],
        &[
            (0x1e45a, 0),
            (0x1e466, IMAGE + 0x3ea9c),
            (0x1e46e, 2),
            (0x1e47a, IMAGE + 0x3eaac),
        ]
    );
    assert_eq!(calls.iter().filter(|(site, _)| *site == 0x2354e).count(), 2);
    assert_eq!(calls.iter().filter(|(site, _)| *site == 0x2355d).count(), 2);
}

#[test]
fn early_returns_and_grid_exception_stop_before_linking() {
    let (mut heap, mut host) = fixture(synthetic(), 2);
    host.open = false;
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        load_system_1e0d0(&mut heap, &mut stack, SYSTEM, 1, CALL, &mut host),
        Ok(0)
    );
    assert_eq!(host.events.last(), Some(&(0x1e143, IMAGE + 0x3e954)));
    assert_eq!(heap.word(CALL.cursor_slot, 0), 0);

    let (mut heap, mut host) = fixture(synthetic(), 2);
    heap.set_word(DIRECTORY + 0xc, host.raw.len() as u32 + 2, 0);
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        load_system_1e0d0(&mut heap, &mut stack, SYSTEM, 1, CALL, &mut host),
        Ok(0)
    );
    assert_eq!(host.events.last(), Some(&(0x1e641, IMAGE + 0x3eb1c)));
    assert!(!host.events.iter().any(|(site, _)| *site == 0x2354e));

    let (mut heap, mut host) = fixture(synthetic(), 2);
    heap.blocks.insert(IMAGE + 0x3d264, vec![0]);
    host.fail_grid = true;
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        load_system_1e0d0(&mut heap, &mut stack, SYSTEM, 1, CALL, &mut host),
        Ok(0)
    );
    assert_eq!(heap.word(CALL.grid_exception + 4, 0), 8);
    assert_eq!(heap.word(CALL.exception_frame.object, 0), IMAGE + 0x39be0);
    assert_eq!(heap.word(CALL.exception_frame.object + 4, 0), 8);
    assert_eq!(heap.word(SYSTEM + 0x1c, 0), 0);
    assert_eq!(heap.word(SYSTEM + 0x20, 0), 0);
    let caught = host
        .events
        .iter()
        .position(|(site, _)| *site == 0x2ca21)
        .unwrap();
    assert_eq!(
        &host.events[caught..caught + 10],
        &[
            (0x2ca21, IMAGE + 0x3fe08),
            (0x2ca4c, IMAGE + 0x3fe24),
            (0x1e69e, IMAGE + 0x43420),
            (0x1e6af, 0),
            (0x1e6b6, IMAGE + 0x3eb48),
            (0x1e6da, 0),
            (0x1e6e1, IMAGE + 0x3eb94),
            (0x1e6e8, CALL.exception_frame.summary),
            (0x1e6ef, IMAGE + 0x3eba6),
            (0x1e6f6, CALL.exception_frame.detail),
        ]
    );
    assert_eq!(
        host.events[caught + 10..],
        [(0x1e746, LIBRARY), (0x1e754, PAYLOAD)]
    );
    assert!(!host.events.iter().any(|(site, _)| *site == 0x2354e));
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

#[test]
#[ignore = "requires GOG resources and the x86 system-grid oracle"]
fn stock_maps_match_native_complete_loader() {
    use fparkan_nres::{decode, ReadProfile};
    use std::sync::Arc;

    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let oracle = std::env::var_os("FPARKAN_AREALMAP_SYSTEM_GRID_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-system-grid.exe")
        });
    let mut maps = Vec::new();
    for entry in std::fs::read_dir(root.join("DATA").join("MAPS")).unwrap() {
        let map = entry.unwrap().path().join("Land.map");
        if map.is_file() {
            maps.push(map.strip_prefix(&root).unwrap().to_owned());
        }
    }
    maps.sort();
    assert_eq!(maps.len(), 33);
    let mut areas = 0;
    let mut links = 0;
    for map in maps {
        let archive = decode(
            Arc::from(std::fs::read(root.join(&map)).unwrap().into_boxed_slice()),
            ReadProfile::Compatible,
        )
        .unwrap();
        let entry = &archive.entries()[0];
        assert_eq!(entry.meta().type_id, 12);
        let original = archive.payload(entry.id()).unwrap();
        let raw = original.to_vec();
        let count = entry.meta().attr1;
        let (mut heap, mut host) = fixture(raw, count);
        let mut stack = X87Stack::EMPTY;
        let initial_rng = heap.word(IMAGE + 0x3ffcc, 0);
        assert_eq!(
            load_system_1e0d0(&mut heap, &mut stack, SYSTEM, 1, CALL, &mut host),
            Ok(1),
            "{map:?}"
        );
        let output = Command::new(&oracle)
            .current_dir(&root)
            .arg("--links")
            .arg(&map)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{map:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let native = output.stdout;
        assert!(native.len() >= 48, "{map:?}");
        let header: [u32; 12] = std::array::from_fn(|i| word(&native, i * 4));
        assert_eq!(header[2], count, "{map:?}");
        assert_eq!(header[10], initial_rng, "{map:?}: initial RNG");
        assert_eq!(heap.word(IMAGE + 0x3ffcc, 0), header[11], "{map:?}: RNG");
        assert_eq!(heap.word(SYSTEM + 0x1bc, 0), header[4], "{map:?}: width");
        assert_eq!(heap.word(SYSTEM + 0x1c0, 0), header[5], "{map:?}: height");
        assert_eq!(
            heap.word(SYSTEM + 0x1c8, 0) - PAYLOAD,
            header[6],
            "{map:?}: lists"
        );
        assert_eq!(
            header[4] * header[5],
            header[7],
            "{map:?}: descriptor count"
        );
        let descriptors = heap.word(SYSTEM + 0x1c4, 0);
        assert_eq!(
            heap.bytes(descriptors, 0).len(),
            header[7] as usize * 4,
            "{map:?}: descriptor size"
        );
        for i in 0..header[7] {
            assert_eq!(
                heap.word(descriptors + i * 4, 0),
                word(&native, 48 + i as usize * 4),
                "{map:?}: descriptor {i}"
            );
        }
        let payload_at = 48 + header[7] as usize * 4;
        let payload_end = payload_at + header[3] as usize;
        let actual_payload = &heap.bytes(PAYLOAD, 0)[..header[3] as usize];
        let prefix_size = header[6] as usize - 8;
        let changed = actual_payload[..prefix_size]
            .iter()
            .zip(&original[..prefix_size])
            .filter(|(a, b)| a != b)
            .count();
        assert_eq!(changed, header[9] as usize, "{map:?}: changed prefix");
        assert_eq!(
            actual_payload,
            &native[payload_at..payload_end],
            "{map:?}: payload"
        );
        let rows = heap.word(SYSTEM + 0x30, 0);
        let mut at = payload_end;
        for i in 0..count {
            let row = rows + i * 0x78;
            let expected: [u32; 14] = std::array::from_fn(|n| word(&native, at + n * 4));
            at += 14 * 4;
            let actual = [
                heap.word(row + 0x24, 0),
                heap.word(row + 0x28, 0),
                heap.word(row + 0x2c, 0),
                heap.word(row + 0x30, 0),
                heap.word(row + 0x34, 0),
                heap.word(row + 0x38, 0),
                heap.word(row + 0x3c, 0),
                heap.word(row + 0x40, 0),
                u32::from(heap.word(row + 0x44, 0) != 0),
                heap.word(row + 0x48, 0),
                u32::from(heap.word(row + 0x4c, 0) != 0),
                heap.word(row + 0x50, 0) - IMAGE,
                heap.word(row + 0x54, 0),
                heap.word(row + 0x58, 0),
            ];
            assert_eq!(actual, expected, "{map:?}: row {i}");
            let data = heap.word(row + 0x5c, 0);
            for n in 0..expected[13] * 4 {
                assert_eq!(
                    heap.word(data + n * 4, 0),
                    word(&native, at),
                    "{map:?}: row {i} link word {n}"
                );
                at += 4;
            }
            links += expected[12];
        }
        assert_eq!(at, native.len(), "{map:?}");
        areas += count;
    }
    assert_eq!((areas, links), (34_662, 18_772));
}
