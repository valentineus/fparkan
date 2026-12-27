use super::query_mesh_6e50;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 5 * 4;
const RESPONSE: usize = 4 * 4;

fn word(bytes: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(bytes[index * 4..index * 4 + 4].try_into().unwrap())
}

fn packet(q: [u32; 5]) -> Vec<u8> {
    let mut bytes: Vec<_> = q.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let [iid, mesh_sub, mut out, before, after] = std::array::from_fn(|i| word(bytes, i));
    let eax = query_mesh_6e50(mesh_sub, iid, &mut out);
    for (slot, value) in bytes[REQUEST..]
        .chunks_exact_mut(4)
        .zip([eax, out, before, after])
    {
        slot.copy_from_slice(&value.to_le_bytes());
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_ANIMESH_MESH_INTERFACE_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/animesh_mesh_interface.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("AniMesh.dll")).arg("--stdio");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn interfaces_and_wrapping_addresses() {
    for mesh_sub in [0, 1, 4, 8, 0x0c, 0x10, 0x13, 0x14, 0x15, u32::MAX] {
        for iid in 0..=0x27 {
            let offset = match iid {
                0 | 1 | 0x18 => Some(0x10),
                0x0b => Some(0x14),
                0x20 => Some(0x0c),
                0x25 => Some(8),
                0x26 => Some(4),
                _ => None,
            };
            let mut out = 0xdead_beef;
            let eax = query_mesh_6e50(mesh_sub, iid, &mut out);
            assert_eq!(eax, u32::from(offset.is_some()), "iid {iid:#x}");
            assert_eq!(
                out,
                match offset {
                    Some(_) if mesh_sub == 0x14 => 0,
                    Some(offset) => mesh_sub.wrapping_sub(offset),
                    None => 0xdead_beef,
                },
                "iid {iid:#x}, mesh_sub {mesh_sub:#x}"
            );
        }
    }
    let mut out = 7;
    assert_eq!(query_mesh_6e50(0x1234, u32::MAX, &mut out), 0);
    assert_eq!(out, 7);
}

#[test]
#[ignore = "requires GOG AniMesh.dll and the standalone x86 fixture"]
fn fixed_vectors_match_original() {
    let mut inputs = Vec::new();
    for iid in (0..=0x27).chain([0x8000_0000, u32::MAX]) {
        for mesh_sub in [0, 1, 4, 8, 0x0c, 0x10, 0x13, 0x14, 0x15, u32::MAX] {
            for out in [0, 0xaabb_ccdd] {
                inputs.push(packet([iid, mesh_sub, out, 0x1357_2468, 0xdead_beef]));
            }
        }
    }
    for (input, (eax, expected)) in inputs.iter().zip(original(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), eax);
        assert_eq!(
            actual,
            expected,
            "request {:08x?}",
            (0..5).map(|i| word(input, i)).collect::<Vec<_>>()
        );
    }
}

#[test]
#[ignore = "requires GOG AniMesh.dll and the standalone x86 fixture"]
fn generated_vectors_match_original() {
    let iid = prop_oneof![
        5 => proptest::sample::select(vec![0, 1, 0x0b, 0x18, 0x20, 0x25, 0x26, 0x27]),
        4 => 0_u32..=0x26,
        1 => any::<u32>(),
    ];
    let mesh_sub = prop_oneof![
        3 => proptest::sample::select(vec![0, 1, 4, 8, 0x0c, 0x10, 0x13, 0x14, 0x15, u32::MAX]),
        3 => any::<u32>(),
    ];
    for seed in [
        property::seed(0x6e50),
        property::seed(0x1780_2591),
        property::seed(0x9e37_79b9),
    ] {
        property::compare(
            "AniMesh.dll RVA 0x6e50",
            seed,
            1024,
            (
                iid.clone(),
                mesh_sub.clone(),
                any::<u32>(),
                any::<u32>(),
                any::<u32>(),
            ),
            |(iid, mesh_sub, out, before, after)| packet([iid, mesh_sub, out, before, after]),
            original,
            run,
        );
    }
}
