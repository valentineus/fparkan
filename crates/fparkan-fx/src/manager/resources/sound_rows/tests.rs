use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const HEADER: u32 = 0x20_0000;
const OLD: u32 = 0x30_0000;
const NEW: u32 = 0x40_0000;
const SOURCE: u32 = 0x50_0000;
const OTHER: u32 = SOURCE + 0x100;
const IMAGE: u32 = 0x1000_0000;
const REQUEST: usize = 736;
const RESPONSE: usize = 596;

fn get(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}
fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
fn words(bytes: &[u8]) -> Vec<u32> {
    bytes.chunks_exact(4).map(|b| get(b, 0)).collect()
}
fn next(seed: &mut u64) -> u32 {
    *seed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    (*seed >> 32) as u32
}
fn key(bytes: &mut [u8], archive: &[u8], name: &[u8]) {
    for (at, value) in [(0, archive), (32, name)] {
        bytes[at..at + value.len()].copy_from_slice(value);
        bytes[at + value.len()] = 0;
    }
}

fn fixture(choices: u32, mut seed: u64) -> Vec<u8> {
    let mut packet = vec![0; REQUEST + RESPONSE];
    for word in packet[32..REQUEST].chunks_exact_mut(4) {
        word.copy_from_slice(&next(&mut seed).to_le_bytes());
    }
    let op = choices & 7;
    let capacity = (choices >> 3) % 9;
    let count = ((choices >> 8) % 7).min(capacity);
    let requested = (choices >> 11) & 7;
    let mode = (choices >> 14) & 1;
    let handle = if count != 0 && choices & 0x8000 != 0 {
        get(&packet, 96 + ((choices >> 16) % count) as usize * 12 + 8)
    } else {
        next(&mut seed)
    };
    for (i, value) in [op, count, capacity, requested, mode, handle]
        .into_iter()
        .enumerate()
    {
        put(&mut packet, i * 4, value);
    }
    key(&mut packet[608..672], b"sounds.lib", b"hit_shld.wav");
    let (archive, name): (&[u8], &[u8]) = match (choices >> 17) & 3 {
        0 => (b"SOUNDS.LIB", b"HIT_SHLD.WAV"),
        1 => (b"other.lib", b"hit_shld.wav"),
        2 => (b"sounds.lib", b"other.wav"),
        _ => (b"sounds.lib", b"hit_shld.wav"),
    };
    key(&mut packet[672..736], archive, name);
    if op == 4 {
        put(&mut packet, 16, 0);
    }
    packet
}

struct Allocator {
    fail: bool,
    change_count: Option<u32>,
    calls: Vec<(u32, u32)>,
}
impl RowAllocator for Allocator {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> Result<u32, TransformError> {
        self.calls.push((rva, bytes));
        if let Some(count) = self.change_count.take() {
            write_word(heap, HEADER + 8, count, rva)?;
        }
        if self.fail {
            return Ok(0);
        }
        assert!(bytes <= 512);
        assert!(heap
            .blocks
            .insert(NEW, vec![0xa5a5_a5a5; (bytes as usize).div_ceil(4)])
            .is_none());
        Ok(NEW)
    }
    fn free(&mut self, heap: &mut Heap, address: u32, rva: u32) -> Result<(), TransformError> {
        self.calls.push((rva, address));
        assert!(heap.blocks.remove(&address).is_some());
        Ok(())
    }
}

