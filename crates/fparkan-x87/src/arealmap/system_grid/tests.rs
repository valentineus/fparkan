use super::*;
use crate::arealmap::area_record::record_07640;
use crate::X87Stack;
use fparkan_nres::{decode, ReadProfile};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

const SYSTEM: u32 = 0x3000;
const GRID: u32 = 0x10_0000;
const ALLOCATION: u32 = 0x0200_0004;
const GUARD: u32 = 0xa5a5_5a5a;
const CALL: SystemGridCall = SystemGridCall {
    image: 0x1000_0000,
    exception: 0x4000,
};

#[derive(Default)]
struct Host {
    events: Vec<(u32, u32)>,
    fail: bool,
}

impl SystemGridHost for Host {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> u32 {
        self.events.push((rva, bytes));
        assert_eq!(heap.word(SYSTEM + 0x1c4, 0), 0);
        assert_eq!(heap.word(SYSTEM + 0x1bc, 0), 0);
        assert_eq!(heap.word(SYSTEM + 0x1c0, 0), 0);
        if self.fail {
            return 0;
        }
        heap.blocks
            .insert(ALLOCATION - 4, vec![GUARD; bytes.div_ceil(4) as usize + 2]);
        ALLOCATION
    }

    fn delete(&mut self, heap: &mut Heap, address: u32, rva: u32) {
        self.events.push((rva, address));
        assert_eq!(heap.word(SYSTEM + 0x1c4, 0), address);
        assert!(heap.blocks.remove(&(address - 4)).is_some());
    }

    fn process_error(&mut self, _: &mut Heap, message: u32, rva: u32) {
        self.events.push((rva, message));
    }
}

fn words(bytes: &[u8]) -> Vec<u32> {
    bytes
        .chunks(4)
        .map(|chunk| {
            let mut word = [0; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            u32::from_le_bytes(word)
        })
        .collect()
}

fn setup(bytes: &[u8], address: u32) -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(SYSTEM, vec![GUARD; 0x1d0 / 4]);
    for offset in [0x1bc, 0x1c0, 0x1c4, 0x1c8] {
        heap.set_word(SYSTEM + offset, 0, 0);
    }
    heap.blocks.insert(address, words(bytes));
    heap
}

fn get16(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}

fn get32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

// The source is x-major. Check every descriptor against the source stream,
// independently of the loader's loop and of the view's index calculation.
fn check_grid(heap: &Heap, system: u32, raw: &[u8], grid_offset: usize) {
    let width = get32(raw, grid_offset) as usize;
    let height = get32(raw, grid_offset + 4) as usize;
    let view = SystemGridView { system };
    assert_eq!(view.width(heap), width as u32);
    assert_eq!(view.height(heap), height as u32);
    let raw_base = GRID + grid_offset as u32 + 8;
    assert_eq!(view.lists(heap), raw_base);
    let mut cursor = grid_offset + 8;
    for x in 0..width {
        for y in 0..height {
            let count = u32::from(get16(raw, cursor));
            let first = ((cursor - grid_offset - 8) / 2 + 1) as u32;
            let packed = (count << 22) | (first & 0x003f_ffff);
            let index = x + y * width;
            let descriptor = heap.word(view.descriptors(heap) + index as u32 * 4, 0);
            assert_eq!(descriptor, packed, "({x}, {y})");
            assert_eq!(view.descriptor(heap, x as u32, y as u32), Some(packed));
            assert_eq!(SystemGridView::count(descriptor), count);
            let candidates = view.candidates(heap, descriptor);
            for i in 0..count {
                assert_eq!(
                    read_u16(heap, candidates + 2 * i, 0),
                    get16(raw, cursor + 2 + 2 * i as usize)
                );
            }
            cursor += 2 + 2 * count as usize;
        }
    }
    assert_eq!(cursor, raw.len());
    assert_eq!(view.descriptor(heap, width as u32, 0), None);
    assert_eq!(view.descriptor(heap, 0, height as u32), None);
    assert_eq!(heap.word(ALLOCATION - 4, 0), GUARD);
    assert_eq!(
        heap.word(ALLOCATION + (width * height * 4) as u32, 0),
        GUARD
    );
    assert_eq!(heap.word(system + 0x1b8, 0), GUARD);
    assert_eq!(heap.word(system + 0x1cc, 0), GUARD);
}

