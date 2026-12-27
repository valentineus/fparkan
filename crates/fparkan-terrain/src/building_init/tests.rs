use super::*;
use crate::oracle;
use fparkan_binary::crt::vector_constructor_iterator;
use proptest::prelude::*;
use std::path::PathBuf;
use std::process::Command;

const BASE: u32 = 0x10000;
const WORDS: usize = 0xe8 / 4;
const REQUEST: usize = (3 + WORDS) * 4;
const RESPONSE: usize = (1 + WORDS) * 4;

fn packet(mode: u32, offset: u32, count: u32, words: &[u32]) -> Vec<u8> {
    assert_eq!(words.len(), WORDS);
    let mut packet = Vec::with_capacity(REQUEST + RESPONSE);
    for value in [mode, offset, count].iter().chain(words) {
        packet.extend_from_slice(&value.to_le_bytes());
    }
    packet.resize(REQUEST + RESPONSE, 0);
    packet
}

fn run(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let word = |i: usize| u32::from_le_bytes(packet[i * 4..i * 4 + 4].try_into().unwrap());
    let (mode, offset, count) = (word(0), word(1), word(2));
    assert!(mode <= 2 && count <= 10);
    if mode == 0 {
        assert!(offset <= 0xe8 - 8);
    } else if mode == 1 {
        assert!(offset <= 0xe8 - count * 8);
    }
    let words: Vec<_> = (0..WORDS).map(|i| word(i + 3)).collect();
    let mut heap = Heap::default();
    heap.blocks.insert(BASE, words);
    let eax = match mode {
        0 => initialize_379b0(&mut heap, BASE + offset),
        1 => vector_constructor_iterator(BASE + offset, 8, count, |address| {
            initialize_379b0(&mut heap, address)
        }),
        2 => {
            let mut result = 0;
            for index in 0..2 {
                result = vector_constructor_iterator(BASE + 4 + index * 0x74, 8, 10, |address| {
                    initialize_379b0(&mut heap, address)
                });
            }
            result
        }
        _ => unreachable!(),
    };
    packet[REQUEST..REQUEST + 4].copy_from_slice(&eax.to_le_bytes());
    for (i, value) in heap.blocks[&BASE].iter().enumerate() {
        let start = REQUEST + 4 + i * 4;
        packet[start..start + 4].copy_from_slice(&value.to_le_bytes());
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let exe = std::env::var_os("FPARKAN_TERRAIN_BUILDING_INIT_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/terrain-building-init.exe")
        });
    let mut command = Command::new(exe);
    command.arg(root.join("Terrain.dll")).arg("--stdio");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn two_records_initialize_only_the_ten_pairs_in_each() {
    let mut p = packet(2, 0, 0, &[0x5555_5555; WORDS]);
    run(&mut p);
    let result: Vec<_> = p[REQUEST..]
        .chunks_exact(4)
        .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
        .collect();
    assert_eq!(result[0], BASE + 0xc0);
    for record in 0..2 {
        let start = 1 + record * (0x74 / 4);
        assert_eq!(result[start], 0x5555_5555);
        for pair in result[start + 1..start + 21].chunks_exact(2) {
            assert_eq!(pair, [0, u32::MAX - 1]);
        }
        assert!(result[start + 21..start + 0x74 / 4]
            .iter()
            .all(|&word| word == 0x5555_5555));
    }
}

#[test]
fn a_failed_second_store_keeps_the_first_store() {
    let mut heap = Heap::default();
    heap.blocks.insert(BASE, vec![0x1234_5678]);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        initialize_379b0(&mut heap, BASE)
    }));
    assert!(result.is_err());
    assert_eq!(heap.blocks[&BASE], [0]);
}

#[test]
#[ignore = "requires GOG Terrain.dll and the x86 initializer oracle"]
fn fixed_vectors_match_original() {
    let words = std::array::from_fn::<_, WORDS, _>(|i| 0x1234_0000 | i as u32);
    let mut inputs = Vec::new();
    for offset in [0, 1, 4, 0x74, 0xe0] {
        inputs.push(packet(0, offset, 0, &words));
    }
    for count in [0, 1, 2, 10] {
        inputs.push(packet(1, 1, count, &words));
    }
    inputs.push(packet(2, 0, 0, &words));
    for (mut input, (eax, expected)) in inputs.iter().cloned().zip(original(&inputs)) {
        assert_eq!(run(&mut input), eax);
        assert_eq!(input, expected);
    }
}

#[test]
#[ignore = "requires GOG Terrain.dll and the x86 initializer oracle"]
fn generated_vectors_match_original() {
    property::compare(
        "Terrain.dll RVA 0x379b0/0x1330",
        property::seed(0x379b0),
        1024,
        (
            0_u32..3,
            0_u32..=10,
            any::<u32>(),
            prop::collection::vec(any::<u32>(), WORDS),
        ),
        |(mode, count, offset, words)| {
            let limit = if mode == 0 { 0xe0 } else { 0xe8 - count * 8 };
            packet(mode, offset % (limit + 1), count, &words)
        },
        original,
        run,
    );
}