fn run(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let [op, count, capacity, requested, mode, handle] =
        std::array::from_fn(|i| get(packet, i * 4));
    let stride = match op {
        0 => 64,
        1 => 4,
        _ => 12,
    };
    let mut heap = Heap::default();
    let mut header = vec![
        0xa5a5_a5a5,
        if capacity != 0 && op <= 3 { OLD } else { 0 },
        count,
        capacity,
    ];
    header.extend(words(&packet[32..96]));
    heap.blocks.insert(HEADER, header);
    heap.blocks.insert(SOURCE, words(&packet[608..672]));
    heap.blocks.insert(OTHER, words(&packet[672..736]));
    if capacity != 0 && op <= 3 {
        heap.blocks
            .insert(OLD, words(&packet[96..96 + capacity as usize * stride]));
    }
    let mut allocator = Allocator {
        fail: false,
        change_count: None,
        calls: Vec::new(),
    };
    let source = if mode == 0 { SOURCE } else { HEADER + 8 };
    let result = match op {
        0 => append_sound_key_6ac0(&mut heap, HEADER, source, &mut allocator),
        1 => append_sound_word_6b80(&mut heap, HEADER, source, &mut allocator),
        2 => resize_sound_rows_6c80(&mut heap, HEADER, requested, &mut allocator),
        3 => retire_sound_handle_6950(&mut heap, HEADER - 0x84, handle),
        4 => sound_keys_equal_71e0(&heap, SOURCE, OTHER),
        5 => construct_sound_archives_6990(&mut heap, HEADER, IMAGE),
        6 => construct_sound_words_69b0(&mut heap, HEADER, IMAGE),
        7 => construct_sound_payloads_6a70(&mut heap, HEADER, IMAGE),
        _ => unreachable!(),
    }
    .unwrap();
    let out = &mut packet[REQUEST..];
    out.fill(0);
    put(
        out,
        0,
        if op >= 5 {
            assert_eq!(result, HEADER);
            0x20_0000
        } else {
            result
        },
    );
    let header = heap.blocks.get(&HEADER).unwrap();
    for (i, value) in header.iter().enumerate() {
        put(out, 4 + i * 4, *value);
    }
    let current = header[1];
    if op <= 3 && current != 0 {
        put(
            out,
            8,
            if current == NEW {
                0x40_0000
            } else {
                assert_eq!(current, OLD);
                0x30_0000
            },
        );
        let cap = header[3] as usize;
        let data: Vec<u8> = heap.blocks[&current]
            .iter()
            .flat_map(|word| word.to_le_bytes())
            .collect();
        let dst = &mut out[84..];
        if current == OLD {
            dst[..cap * stride].copy_from_slice(&data[..cap * stride]);
        } else {
            let copied = count as usize * stride;
            dst[..copied].copy_from_slice(&data[..copied]);
            if op == 0 {
                for i in 0..cap {
                    for offset in [i * 64, i * 64 + 32] {
                        dst[offset] = data[offset];
                    }
                }
            }
            if op == 2 {
                for i in 0..cap {
                    dst[i * 12 + 4] = data[i * 12 + 4];
                    dst[i * 12 + 8..i * 12 + 12].copy_from_slice(&data[i * 12 + 8..i * 12 + 12]);
                }
            }
            if op <= 1 {
                dst[copied..copied + stride].copy_from_slice(&data[copied..copied + stride]);
            }
        }
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_EFFECT_SOUND_ROWS_ORACLE").unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/validation-20261226/effect_sound_rows/effect-sound-rows.exe")
            .into_os_string()
    });
    let dll = std::env::var_os("FPARKAN_ANIMESH_DLL").unwrap_or_else(|| {
        PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy\AniMesh.dll").into_os_string()
    });
    let mut command = Command::new(exe);
    command.arg(dll).arg("--stdio");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn append_aliases_count_and_capacity_after_growth() {
    for op in [0, 1] {
        let mut packet = fixture(op, 0x6ac0);
        put(&mut packet, 4, 3);
        put(&mut packet, 8, 4);
        put(&mut packet, 16, 1);
        run(&mut packet);
        let out = &packet[REQUEST..];
        assert_eq!(get(out, 0), 3);
        assert_eq!(get(out, 12), 4);
        assert_eq!(get(out, 16), 8);
        assert_eq!(get(out, 84 + 3 * if op == 0 { 64 } else { 4 }), 4);
        if op == 0 {
            assert_eq!(get(out, 84 + 3 * 64 + 4), 8);
        }
    }
}

#[test]
fn failed_growth_still_publishes_requested_count() {
    let mut heap = Heap::default();
    heap.blocks.insert(HEADER, vec![0, OLD, 2, 3]);
    heap.blocks.insert(OLD, vec![0; 9]);
    let mut allocator = Allocator {
        fail: true,
        change_count: None,
        calls: Vec::new(),
    };
    assert_eq!(
        resize_sound_rows_6c80(&mut heap, HEADER, 4, &mut allocator),
        Ok(0)
    );
    assert_eq!(heap.blocks[&HEADER], [0, OLD, 4, 3]);
    assert_eq!(allocator.calls, [(0x6c9b, 60)]);
}

#[test]
fn growing_rows_initializes_only_active_byte_and_handle() {
    let mut heap = Heap::default();
    heap.blocks.insert(HEADER, vec![0, OLD, 1, 1]);
    heap.blocks.insert(OLD, vec![10, 0x11223300, 42]);
    let mut allocator = Allocator {
        fail: false,
        change_count: None,
        calls: Vec::new(),
    };
    assert_eq!(
        resize_sound_rows_6c80(&mut heap, HEADER, 2, &mut allocator),
        Ok(3)
    );
    assert_eq!(heap.blocks[&HEADER], [0, NEW, 2, 3]);
    assert_eq!(
        heap.blocks[&NEW],
        [
            10,
            0x11223300,
            42,
            0xa5a5a5a5,
            0xa5a5a501,
            u32::MAX,
            0xa5a5a5a5,
            0xa5a5a501,
            u32::MAX
        ]
    );
    assert_eq!(allocator.calls, [(0x6c9b, 36), (0x6cf1, OLD)]);
}

#[test]
fn failed_append_uses_the_retained_block_after_publishing_count() {
    let mut heap = Heap::default();
    heap.blocks.insert(HEADER, vec![0, OLD, 3, 4]);
    heap.blocks.insert(OLD, vec![1, 2, 3, 0]);
    let mut allocator = Allocator {
        fail: true,
        change_count: None,
        calls: Vec::new(),
    };
    assert_eq!(
        append_sound_word_6b80(&mut heap, HEADER, HEADER + 8, &mut allocator),
        Ok(3)
    );
    assert_eq!(heap.blocks[&HEADER], [0, OLD, 4, 4]);
    assert_eq!(heap.blocks[&OLD], [1, 2, 3, 4]);
    assert_eq!(allocator.calls, [(0x6bb4, 32)]);
}