fn synthetic(width: u32, height: u32, seed: u32) -> Vec<u8> {
    let mut raw = Vec::new();
    raw.extend(width.to_le_bytes());
    raw.extend(height.to_le_bytes());
    for x in 0..width {
        for y in 0..height {
            let count = (seed.wrapping_add(x * 7).wrapping_add(y * 3) % 6) as u16;
            raw.extend(count.to_le_bytes());
            for i in 0..count {
                raw.extend(
                    (x * 100 + y * 10 + u32::from(i)).to_le_bytes()[..2]
                        .iter()
                        .copied(),
                );
            }
        }
    }
    raw
}

#[test]
fn nonsquare_grids_and_borrowed_lists() {
    for width in 1..=6 {
        for height in 1..=5 {
            for seed in 0..6 {
                let raw = synthetic(width, height, seed);
                let mut heap = setup(&raw, GRID);
                let mut host = Host::default();
                let end = load_system_grid_1e496(
                    &mut heap,
                    SYSTEM,
                    GRID,
                    GRID,
                    raw.len() as u32,
                    CALL,
                    &mut host,
                )
                .unwrap();
                assert_eq!(
                    end,
                    SystemGridEnd {
                        cursor: GRID + raw.len() as u32,
                        payload_matches: true
                    }
                );
                assert_eq!(host.events, [(0x1e523, width * height * 4)]);
                check_grid(&heap, SYSTEM, &raw, 0);
            }
        }
    }
}

#[test]
fn packed_fields_truncate_without_truncating_the_stream_cursor() {
    let mut raw = Vec::new();
    raw.extend(65u32.to_le_bytes());
    raw.extend(1u32.to_le_bytes());
    for _ in 0..64 {
        raw.extend(u16::MAX.to_le_bytes());
        raw.resize(raw.len() + usize::from(u16::MAX) * 2, 0);
    }
    raw.extend(0u16.to_le_bytes());
    let mut heap = setup(&raw, GRID);
    let mut host = Host::default();
    let end = load_system_grid_1e496(
        &mut heap,
        SYSTEM,
        GRID,
        GRID,
        raw.len() as u32,
        CALL,
        &mut host,
    )
    .unwrap();
    assert!(end.payload_matches);
    assert_eq!(end.cursor, GRID + raw.len() as u32);
    let view = SystemGridView { system: SYSTEM };
    for x in 0..64 {
        assert_eq!(
            view.descriptor(&heap, x, 0),
            Some(0xffc0_0000 | (x * 0x1_0000 + 1))
        );
    }
    assert_eq!(view.descriptor(&heap, 64, 0), Some(1));
}

#[test]
fn replacement_failure_and_length_check() {
    let raw = synthetic(2, 3, 1);
    let mut heap = setup(&raw, GRID);
    let mut host = Host::default();
    heap.blocks.insert(0x180_0000, vec![GUARD; 4]);
    heap.set_word(SYSTEM + 0x1c4, 0x180_0004, 0);
    heap.set_word(SYSTEM + 0x1bc, 9, 0);
    heap.set_word(SYSTEM + 0x1c0, 7, 0);
    let end = load_system_grid_1e496(
        &mut heap,
        SYSTEM,
        GRID,
        GRID,
        raw.len() as u32 + 2,
        CALL,
        &mut host,
    )
    .unwrap();
    assert!(!end.payload_matches);
    assert_eq!(
        host.events,
        [
            (0x1e4cc, 0x180_0004),
            (0x1e523, 24),
            (0x1e641, CALL.image + 0x3eb1c)
        ]
    );
    check_grid(&heap, SYSTEM, &raw, 0);

    let mut heap = setup(&raw, GRID);
    heap.blocks.insert(CALL.exception, vec![GUARD; 66]);
    heap.blocks.insert(CALL.image + 0x3d264, vec![0]);
    let mut host = Host {
        fail: true,
        ..Host::default()
    };
    let error = load_system_grid_1e496(
        &mut heap,
        SYSTEM,
        GRID,
        GRID,
        raw.len() as u32,
        CALL,
        &mut host,
    )
    .unwrap_err();
    assert_ne!(error, [0; 6]);
    assert_eq!(heap.word(CALL.exception + 4, 0), 8);
    assert_eq!(heap.word(SYSTEM + 0x1bc, 0), 0);
    assert_eq!(heap.word(SYSTEM + 0x1c0, 0), 0);
    assert_eq!(heap.word(SYSTEM + 0x1c4, 0), 0);
    assert_eq!(heap.word(SYSTEM + 0x1c8, 0), 0);
}

