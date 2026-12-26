use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

pub(super) fn command() -> Command {
    let exe = std::env::var_os("FPARKAN_IRON3D_AIM_TARGET_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/iron3d_aim_target.exe")
        });
    let dll = std::env::var_os("FPARKAN_ORIGINAL_IRON3D_DLL")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy\iron3d.dll".into());
    let mut command = Command::new(exe);
    command.arg(dll);
    command
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    oracle::standalone_results(command(), REQUEST, RESPONSE, inputs)
}

#[test]
#[ignore = "requires the x86 iron3d aim-target oracle and GOG iron3d.dll"]
fn fixed_matches_original() {
    let mut cases = vec![base()];
    let mut miss = base();
    miss.scene = 0;
    cases.push(miss);
    let mut disabled = base();
    disabled.owners[0].flags.fill(0xffff_fffe);
    cases.push(disabled);
    for span in [-288, -37, -36, -35, -1, 0, 1, 35, 36, 37, 288, 323] {
        let mut case = base();
        case.owners[0].span = span;
        cases.push(case);
    }
    for changes in [[2, 0, 0, 0], [0, 2, 1, 0], [0, 3, 3, 3], [1, 1, 2, 2]] {
        let mut case = base();
        case.changes = changes;
        cases.push(case);
    }
    let inputs: Vec<_> = cases.into_iter().map(encode).collect();
    for (input, (code, expected)) in inputs.iter().zip(native(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(execute(&mut actual), code);
        assert_eq!(actual, expected, "input {input:02x?}");
    }
}

#[test]
#[ignore = "requires the x86 iron3d aim-target oracle and GOG iron3d.dll"]
fn generated_matches_original() {
    let bits = || {
        prop_oneof![
            2 => any::<u32>(),
            3 => proptest::sample::select(vec![0, 1, 2, 3, 4, 0x8000_0000, u32::MAX]),
        ]
    };
    let row = || {
        proptest::sample::select(vec![
            0,
            1,
            2,
            3,
            4,
            5,
            6,
            7,
            0x7fff_ffff,
            0x8000_0000,
            u32::MAX,
        ])
    };
    let owner = (
        prop_oneof![2 => -288i32..=323, 3 => proptest::sample::select(vec![
            -288i32, -37, -36, -35, -1, 0, 1, 35, 36, 37, 288, 323,
        ])],
        bits(),
        bits(),
        proptest::array::uniform8(bits()),
        proptest::array::uniform8(row()),
    )
        .prop_map(|(span, count, id, flags, rows)| Owner {
            span,
            count,
            id,
            flags,
            rows,
        });
    let strategy = (
        0u32..3,
        proptest::array::uniform4(0u32..4),
        0usize..2,
        proptest::array::uniform2(owner),
    )
        .prop_map(|(scene, changes, initial, owners)| Case {
            scene,
            changes,
            initial,
            owners,
        });
    property::compare(
        "iron3d.dll RVA 0x91cd0",
        property::seed(0x91cd0),
        1024,
        strategy,
        encode,
        native,
        execute,
    );
}
