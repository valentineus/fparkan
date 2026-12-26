use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::path::{Path, PathBuf};
use std::process::Command;

const HEADER: usize = 236;
const REPLY: usize = 236;
const STORAGE: u32 = 0x1fff8;
const OWNER: u32 = STORAGE + 8;
const NEXT: u32 = 0x30000;
const PAYLOAD: u32 = 0x100000;
const SYNTHETIC: usize = 4096;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn pattern(seed: u32, len: usize) -> Vec<u8> {
    let mut state = seed;
    (0..len)
        .map(|_| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 24) as u8
        })
        .collect()
}

fn record(n: usize, polygons: usize, seed: u32) -> Vec<u8> {
    assert!(polygons == 0 || n >= 3);
    let mut bytes = vec![0; 56];
    put(&mut bytes, 0, 0x3f80_0000);
    put(&mut bytes, 4, 0xbf80_0000);
    put(&mut bytes, 16, 0x3f80_0000);
    put(&mut bytes, 28, 0x3f80_0000);
    put(&mut bytes, 0x30, n as u32);
    put(&mut bytes, 0x34, polygons as u32);
    // Finite values include both zero signs, subnormals and large magnitudes.
    let choices: [u32; 10] = [
        0,
        0x8000_0000,
        0x3f80_0000,
        0xbf80_0000,
        0x0000_0001,
        0x8000_0001,
        0x7f7f_ffff,
        0xff7f_ffff,
        0x4120_0000,
        0xc120_0000,
    ];
    for i in 0..n {
        for axis in 0..3 {
            let index = (seed as usize).wrapping_add(i * (axis + 1) + axis * 3) % choices.len();
            bytes.extend(choices[index].to_le_bytes());
        }
    }
    for _ in 0..n + 3 * polygons {
        bytes.extend([0xff; 8]); // no adjacent area or edge
    }
    for p in 0..polygons {
        let terms = 3 + p % 3;
        bytes.extend((terms as u32).to_le_bytes());
        for t in 0..terms {
            for value in [t as u32 % n as u32, 0, 0] {
                bytes.extend(value.to_le_bytes());
            }
        }
    }
    bytes
}

fn record_len(bytes: &[u8]) -> usize {
    let n = word(bytes, 0x30) as usize;
    let p = word(bytes, 0x34) as usize;
    let mut end = 56 + n * 12 + (n + 3 * p) * 8;
    for _ in 0..p {
        end += 4 + word(bytes, end) as usize * 12;
    }
    assert!(end <= bytes.len());
    end
}

fn synthetic(n: usize, polygons: usize, seed: u32) -> Vec<u8> {
    let mut bytes = record(n, polygons, seed);
    bytes.extend(record(3, 0, !seed)); // a second valid record at *next
    assert!(bytes.len() < SYNTHETIC);
    bytes.extend(pattern(seed ^ 0xa5a5_a5a5, SYNTHETIC - bytes.len()));
    bytes
}

fn stack(seed: u32, top: u16, depth: u16, flags: u16) -> X87Stack {
    assert!(top < 8 && depth <= 3 && flags < 64);
    let mut tags = 0xffff;
    for i in 0..depth {
        tags &= !(3 << (((top + i) & 7) * 2));
    }
    let mut stack = X87Stack {
        status: (top << 11) | flags,
        tags,
        st: [[0; 10]; 8],
    };
    for (i, reg) in stack.st.iter_mut().enumerate() {
        reg[..4].copy_from_slice(&seed.wrapping_add(i as u32 * 0x10101).to_le_bytes());
        reg[4..8].copy_from_slice(&(0x8000_0000_u32 + i as u32).to_le_bytes());
        reg[8..].copy_from_slice(&(0x3fff_u16 + i as u16).to_le_bytes());
    }
    stack
}