#[test]
fn zero_dimension_reports_before_replacement() {
    for (width, height) in [(0u32, 5u32), (7, 0), (0, 0)] {
        let mut raw = Vec::new();
        raw.extend(width.to_le_bytes());
        raw.extend(height.to_le_bytes());
        let mut heap = setup(&raw, GRID);
        heap.blocks.insert(0x180_0000, vec![GUARD; 2]);
        heap.set_word(SYSTEM + 0x1c4, 0x180_0004, 0);
        let mut host = Host::default();
        let end =
            load_system_grid_1e496(&mut heap, SYSTEM, GRID, GRID, 8, CALL, &mut host).unwrap();
        assert!(end.payload_matches);
        assert_eq!(
            host.events,
            [(0x1e4b9, CALL.image + 0x3eadc), (0x1e4cc, 0x180_0004)]
        );
        assert_eq!(heap.word(SYSTEM + 0x1c4, 0), 0);
    }
}

#[test]
fn cursor_is_unaligned_and_visible_to_callbacks() {
    const SLOT: u32 = 0x5000;
    const UNALIGNED: u32 = GRID + 1;
    struct CursorHost {
        host: Host,
        observed: Vec<(u32, u32)>,
    }
    impl SystemGridHost for CursorHost {
        fn allocate(&mut self, heap: &mut Heap, bytes: u32, site: u32) -> u32 {
            self.observed.push((site, heap.word(SLOT, 0)));
            self.host.allocate(heap, bytes, site)
        }
        fn delete(&mut self, heap: &mut Heap, address: u32, site: u32) {
            self.observed.push((site, heap.word(SLOT, 0)));
            self.host.delete(heap, address, site);
        }
        fn process_error(&mut self, heap: &mut Heap, message: u32, site: u32) {
            self.observed.push((site, heap.word(SLOT, 0)));
            self.host.process_error(heap, message, site);
        }
    }
    let raw = synthetic(2, 3, 1);
    let mut prefixed = vec![0];
    prefixed.extend_from_slice(&raw);
    for fail in [false, true] {
        let mut heap = setup(&prefixed, GRID);
        heap.blocks.insert(SLOT, vec![UNALIGNED]);
        heap.blocks.insert(CALL.exception, vec![GUARD; 66]);
        heap.blocks.insert(CALL.image + 0x3d264, vec![0]);
        let mut host = CursorHost {
            host: Host {
                fail,
                ..Host::default()
            },
            observed: Vec::new(),
        };
        let result = load_system_grid_with_cursor(
            &mut heap,
            SYSTEM,
            UNALIGNED,
            UNALIGNED,
            raw.len() as u32 + 2,
            CALL,
            Some(SLOT),
            &mut host,
        );
        assert_eq!(host.observed[0], (0x1e523, UNALIGNED + 8));
        if fail {
            assert!(result.is_err());
            assert_eq!(heap.word(SLOT, 0), UNALIGNED + 8);
            assert_eq!(host.observed.len(), 1);
        } else {
            let end = result.unwrap();
            assert!(!end.payload_matches);
            assert_eq!(end.cursor, UNALIGNED + raw.len() as u32);
            assert_eq!(heap.word(SLOT, 0), end.cursor);
            assert_eq!(host.observed[1], (0x1e641, end.cursor));
        }
    }
}

fn gog_root() -> PathBuf {
    std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"))
}

const STOCK: [(&str, usize); 7] = [
    ("AutoMAP", 72),
    ("Tut_1", 181),
    ("Tut_2", 112),
    ("11", 198),
    ("23", 450),
    ("31", 189),
    ("41", 87),
];

fn map_path(root: &Path, name: &str) -> PathBuf {
    root.join("DATA").join("MAPS").join(name).join("Land.map")
}

