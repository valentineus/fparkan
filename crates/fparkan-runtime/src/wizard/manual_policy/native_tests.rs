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
    let wizard = std::env::var_os("FPARKAN_ORIGINAL_WIZARD_DLL")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy\Wizard.dll".into());
    let control = std::env::var_os("FPARKAN_ORIGINAL_CONTROL_DLL")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy\Control.dll".into());
    let mut command = Command::new(exe);
    command.arg("--wizard").arg(wizard).arg(control);
    oracle::standalone_results(
        command,
        protocol::REQUEST_BYTES,
        protocol::REPLY_BYTES,
        inputs,
    )
}

fn compare_vectors(vectors: &[[u32; 36]]) {
    let inputs: Vec<_> = vectors.iter().copied().map(protocol::encode).collect();
    for (input, (eax, expected)) in inputs.iter().zip(original(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(protocol::execute(&mut actual), eax);
        assert_eq!(
            actual,
            expected,
            "wizard request {:?}",
            &input[..protocol::REQUEST_BYTES]
        );
    }
}

fn scenario(
    state: [u32; 14],
    provider: bool,
    manual: bool,
    source: u32,
    rows: &[(u32, u32)],
    steps: &[[u32; 3]],
) -> [u32; 36] {
    assert!(rows.len() <= 4 && (1..=3).contains(&steps.len()));
    let mut words = [0; 36];
    words[..14].copy_from_slice(&state);
    words[14..18].copy_from_slice(&[
        u32::from(provider),
        u32::from(manual),
        rows.len() as u32,
        source,
    ]);
    for (index, &(tag, category)) in rows.iter().enumerate() {
        assert!(tag <= 40);
        words[18 + index] = tag;
        words[22 + index] = category;
    }
    words[26] = steps.len() as u32;
    for (index, step) in steps.iter().enumerate() {
        assert!(step[0] <= 1);
        words[27 + index * 3..30 + index * 3].copy_from_slice(step);
    }
    words
}

#[test]
#[ignore = "requires target/oracle/manual_policy.exe and original Wizard.dll and Control.dll"]
fn native_wizard_vectors_and_masks() {
    let mut vectors = Vec::new();
    let base = [
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0x1234_5678,
        0x6655_4433,
        0xa5,
        0,
        0xb6,
        0,
    ];
    for provider in [false, true] {
        for manual in [false, true] {
            for behavior in 0..3 {
                for gate in [0, 1, 0xff] {
                    for policy in 0..5 {
                        let mut state = base;
                        state[11] = gate;
                        state[13] = behavior;
                        for count in 0..=4 {
                            let rows = &[(2, 4), (4, 2), (9, 5), (14, 1)][..count];
                            for source in 0..=1 {
                                vectors.push(scenario(
                                    state,
                                    provider,
                                    manual,
                                    source,
                                    rows,
                                    &[[0, 0xfff, policy], [1, 0, 0], [0, 0x20, policy]],
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
    // Native 0x2070 mask sweep starts with these eight words and policy 31.
    for mask in 0..0x400 {
        let mut state = base;
        state[..8].copy_from_slice(&[3, 0, 2, 3, 0, 3, 0, 2]);
        state[11] = 1;
        vectors.push(scenario(
            state,
            true,
            true,
            1,
            &[(2, 4), (4, 2)],
            &[[0, mask, 31], [1, 0, 0], [0, 0, u32::MAX]],
        ));
    }
    for tag in 0..=40 {
        for mask in [1, 2, 0x10, 0x20, 0x40, 0x80, 0x100, 0x200] {
            vectors.push(scenario(
                base,
                true,
                true,
                1,
                &[(tag, u32::MAX)],
                &[[0, mask, 3]],
            ));
        }
    }
    compare_vectors(&vectors);
}

fn policy() -> impl Strategy<Value = u32> {
    prop_oneof![4 => prop::sample::select(vec![0, 1, 2, 3, 4, 31, u32::MAX]), 1 => any::<u32>()]
}

fn byte() -> impl Strategy<Value = u32> {
    prop_oneof![3 => prop::sample::select(vec![0, 1, 2, 0xff]), 1 => 0u32..=255]
}

fn mask() -> impl Strategy<Value = u32> {
    prop_oneof![3 => prop::sample::select(vec![0, 1, 2, 0x10, 0x20, 0x40, 0x80, 0x100, 0x200, 0xfff, u32::MAX]), 1 => any::<u32>()]
}

#[test]
#[ignore = "requires target/oracle/manual_policy.exe and original Wizard.dll and Control.dll"]
fn native_wizard_matches_order_and_state() {
    let strategy = (
        prop::array::uniform8(policy()),
        (any::<u32>(), any::<u32>(), byte(), byte(), byte(), policy()),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        0usize..=4,
        prop::array::uniform4((0u32..=40, policy())),
        prop::collection::vec((0u32..2, mask(), policy()), 1..=3),
    )
        .prop_map(
            |(
                policies,
                (word_50, motion, enabled, gate, mirror, behavior),
                provider,
                manual,
                source,
                count,
                rows,
                steps,
            )| {
                let mut state = [0; 14];
                state[..8].copy_from_slice(&policies);
                state[8..].copy_from_slice(&[word_50, motion, enabled, gate, mirror, behavior]);
                let steps: Vec<_> = steps
                    .into_iter()
                    .map(|(entry, mask, policy)| [entry, mask, policy])
                    .collect();
                scenario(
                    state,
                    provider,
                    manual,
                    u32::from(source),
                    &rows[..count],
                    &steps,
                )
            },
        );
    property::compare(
        "Wizard.dll RVAs 0x2070/0x3890",
        property::seed(0x20703890),
        512,
        strategy,
        protocol::encode,
        original,
        protocol::execute,
    );
}
