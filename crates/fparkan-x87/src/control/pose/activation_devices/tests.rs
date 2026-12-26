use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 16;
const RESPONSE: usize = 24;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, words: &[u32]) {
    for (i, value) in words.iter().enumerate() {
        bytes[at + i * 4..at + i * 4 + 4].copy_from_slice(&value.to_le_bytes());
    }
}

fn packet(kind: u32, device_words: [u32; 3]) -> Vec<u8> {
    let mut packet = vec![0; REQUEST + RESPONSE];
    put(&mut packet, 0, &[kind]);
    put(&mut packet, 4, &device_words);
    packet
}

fn run(packet: &mut [u8]) -> u32 {
    let kind = word(packet, 0);
    let mut device_words = [word(packet, 4), word(packet, 8), word(packet, 12)];
    let mut flag = device_words[1] as u8;
    let mut calls = 0;
    let mut returned = 0;
    latch_scene_kind_22b00(&mut flag, || {
        calls += 1;
        returned = kind;
        Ok::<_, ()>(kind)
    })
    .unwrap();
    device_words[1] = (device_words[1] & !0xff) | u32::from(flag);
    put(packet, REQUEST + 4, &device_words);
    put(packet, REQUEST + 16, &[calls, returned]);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_ACTIVATION_DEVICES_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-pose-activation/control-activation-devices.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("AniMesh.dll"));
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn latch_preserves_every_other_kind_and_old_byte() {
    for kind in [0, 1, 2, 3, 4, 0x103, 0x8000_0003, u32::MAX] {
        for old in 0..=u8::MAX {
            let mut flag = old;
            let mut calls = 0;
            let result = latch_scene_kind_22b00(&mut flag, || {
                calls += 1;
                Ok::<_, ()>(kind)
            });
            assert_eq!(result, Ok(()));
            assert_eq!(calls, 1);
            assert_eq!(flag, if kind == 3 { 1 } else { old });
        }
    }
}

#[test]
fn query_error_preserves_latch() {
    let mut flag = 0x92;
    let mut calls = 0;
    assert_eq!(
        latch_scene_kind_22b00(&mut flag, || {
            calls += 1;
            Err("scene unavailable")
        }),
        Err("scene unavailable")
    );
    assert_eq!(calls, 1);
    assert_eq!(flag, 0x92);
}

#[test]
#[ignore = "requires the 32-bit activation devices oracle and GOG DLLs"]
fn boundary_vectors_match_original() {
    let inputs: Vec<_> = [0, 1, 2, 3, 4, 0x103, 0x8000_0003, u32::MAX]
        .into_iter()
        .flat_map(|kind| {
            [0, 1, 0x89, 0xff]
                .map(|flag| packet(kind, [0x0123_4567, 0x89ab_cd00 | flag, 0xfedc_ba98]))
        })
        .collect();
    for (input, (status, expected)) in inputs.iter().zip(original(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), status);
        assert_eq!(actual, expected, "kind {:08x}", word(input, 0));
    }
}

#[test]
#[ignore = "requires the 32-bit activation devices oracle and GOG DLLs"]
fn generated_latch_matches_original() {
    let kind = prop_oneof![
        4 => Just(3_u32),
        3 => proptest::sample::select(vec![0_u32, 1, 2, 4, 0x103, 0x8000_0003, u32::MAX]),
        3 => any::<u32>(),
    ];
    let strategy = (kind, proptest::array::uniform3(any::<u32>()));
    for seed in [property::seed(0x22b00), property::seed(0x22b01)] {
        property::compare(
            "Control.dll RVA 0x22b00",
            seed,
            256,
            strategy.clone(),
            |(kind, device_words)| packet(kind, device_words),
            original,
            run,
        );
    }
}