fn replay_map(path: &Path) -> (Heap, Vec<u8>, usize, u32) {
    let archive = decode(
        Arc::from(std::fs::read(path).unwrap().into_boxed_slice()),
        ReadProfile::Compatible,
    )
    .unwrap();
    assert_eq!(archive.entry_count(), 1, "{path:?}");
    let entry = &archive.entries()[0];
    assert_eq!(entry.meta().type_id, 12, "{path:?}");
    let area_count = entry.meta().attr1;
    let raw = archive.payload(entry.id()).unwrap().to_vec();
    let mut heap = setup(&raw, GRID);
    heap.blocks.insert(0x1000, vec![0; 9]);
    heap.blocks.insert(0x2000, vec![0]);
    let mut next = GRID;
    let mut stack = X87Stack::EMPTY;
    for _ in 0..area_count {
        record_07640(&mut heap, &mut stack, 0x1000, next, 0x2000);
        let following = heap.word(0x2000, 0);
        assert!(
            following > next && following <= GRID + raw.len() as u32,
            "{path:?}"
        );
        next = following;
    }
    let grid_offset = (next - GRID) as usize;
    let mut host = Host::default();
    let end = load_system_grid_1e496(
        &mut heap,
        SYSTEM,
        next,
        GRID,
        raw.len() as u32,
        CALL,
        &mut host,
    )
    .unwrap();
    assert!(end.payload_matches, "{path:?}");
    assert_eq!(end.cursor, GRID + raw.len() as u32, "{path:?}");
    assert!(host.events.len() == 1, "{path:?}");
    (heap, raw, grid_offset, area_count)
}

#[test]
#[ignore = "requires seven GOG Land.map resources"]
fn seven_stock_maps_match_record_and_grid_layout() {
    let root = gog_root();
    for (name, _) in STOCK {
        let path = map_path(&root, name);
        let (heap, raw, grid_offset, _) = replay_map(&path);
        check_grid(&heap, SYSTEM, &raw, grid_offset);
        if name == "AutoMAP" {
            let view = SystemGridView { system: SYSTEM };
            assert_eq!(view.descriptor(&heap, 0, 0), Some(0x0040_0001));
            assert_eq!(view.descriptor(&heap, 1, 0), Some(0x0040_0148));
        }
    }
}

#[test]
#[ignore = "requires the verified GOG modules, seven Land.map resources and the x86 oracle"]
fn seven_stock_grids_match_original() {
    let root = gog_root();
    let exe = std::env::var_os("FPARKAN_AREALMAP_SYSTEM_GRID_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-system-grid.exe")
        });
    for (name, expected_changes) in STOCK {
        let path = map_path(&root, name);
        let (heap, raw, grid_offset, area_count) = replay_map(&path);
        let output = Command::new(&exe)
            .current_dir(&root)
            .arg(Path::new("DATA").join("MAPS").join(name).join("Land.map"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{name}: {:?}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        let native = output.stdout;
        assert!(native.len() >= 48, "{name}: truncated header");
        let header: [u32; 12] = std::array::from_fn(|i| get32(&native, i * 4));
        let expected_rng = match name {
            "AutoMAP" => 0xdcfd_7fa9,
            "Tut_1" => 0x3591_21d3,
            "Tut_2" => 0x15a9_27cd,
            "11" => 0x68a8_d69d,
            "23" => 0x5209_7e5d,
            "31" => 0x3605_b269,
            "41" => 0x0209_b243,
            _ => unreachable!(),
        };
        assert_eq!(&header[10..], &[1, expected_rng], "{name}: RNG state");
        let view = SystemGridView { system: SYSTEM };
        let width = view.width(&heap);
        let height = view.height(&heap);
        let count = width.checked_mul(height).unwrap() as usize;
        let lists_offset = grid_offset + 8;
        assert_eq!(
            &header[..9],
            &[
                1,
                8,
                area_count,
                raw.len() as u32,
                width,
                height,
                lists_offset as u32,
                count as u32,
                0,
            ],
            "{name}: header"
        );
        assert_eq!(
            native.len(),
            48 + count * 4 + raw.len(),
            "{name}: reply size"
        );
        let native_payload = &native[48 + count * 4..];
        let changed = native_payload[..grid_offset]
            .iter()
            .zip(&raw[..grid_offset])
            .filter(|(actual, disk)| actual != disk)
            .count();
        assert_eq!(header[9] as usize, changed, "{name}: prefix change count");
        assert_eq!(changed, expected_changes, "{name}: stock prefix changes");
        assert_eq!(
            &native_payload[grid_offset..],
            &raw[grid_offset..],
            "{name}: borrowed grid bytes"
        );
        assert_eq!(
            &native_payload[grid_offset..],
            &heap.bytes(GRID, 0)[grid_offset..raw.len()],
            "{name}: replayed grid bytes"
        );
        let descriptors = view.descriptors(&heap);
        for i in 0..count {
            assert_eq!(
                get32(&native, 48 + i * 4),
                heap.word(descriptors + i as u32 * 4, 0),
                "{name}: descriptor {i}"
            );
        }
    }
}