fn packet(payload: &[u8], state: X87Stack, seed: u32) -> Vec<u8> {
    assert_eq!(payload.len() % 4, 0);
    let mut bytes = vec![0; HEADER + payload.len() + REPLY + payload.len()];
    for (i, value) in [
        payload.len() as u32,
        0x7f,
        u32::from(state.status),
        u32::from(state.tags),
    ]
    .into_iter()
    .enumerate()
    {
        put(&mut bytes, i * 4, value);
    }
    for (i, reg) in state.st.iter().enumerate() {
        bytes[16 + i * 10..26 + i * 10].copy_from_slice(reg);
    }
    bytes[96..232].copy_from_slice(&pattern(seed, 136));
    put(&mut bytes, 232, 0xdead_beef);
    bytes[HEADER..HEADER + payload.len()].copy_from_slice(payload);
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    let size = word(bytes, 0) as usize;
    assert_eq!(bytes.len(), HEADER + REPLY + 2 * size);
    assert_eq!(word(bytes, 4), 0x7f);
    let mut heap = Heap::default();
    let words = |b: &[u8]| {
        b.chunks_exact(4)
            .map(|w| u32::from_le_bytes(w.try_into().unwrap()))
            .collect()
    };
    heap.blocks.insert(STORAGE, words(&bytes[96..232]));
    heap.blocks.insert(NEXT, vec![word(bytes, 232)]);
    heap.blocks
        .insert(PAYLOAD, words(&bytes[HEADER..HEADER + size]));
    let mut stack = X87Stack {
        status: word(bytes, 8) as u16,
        tags: word(bytes, 12) as u16,
        st: std::array::from_fn(|i| bytes[16 + i * 10..26 + i * 10].try_into().unwrap()),
    };
    let eax = record_07640(&mut heap, &mut stack, OWNER, PAYLOAD, NEXT);
    let at = HEADER + size;
    for (i, value) in [
        eax,
        0x7f,
        u32::from(stack.status),
        u32::from(stack.tags),
        heap.word(NEXT, 0),
    ]
    .into_iter()
    .enumerate()
    {
        put(bytes, at + i * 4, value);
    }
    bytes[at + 20..at + 156].copy_from_slice(heap.bytes(STORAGE, 0));
    for (i, reg) in stack.st.iter().enumerate() {
        bytes[at + 156 + i * 10..at + 166 + i * 10].copy_from_slice(reg);
    }
    bytes[at + REPLY..].copy_from_slice(heap.bytes(PAYLOAD, 0));
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_AREALMAP_AREA_RECORD_ORACLE").unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/layer1/render-vtable/s7m34-registration/arealmap-area-record.exe")
            .into_os_string()
    });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy").into_os_string());
    let mut command = Command::new(exe);
    command
        .arg(Path::new(&root).join("ArealMap.dll"))
        .arg("--stdio");
    let response = REPLY + word(&inputs[0], 0) as usize;
    oracle::standalone_results(command, inputs[0].len() - response, response, inputs)
}

fn fixed_inputs(with_polygons: bool) -> Vec<Vec<u8>> {
    let mut inputs = Vec::new();
    for n in [0, 1, 2, 3, 4, 7, 16] {
        for polygons in if n >= 3 { vec![0, 1, 3] } else { vec![0] } {
            if (polygons != 0) != with_polygons {
                continue;
            }
            for depth in 0..4 {
                let seed = 0x7640 + n as u32 * 31 + polygons as u32 * 7 + depth;
                inputs.push(packet(
                    &synthetic(n, polygons, seed),
                    stack(seed, (seed & 7) as u16, depth as u16, (seed & 63) as u16),
                    seed,
                ));
            }
        }
    }
    inputs
}

#[test]
fn constructed_zero_and_one_vertex_records() {
    for n in 0..=1 {
        let payload = synthetic(n, 0, 0x7640);
        let end = record_len(&payload);
        let mut input = packet(&payload, stack(1, 3, 2, 0), 7);
        run(&mut input);
        let at = HEADER + SYNTHETIC;
        assert_eq!(word(&input, at), PAYLOAD + 0x38);
        assert_eq!(word(&input, at + 16), PAYLOAD + end as u32);
        let owner = at + 20 + 8;
        assert_eq!(word(&input, owner + 4), PAYLOAD);
        assert_eq!(word(&input, owner + 8), n as u32);
        assert_eq!(word(&input, owner + 0xc), PAYLOAD + 0x38);
        if n == 0 {
            for offset in [0x14, 0x18, 0x1c, 0x20] {
                assert_eq!(word(&input, owner + offset), 0);
            }
        } else {
            assert_eq!(word(&input, owner + 0x14), word(&payload, 56));
            assert_eq!(word(&input, owner + 0x1c), word(&payload, 56));
            assert_eq!(word(&input, owner + 0x18), word(&payload, 60));
            assert_eq!(word(&input, owner + 0x20), word(&payload, 60));
        }
    }
}

