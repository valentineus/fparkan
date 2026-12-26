use super::*;
use crate::arealmap::area_record::record_07640;
use fparkan_nres::{decode, ReadProfile};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

const IMAGE: u32 = 0x1000_0000;
const RNG: u32 = IMAGE + 0x3ffcc;
const OWNER: u32 = 0x1000;
const RAW: u32 = 0x2000;
const VERTICES: u32 = 0x3000;
const PAYLOAD: u32 = 0x10_0000;
const NEXT: u32 = 0x4000;

fn rectangle(low: f32, high: f32, center: [f32; 2], count: u32) -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(OWNER, vec![0, RAW, count, VERTICES]);
    heap.blocks.insert(
        RAW,
        vec![
            center[0].to_bits(),
            center[1].to_bits(),
            0x1234_5678,
            0x8765_4321,
        ],
    );
    let vertices = [[low, low], [high, low], [high, high], [low, high]]
        .into_iter()
        .flat_map(|xy| [xy[0].to_bits(), xy[1].to_bits(), 0xdead_beef])
        .collect();
    heap.blocks.insert(VERTICES, vertices);
    heap.blocks.insert(RNG, vec![1]);
    heap
}

#[test]
fn original_center_inside_does_not_consume_random() {
    let mut heap = rectangle(20.0, 25.0, [22.0, 22.0], 4);
    let before = heap.clone();
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(1.0f32.to_bits());
    let live = stack.st[0];
    let top = stack.status & 0x3800;
    let tags = stack.tags;
    adjust_record_center_1e2e3(&mut heap, &mut stack, OWNER, IMAGE);
    assert_eq!(heap, before);
    assert_eq!(stack.st[0], live);
    assert_eq!(stack.status & 0x3800, top);
    assert_eq!(stack.tags, tags);
}

#[test]
fn search_uses_original_center_in_both_ranges() {
    for (low, high, expected) in [
        (20.0, 25.0, [0x41a9_4a32, 0x41a0_5e60, 0x953c_dbe5]),
        (40.0, 60.0, [0x425a_5455, 0x4227_c430, 0xa528_1527]),
        (70.0, 80.0, [0x428d_614b, 0x4295_f63c, 0x9003_6a4d]),
    ] {
        let mut heap = rectangle(low, high, [0.0, 0.0], 4);
        let mut stack = X87Stack::EMPTY;
        adjust_record_center_1e2e3(&mut heap, &mut stack, OWNER, IMAGE);
        assert_eq!(
            [heap.word(RAW, 0), heap.word(RAW + 4, 0), heap.word(RNG, 0)],
            expected
        );
        assert_eq!(heap.word(RAW + 8, 0), 0x1234_5678);
        assert_eq!(heap.word(RAW + 12, 0), 0x8765_4321);
    }
}

#[test]
fn unsuccessful_search_leaves_center_and_zero_count_preserves_x87() {
    let mut heap = rectangle(1000.0, 1001.0, [0.0, 0.0], 4);
    let mut stack = X87Stack::EMPTY;
    adjust_record_center_1e2e3(&mut heap, &mut stack, OWNER, IMAGE);
    assert_eq!(read_xy(&heap, RAW, 0), (0, 0));
    assert_eq!(heap.word(RNG, 0), 0x567e_9579);

    let mut heap = rectangle(0.0, 1.0, [0.0, 0.0], 0);
    heap.set_word(OWNER + 0xc, 0, 0);
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(1.0f32.to_bits());
    let before = stack;
    assert!(!inside(&heap, &mut stack, 0, 0, 0, 0));
    assert_eq!(stack, before);
    adjust_record_center_1e2e3(&mut heap, &mut stack, OWNER, IMAGE);
    assert_eq!(stack.st[0], before.st[0]);
    assert_eq!(stack.tags, before.tags);
    assert_eq!(stack.status & 0x3800, before.status & 0x3800);
    assert_eq!(read_xy(&heap, RAW, 0), (0, 0));
    assert_eq!(heap.word(RNG, 0), 0x567e_9579);
}

fn get32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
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

