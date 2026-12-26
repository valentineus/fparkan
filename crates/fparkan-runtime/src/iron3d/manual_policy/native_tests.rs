//! Batch checks of the owner callbacks in iron3d.dll.
mod protocol;

use crate::{oracle, property};
use proptest::prelude::*;
use std::path::PathBuf;
use std::process::Command;

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_MANUAL_POLICY_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/oracle/manual_policy.exe")
        });
    let dll = std::env::var_os("FPARKAN_ORIGINAL_IRON3D_DLL")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy\iron3d.dll".into());
    let mut command = Command::new(exe);
    command.arg("--owner").arg(dll);
    oracle::standalone_results(
        command,
        protocol::REQUEST_BYTES,
        protocol::REPLY_BYTES,
        inputs,
    )
}

fn compare_vectors(vectors: &[[u32; 9]]) {
    let inputs: Vec<_> = vectors.iter().copied().map(protocol::encode).collect();
    for (input, (eax, expected)) in inputs.iter().zip(original(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(protocol::execute(&mut actual), eax);
        assert_eq!(
            actual,
            expected,
            "owner request {:?}",
            &input[..protocol::REQUEST_BYTES]
        );
    }
}

#[test]
#[ignore = "requires target/oracle/manual_policy.exe and original iron3d.dll"]
fn native_owner_vectors_and_reentrant_changes() {
    const HERO: u32 = 0x0102_0000;
    let mut vectors = Vec::new();
    for (kind, mode, request, status) in [
        (HERO, 0, 1, 0),
        (HERO, 0, 0, 1),
        (0, 0, 1, 0),
        (0, 1, 1, 0),
        (0, 2, 1, 1),
        (0, 2, 0, 1),
        (0, 0, 2, 0x6a),
        (0, 3, 1, 0),
        (HERO, 2, 1, 0x12),
        (HERO ^ 1, u32::MAX, u32::MAX, 0xff),
    ] {
        vectors.push([kind, mode, request, status, u32::MAX, 0, 0, 0, 0]);
        for index in 0..8 {
            for mask in 1..8 {
                vectors.push([kind, mode, request, status, index, mask, HERO, 2, 0x56]);
                vectors.push([kind, mode, request, status, index, mask, 0, 0, 0xa5]);
            }
        }
    }
    compare_vectors(&vectors);
}

fn mode() -> impl Strategy<Value = u32> {
    prop_oneof![4 => prop::sample::select(vec![0, 1, 2, 3, 0x8000_0000, u32::MAX]), 1 => any::<u32>()]
}

fn kind() -> impl Strategy<Value = u32> {
    prop_oneof![4 => prop::sample::select(vec![0, 0x0102_0000, 0x0101_0000, 0x0102_0001]), 1 => any::<u32>()]
}

#[test]
#[ignore = "requires target/oracle/manual_policy.exe and original iron3d.dll"]
fn native_owner_matches_callbacks_and_state() {
    let strategy = (
        kind(),
        mode(),
        mode(),
        any::<u8>(),
        prop_oneof![3 => 0u32..8, 1 => Just(u32::MAX)],
        0u32..8,
        kind(),
        mode(),
        any::<u8>(),
    )
        .prop_map(
            |(kind, mode, request, status, index, mask, new_kind, new_mode, new_status)| {
                [
                    kind,
                    mode,
                    request,
                    u32::from(status),
                    index,
                    mask,
                    new_kind,
                    new_mode,
                    u32::from(new_status),
                ]
            },
        );
    property::compare(
        "iron3d.dll RVA 0x75440",
        property::seed(0x75440),
        1024,
        strategy,
        protocol::encode,
        original,
        protocol::execute,
    );
}
