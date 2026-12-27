use super::*;

const IMAGE: u32 = 0x1000_0000;
const OBJECT: u32 = 0x5000;
const ARGUMENT: u32 = 0x7000;
const REQUEST: usize = 7 * 4;
const RESPONSE: usize = 4 + 0x140;

fn fixture(seed: u32, owner: u32, constants: &[u32]) -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(
        OBJECT,
        (0_u32..0x140 / 4)
            .map(|i| seed ^ i.wrapping_mul(0x9e37_79b9))
            .collect(),
    );
    heap.blocks.insert(ARGUMENT, vec![owner]);
    heap.blocks.insert(IMAGE + 0x66c48, constants.to_vec());
    heap
}

#[test]
fn constructor_initializes_fields_and_preserves_padding() {
    let constants = [0, u32::MAX, 0x8000_0000, 0x7fc0_0001, 0x1234_5678];
    for seed in [0, u32::MAX, 0x8000_0000, 0x1234_5678] {
        for owner in [0, u32::MAX, 0x8765_4321] {
            let mut heap = fixture(seed, owner, &constants);
            let mut expected: Vec<u8> = heap.blocks[&OBJECT]
                .iter()
                .copied()
                .flat_map(u32::to_le_bytes)
                .collect();
            expected[..0x136].fill(0);
            expected[0x138..0x13c].fill(0);
            for (offset, value) in [
                (0, IMAGE + 0x5987c),
                (4, constants[0]),
                (8, constants[1]),
                (0xc, constants[2]),
                (0x10, constants[3]),
                (0x14, constants[4]),
                (0x24, owner),
                (0x2c, IMAGE + 0x59888),
                (0x3c, 16),
                (0x94, IMAGE + 0x59884),
                (0xa8, IMAGE + 0x59880),
                (0xbc, IMAGE + 0x59880),
                (0xd0, IMAGE + 0x59884),
                (0x118, u32::MAX),
                (0x11c, u32::MAX),
                (0x120, u32::MAX),
                (0x124, u32::MAX),
            ] {
                expected[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            }
            assert_eq!(
                construct_embedded_1f290(&mut heap, OBJECT, ARGUMENT, IMAGE),
                OBJECT
            );
            let actual: Vec<_> = heap.blocks[&OBJECT]
                .iter()
                .copied()
                .flat_map(u32::to_le_bytes)
                .collect();
            assert_eq!(actual, expected);
            assert_eq!(heap.word(ARGUMENT, 0), owner);
        }
    }
}

#[test]
fn overlapping_constants_and_argument_are_read_in_instruction_order() {
    let base = IMAGE + 0x66c48;
    let mut heap = Heap::default();
    let mut words = vec![0xcccc_cccc; 0x140 / 4];
    words[..5].copy_from_slice(&[11, 22, 33, 44, 55]);
    heap.blocks.insert(base, words);
    assert_eq!(
        construct_embedded_1f290(&mut heap, base, base + 8, IMAGE),
        base
    );
    assert_eq!(heap.word(base + 4, 0), 11);
    assert_eq!(heap.word(base + 8, 0), 11);
    assert_eq!(heap.word(base + 0xc, 0), 33);
    assert_eq!(heap.word(base + 0x10, 0), 33);
    assert_eq!(heap.word(base + 0x14, 0), 55);
    assert_eq!(heap.word(base + 0x24, 0), 11);
}

#[test]
#[ignore = "requires x86 GOG Behavior.dll and the standalone oracle"]
fn generated_embedded_constructor_matches_original() {
    use crate::{oracle, property};
    use proptest::prelude::*;
    use std::{path::PathBuf, process::Command};

    let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/behavior_construct_chain.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    property::compare(
        "Behavior.dll RVA 0x1f290",
        property::seed(0x1f290),
        256,
        (any::<u32>(), any::<u32>(), any::<[u32; 5]>()),
        |(seed, owner, constants)| {
            let mut packet: Vec<_> = [seed, owner]
                .into_iter()
                .flat_map(u32::to_le_bytes)
                .collect();
            packet.extend(constants.into_iter().flat_map(u32::to_le_bytes));
            packet.resize(REQUEST + RESPONSE, 0);
            packet
        },
        |inputs| {
            let mut command = Command::new(&exe);
            command.arg(root.join("Behavior.dll")).arg("--embedded");
            oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
        },
        |data| {
            let words: Vec<_> = data[..REQUEST]
                .chunks_exact(4)
                .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
                .collect();
            let mut heap = fixture(words[0], words[1], &words[2..]);
            let result = construct_embedded_1f290(&mut heap, OBJECT, ARGUMENT, IMAGE);
            let mut output = Vec::with_capacity(RESPONSE);
            output.extend(result.to_le_bytes());
            output.extend(
                heap.blocks[&OBJECT]
                    .iter()
                    .copied()
                    .flat_map(u32::to_le_bytes),
            );
            data[REQUEST..].copy_from_slice(&output);
            0
        },
    );
}
