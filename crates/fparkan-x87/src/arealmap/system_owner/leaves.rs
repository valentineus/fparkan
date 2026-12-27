use super::system_finalize_24af0;
use crate::arealmap::player::event::system_area_count_20300;
use crate::ngi32::driver::Heap;
use crate::{oracle, property};
use proptest::prelude::*;
use std::path::PathBuf;
use std::process::Command;

const SYSTEM: u32 = 0x4000;
const REQUEST: usize = 18 * 4;
const RESPONSE: usize = 17 * 4;
const BOUNDARIES: [u32; 7] = [0, 1, 163, 343, 0x7fff_ffff, 0x8000_0000, u32::MAX];

fn packet(operation: u32, eax: u32, owner: [u32; 16]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(REQUEST + RESPONSE);
    for value in [operation, eax].into_iter().chain(owner) {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let word = |i: usize| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap());
    let operation = word(0);
    let eax = word(1);
    let owner: Vec<_> = (2..18).map(word).collect();
    let mut heap = Heap::default();
    heap.blocks.insert(SYSTEM, owner);
    let result = match operation {
        0 => system_area_count_20300(&heap, SYSTEM),
        1 => system_finalize_24af0(SYSTEM, eax),
        _ => panic!("invalid System leaf operation {operation}"),
    };
    let reply = &mut bytes[REQUEST..];
    for (chunk, value) in reply
        .chunks_exact_mut(4)
        .zip(std::iter::once(result).chain(heap.blocks[&SYSTEM].iter().copied()))
    {
        chunk.copy_from_slice(&value.to_le_bytes());
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let oracle = std::env::var_os("FPARKAN_AREALMAP_SYSTEM_LEAVES_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-system-leaves.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut command = Command::new(oracle);
    command.arg(root.join("ArealMap.dll")).current_dir(root);
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn count_strategy() -> impl Strategy<Value = u32> {
    prop_oneof![3 => proptest::sample::select(BOUNDARIES.to_vec()), 7 => any::<u32>()]
}

#[test]
fn leaf_returns_and_owner_words() {
    for value in BOUNDARIES {
        let mut owner = [value ^ 0x55aa_55aa; 16];
        owner[0x28 / 4] = value;
        for operation in 0..=1 {
            let mut bytes = packet(operation, !value, owner);
            run(&mut bytes);
            let reply: Vec<_> = bytes[REQUEST..]
                .chunks_exact(4)
                .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
                .collect();
            assert_eq!(reply[0], if operation == 0 { value } else { !value });
            assert_eq!(&reply[1..], &owner);
        }
    }
}

#[test]
#[ignore = "requires the verified GOG ArealMap.dll and x86 System leaves oracle"]
fn leaves_match_native() {
    let boundaries: Vec<_> = (0..=1)
        .flat_map(|operation| {
            BOUNDARIES.into_iter().map(move |value| {
                let mut owner = [value ^ 0x55aa_55aa; 16];
                owner[0x28 / 4] = value;
                packet(operation, !value, owner)
            })
        })
        .collect();
    for (input, (expected_eax, expected)) in boundaries.iter().zip(original(&boundaries)) {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), expected_eax);
        assert_eq!(actual, expected);
    }
    for operation in 0..=1 {
        let rva = if operation == 0 { 0x20300 } else { 0x24af0 };
        property::compare(
            &format!("ArealMap.dll RVA {rva:#x}, System leaf"),
            property::seed(rva as u64),
            1024,
            (
                count_strategy(),
                any::<u32>(),
                proptest::array::uniform16(any::<u32>()),
            ),
            |(count, eax, mut owner)| {
                owner[0x28 / 4] = count;
                packet(operation, eax, owner)
            },
            original,
            run,
        );
    }
}