#[test]
fn constructed_polygon_blocks_and_guards() {
    for polygons in [0, 1, 3] {
        let payload = synthetic(7, polygons, 0x7640);
        let end = record_len(&payload);
        let mut input = packet(&payload, stack(1, 0, 0, 0), 9);
        let initial = input[96..232].to_vec();
        run(&mut input);
        let at = HEADER + SYNTHETIC;
        assert_eq!(word(&input, at + 16), PAYLOAD + end as u32);
        assert_eq!(&input[at + REPLY..], &payload);
        assert_eq!(&input[at + 20..at + 28], &initial[..8]);
        assert_eq!(&input[at + 144..at + 156], &initial[124..]);
    }
}

fn compare(inputs: Vec<Vec<u8>>) {
    for (i, (mut input, (eax, expected))) in
        inputs.iter().cloned().zip(original(&inputs)).enumerate()
    {
        assert_eq!(run(&mut input), eax, "case {i} return");
        if let Some(at) = input.iter().zip(&expected).position(|(a, b)| a != b) {
            panic!(
                "case {i} byte {at:#x}: Rust {:02x}, original {:02x}",
                input[at], expected[at]
            );
        }
    }
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the standalone x86 fixture"]
fn fixed_vectors_match_original_full() {
    compare(fixed_inputs(false));
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the standalone x86 fixture"]
fn fixed_constructed_polygons_match_original_full() {
    compare(fixed_inputs(true));
}

fn generated_vectors(with_polygons: bool) {
    let strategy = (
        0_usize..17,
        0_usize..4,
        any::<u32>(),
        0_u16..8,
        0_u16..4,
        0_u16..64,
    );
    property::compare(
        "ArealMap.dll RVA 0x7640",
        property::seed(if with_polygons { 0x7641 } else { 0x7640 }),
        1024,
        strategy,
        |(n, p, seed, top, depth, flags)| {
            let (n, p) = if with_polygons {
                (3 + n % 14, 1 + p % 3)
            } else {
                (n, 0)
            };
            packet(&synthetic(n, p, seed), stack(seed, top, depth, flags), seed)
        },
        original,
        run,
    );
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the standalone x86 fixture"]
fn generated_vectors_match_original_full() {
    generated_vectors(false);
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the standalone x86 fixture"]
fn generated_constructed_polygons_match_original_full() {
    generated_vectors(true);
}

#[test]
#[ignore = "requires GOG land.map files and the standalone x86 fixture"]
fn resource_records_match_original_full() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy").into_os_string());
    for (map, index, expected_offset, expected_count) in [
        ("AutoMAP", 0, 0x0, 3),
        ("AutoMAP", 171, 0x8030, 16),
        ("AutoMAP", 342, 0xfbec, 3),
        ("KM_14", 19, 0x1d50, 285),
    ] {
        let file =
            std::fs::read(Path::new(&root).join(format!("DATA/MAPS/{map}/land.map"))).unwrap();
        assert_eq!(&file[..4], b"NRes");
        assert_eq!(word(&file, 8), 1);
        let row = file.len() - 64;
        assert_eq!(word(&file, row), 12);
        assert!((index as u32) < word(&file, row + 4));
        let start = word(&file, row + 56) as usize;
        let size = word(&file, row + 12) as usize;
        let payload = &file[start..start + size];
        let mut offset = 0;
        for _ in 0..index {
            offset += record_len(&payload[offset..]);
        }
        assert_eq!(offset, expected_offset);
        assert_eq!(word(payload, offset + 0x30), expected_count);
        let end = offset + record_len(&payload[offset..]);
        let suffix = if end < size && index != 342 {
            record_len(&payload[end..])
        } else {
            64.min(size - end)
        };
        let record = &payload[offset..end + suffix];
        let input = packet(record, stack(0x7640, 5, 3, 0x21), 0x7640);
        compare(vec![input]);
    }
}