#[test]
fn allocator_mutations_are_observed_before_copy() {
    let mut heap = Heap::default();
    heap.blocks.insert(HEADER, vec![0, OLD, 3, 4, 0xdeadbeef]);
    heap.blocks.insert(OLD, vec![1, 2, 3, 4]);
    let mut allocator = Allocator {
        fail: false,
        change_count: Some(2),
        calls: Vec::new(),
    };
    assert_eq!(
        append_sound_word_6b80(&mut heap, HEADER, HEADER + 8, &mut allocator),
        Ok(3)
    );
    assert_eq!(&heap.blocks[&NEW][..4], &[1, 2, 0xa5a5_a5a5, 4]);
    assert_eq!(heap.blocks[&HEADER][2], 4);
    assert_eq!(allocator.calls, [(0x6bb4, 32), (0x6be2, OLD)]);
}

#[test]
fn retirement_clears_only_the_first_matching_active_byte() {
    let mut heap = Heap::default();
    heap.blocks.insert(HEADER, vec![0, OLD, 3, 3]);
    heap.blocks.insert(
        OLD,
        vec![10, 0xaabbcc01, 33, 20, 0x11223301, 34, 30, 0x44556601, 34],
    );
    assert_eq!(
        retire_sound_handle_6950(&mut heap, HEADER - 0x84, 34),
        Ok(3)
    );
    assert_eq!(
        heap.blocks[&OLD],
        [10, 0xaabbcc01, 33, 20, 0x11223300, 34, 30, 0x44556601, 34]
    );
    assert_eq!(
        retire_sound_handle_6950(&mut heap, HEADER - 0x84, 100),
        Ok(3)
    );
    assert_eq!(
        retire_sound_handle_6950(&mut heap, HEADER - 0x84, 33),
        Ok(0)
    );
}

#[test]
fn key_comparison_reads_the_second_operand_first_and_stops_on_difference() {
    let mut heap = Heap::default();
    assert_eq!(
        sound_keys_equal_71e0(&heap, HEADER, OLD),
        Err(TransformError::Read {
            rva: 0x1d1c0,
            address: OLD
        })
    );
    heap.blocks
        .insert(HEADER, vec![u32::from_le_bytes(*b"A\0xx")]);
    heap.blocks.insert(OLD, vec![u32::from_le_bytes(*b"B\0xx")]);
    assert_eq!(sound_keys_equal_71e0(&heap, HEADER, OLD), Ok(0));
}

#[test]
fn constructors_publish_the_table_after_the_empty_header() {
    for (kind, table) in [(0, 0x1e4f0), (1, 0x1e4f8), (2, 0x1e5f8)] {
        let mut heap = Heap::default();
        heap.blocks.insert(HEADER, vec![0xa5a5a5a5; 5]);
        let result = match kind {
            0 => construct_sound_archives_6990(&mut heap, HEADER, IMAGE),
            1 => construct_sound_words_69b0(&mut heap, HEADER, IMAGE),
            _ => construct_sound_payloads_6a70(&mut heap, HEADER, IMAGE),
        };
        assert_eq!(result, Ok(HEADER));
        assert_eq!(heap.blocks[&HEADER], [IMAGE + table, 0, 0, 0, 0xa5a5a5a5]);
    }
}

#[test]
#[ignore = "requires SHA-checked GOG images and the x86 Effect oracle"]
fn fixed_sound_rows_match_original() {
    let mut inputs = Vec::new();
    for op in 0..8 {
        for (count, capacity, requested, mode) in [
            (0, 0, 0, 0),
            (0, 4, 2, 1),
            (3, 4, 4, 1),
            (4, 8, 7, 0),
            (6, 6, 7, 1),
        ] {
            let mut p = fixture(op, 0x6ac0);
            for (at, value) in [
                (4, count),
                (8, capacity),
                (12, requested),
                (16, if op == 4 { 0 } else { mode }),
            ] {
                put(&mut p, at, value);
            }
            inputs.push(p);
        }
    }
    let expected = original(&inputs);
    for (i, (mut input, (eax, native))) in inputs.into_iter().zip(expected).enumerate() {
        assert_eq!(run(&mut input), eax, "case {i}");
        if let Some(at) = input.iter().zip(&native).position(|(a, b)| a != b) {
            panic!(
                "case {i}, byte {at:#x}: Rust {:02x}, original {:02x}",
                input[at], native[at]
            );
        }
    }
}

#[test]
#[ignore = "requires SHA-checked GOG images and the x86 Effect oracle"]
fn generated_sound_rows_match_original() {
    property::compare(
        "Effect.dll sound arrays and key comparison",
        property::seed(0x6ac0),
        1024,
        (any::<u32>(), any::<u64>()),
        |(choices, seed)| fixture(choices, seed),
        original,
        run,
    );
}
