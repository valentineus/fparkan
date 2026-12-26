use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 16;
const OBJECT_SIZE: usize = 0x68;
const RESPONSE: usize = 8 + OBJECT_SIZE + 12;

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn packet(initial: u32, mask: u32, scene: u32, kind: u32) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (offset, value) in [initial, mask, scene, kind].into_iter().enumerate() {
        put(&mut bytes, 4 * offset, value);
    }
    bytes
}

fn rust_result(bytes: &mut [u8]) -> u32 {
    let initial = word(bytes, 0);
    let mut flags = CollisionObjectFlags::from_word(initial);
    let result = publish_flags_1f670(&mut flags, word(bytes, 4));
    put(bytes, REQUEST, result);
    put(bytes, REQUEST + 4, flags.word());
    // The native fixture XORs the complete object before and after the call.
    put(bytes, REQUEST + 8 + 0x30, initial ^ flags.word());
    // Child allocations, the live x87 register payload, and MXCSR survive.
    for offset in [8 + OBJECT_SIZE, 12 + OBJECT_SIZE, 16 + OBJECT_SIZE] {
        put(bytes, REQUEST + offset, 1);
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_COLLISION_FLAGS_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-collision-flags.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("AniMesh.dll"));
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn combinations() -> impl Iterator<Item = (u32, u32)> {
    (0u32..8).map(|bits| {
        let mask = if bits & 1 != 0 { 0x0002_0000 } else { 0 }
            | if bits & 2 != 0 { 0x0400_0000 } else { 0 }
            | if bits & 4 != 0 { 4 } else { 0 };
        let expected = ((bits & 1) << 1) | ((bits & 2) << 1) | if bits & 4 == 0 { 8 } else { 0 };
        (mask, expected)
    })
}

#[test]
fn all_flag_combinations_preserve_other_bits() {
    assert_eq!(CollisionObjectFlags::new().word(), 0);
    let mut live = CollisionObjectFlags::new();
    assert_eq!(publish_flags_1f670(&mut live, 0x0008_50c7), 0);
    for initial in [0, u32::MAX, 0x5aa5_5aa5, 0x850c7] {
        for (mask, expected) in combinations() {
            let mut object = CollisionObjectFlags::from_word(initial);
            let expected = (initial & !14) | expected;
            assert_eq!(publish_flags_1f670(&mut object, mask), expected);
            assert_eq!(object.word(), expected);
        }
    }
}

#[test]
#[ignore = "requires the x86 collision flags oracle and GOG DLLs"]
fn flags_fixed_match_original() {
    let mut inputs = vec![packet(0, 0x0008_50c7, 0, 0)];
    for kind in [0, 1, 3, 4, 9] {
        for initial in [0, u32::MAX, 0x5aa5_5aa5] {
            for (mask, _) in combinations() {
                inputs.push(packet(initial, mask, 0x1234_5678, kind));
            }
        }
    }
    for (input, (returned, expected)) in inputs.iter().zip(original(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(rust_result(&mut actual), returned);
        assert_eq!(actual, expected, "input {input:02x?}");
    }
}

#[test]
#[ignore = "requires the x86 collision flags oracle and GOG DLLs"]
fn flags_match_original_property() {
    let strategy = (
        any::<u32>(),
        any::<u32>(),
        any::<u32>(),
        prop::sample::select(vec![0u32, 1, 3, 4, 9]),
    );
    for seed in [property::seed(0x1f670), property::seed(0x1f670) ^ 0xabc1] {
        property::compare(
            "Control.dll RVA 0x1f670",
            seed,
            512,
            strategy.clone(),
            |(initial, mask, scene, kind)| packet(initial, mask, scene, kind),
            original,
            rust_result,
        );
    }
}
