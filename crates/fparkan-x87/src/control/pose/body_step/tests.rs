use super::*;
use crate::control::pose::interpolation::PoseInterpolationState;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

mod leaves;
mod native;

mod packet {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tools/oracle/control_body_step_packet.rs"
    ));
}

fn oracle_command() -> Command {
    let exe = std::env::var_os("FPARKAN_CONTROL_BODY_STEP_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-body-step.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    command
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn short(bytes: &[u8], at: usize) -> u16 {
    packet::short(bytes, at)
}

fn words<const N: usize>(bytes: &[u8], at: usize) -> [u32; N] {
    std::array::from_fn(|i| word(bytes, at + 4 * i))
}

fn put_words(bytes: &mut [u8], at: usize, values: &[u32]) {
    for (i, value) in values.iter().enumerate() {
        bytes[at + 4 * i..at + 4 * i + 4].copy_from_slice(&value.to_le_bytes());
    }
}

fn read_stack(bytes: &[u8], at: usize) -> X87Stack {
    assert_eq!(short(bytes, at), 0x007f);
    X87Stack {
        status: short(bytes, at + 4),
        tags: short(bytes, at + 8),
        st: std::array::from_fn(|i| {
            bytes[at + 28 + i * 10..at + 38 + i * 10]
                .try_into()
                .unwrap()
        }),
    }
}

fn put_stack(bytes: &mut [u8], at: usize, stack: &X87Stack) {
    bytes[at..at + 2].copy_from_slice(&0x007f_u16.to_le_bytes());
    bytes[at + 4..at + 6].copy_from_slice(&stack.status.to_le_bytes());
    bytes[at + 8..at + 10].copy_from_slice(&stack.tags.to_le_bytes());
    bytes[at + 28..at + 108].copy_from_slice(stack.st.as_flattened());
}