fn stock_replay(raw: &[u8], area_count: u32, rng: &mut u32) -> (Vec<u8>, usize) {
    let mut heap = Heap::default();
    heap.blocks.insert(PAYLOAD, words(raw));
    heap.blocks.insert(OWNER, vec![0; 9]);
    heap.blocks.insert(NEXT, vec![0]);
    heap.blocks.insert(RNG, vec![*rng]);
    let mut stack = X87Stack::EMPTY;
    let mut next = PAYLOAD;
    for _ in 0..area_count {
        record_07640(&mut heap, &mut stack, OWNER, next, NEXT);
        next = heap.word(NEXT, 0);
        assert!(next <= PAYLOAD + raw.len() as u32);
        adjust_record_center_1e2e3(&mut heap, &mut stack, OWNER, IMAGE);
    }
    *rng = heap.word(RNG, 0);
    (
        heap.bytes(PAYLOAD, 0)[..raw.len()].to_vec(),
        (next - PAYLOAD) as usize + 8,
    )
}

fn gog_root() -> PathBuf {
    std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"))
}

fn relative_map(name: &str) -> PathBuf {
    Path::new("DATA").join("MAPS").join(name).join("Land.map")
}

fn verify_native_sequence(names: &[&str], expected_rng: &[u32], expected_changes: &[usize]) {
    let root = gog_root();
    let exe = std::env::var_os("FPARKAN_AREALMAP_SYSTEM_GRID_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-system-grid.exe")
        });
    let mut command = Command::new(exe);
    command.current_dir(&root);
    for name in names {
        command.arg(relative_map(name));
    }
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{names:?}: {:?}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let native = output.stdout;
    let mut cursor = 0;
    let mut rng = 1;
    for (i, name) in names.iter().enumerate() {
        let header: [u32; 12] = std::array::from_fn(|j| get32(&native, cursor + j * 4));
        assert_eq!((header[0], header[1], header[8]), (1, 8, 0), "{name}");
        assert_eq!(header[10], rng, "{name}: RNG before");
        assert_eq!(header[11], expected_rng[i], "{name}: native RNG after");
        let archive = decode(
            Arc::from(
                std::fs::read(root.join(relative_map(name)))
                    .unwrap()
                    .into_boxed_slice(),
            ),
            ReadProfile::Compatible,
        )
        .unwrap();
        assert_eq!(archive.entry_count(), 1);
        let entry = &archive.entries()[0];
        assert_eq!((entry.meta().type_id, entry.meta().attr1), (12, header[2]));
        let raw = archive.payload(entry.id()).unwrap();
        assert_eq!(raw.len(), header[3] as usize);
        let (replayed, lists_offset) = stock_replay(raw, header[2], &mut rng);
        assert_eq!(lists_offset, header[6] as usize, "{name}: lists offset");
        assert_eq!(rng, header[11], "{name}: Rust RNG after");
        let changed = replayed[..lists_offset - 8]
            .iter()
            .zip(&raw[..lists_offset - 8])
            .filter(|(a, b)| a != b)
            .count();
        assert_eq!(changed, expected_changes[i], "{name}: changed bytes");
        assert_eq!(changed, header[9] as usize, "{name}: native changed bytes");
        let payload_start = cursor + 48 + header[7] as usize * 4;
        let end = payload_start + raw.len();
        assert!(end <= native.len(), "{name}: truncated reply");
        let expected = &native[payload_start..end];
        if let Some(at) = replayed.iter().zip(expected).position(|(a, b)| a != b) {
            panic!(
                "{name}: payload byte {at:#x} Rust={:02x} native={:02x}",
                replayed[at], expected[at]
            );
        }
        cursor = end;
    }
    assert_eq!(cursor, native.len(), "trailing oracle data");
}

#[test]
#[ignore = "requires verified GOG modules, seven Land.map resources and the x86 oracle"]
fn stock_centers_match_original() {
    let names = ["AutoMAP", "Tut_1", "Tut_2", "11", "23", "31", "41"];
    let rng = [
        0xdcfd_7fa9,
        0x3591_21d3,
        0x15a9_27cd,
        0x68a8_d69d,
        0x5209_7e5d,
        0x3605_b269,
        0x0209_b243,
    ];
    let changes = [72, 181, 112, 198, 450, 189, 87];
    for i in 0..names.len() {
        verify_native_sequence(&names[i..i + 1], &rng[i..i + 1], &changes[i..i + 1]);
    }
}

#[test]
#[ignore = "requires verified GOG modules, AutoMAP and the x86 oracle"]
fn warm_centers_keep_the_rng_between_loads() {
    verify_native_sequence(
        &["AutoMAP", "AutoMAP"],
        &[0xdcfd_7fa9, 0x2b0c_457f],
        &[72, 70],
    );
}
