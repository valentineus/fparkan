use super::query_owner_76f0;
use crate::oracle;
use std::{path::PathBuf, process::Command};

const BASE: u32 = 0x1000_0000;
const SENTINEL: u32 = 0x8765_4321;
const REQUEST: usize = 16;
const RESPONSE: usize = 8;

fn packet(selector: u32, field: u32, initial: u32, null_owner: bool) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(REQUEST + RESPONSE);
    for word in [selector, field, initial, u32::from(null_owner)] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    let word = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let interface = if word(12) != 0 { 0x14 } else { BASE + 0x14 };
    let mut output = word(8);
    let status = query_owner_76f0(interface, word(0), word(4), &mut output);
    bytes[REQUEST..REQUEST + 4].copy_from_slice(&status.to_le_bytes());
    bytes[REQUEST + 4..].copy_from_slice(&output.to_le_bytes());
    0
}

fn cases() -> Vec<Vec<u8>> {
    let mut cases = Vec::new();
    for selector in (0..=0x205).chain([0x206, 0x7fff_ffff, 0x8000_0000, u32::MAX]) {
        for field in [0, 0x2468_ace0] {
            cases.push(packet(selector, field, SENTINEL, false));
        }
    }
    // These branches test the adjusted owner before any memory dereference.
    for selector in [0, 0xa, 0x16, 0x26, 0x202, 0x204] {
        cases.push(packet(selector, 0, SENTINEL, true));
    }
    cases
}

#[test]
fn output_and_status_follow_separate_branches() {
    for (selector, field, status, output) in [
        (0, 0, 1, BASE),
        (0xa, 0, 1, BASE),
        (7, 0, 0, 0),
        (7, 0x2468_ace0, 1, 0x2468_ace0),
        (0x16, 0, 1, BASE + 4),
        (0x26, 0, 1, BASE + 0x10),
        (0x202, 0, 1, BASE + 8),
        (0x204, 0, 1, BASE + 0xc),
        (u32::MAX, 0, 0, SENTINEL),
        (u32::MAX, 0x2468_ace0, 1, SENTINEL),
    ] {
        let mut actual = SENTINEL;
        assert_eq!(
            query_owner_76f0(BASE + 0x14, selector, field, &mut actual),
            status
        );
        assert_eq!(actual, output);
    }
    for selector in [0, 0xa, 0x16, 0x26, 0x202, 0x204] {
        let mut output = SENTINEL;
        assert_eq!(query_owner_76f0(0x14, selector, 0, &mut output), 1);
        assert_eq!(output, 0);
    }
}

#[test]
#[ignore = "requires the x86 Control.dll oracle built by build-control-owner-query.ps1"]
fn native_all_selectors_and_output_slots() {
    let exe = std::env::var_os("FPARKAN_CONTROL_OWNER_QUERY_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-owner-query.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    let inputs = cases();
    let expected = oracle::standalone_results(command, REQUEST, RESPONSE, &inputs);
    for (i, (input, (eax, native))) in inputs.iter().zip(expected).enumerate() {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), eax, "case {i}");
        assert_eq!(actual, native, "Control.dll +0x76f0 case {i}: {input:02x?}");
    }
}
