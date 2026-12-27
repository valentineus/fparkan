use super::{sample_offset_294b0, zero_sample_offset_21810};
use crate::{oracle, property, X87Stack};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 92;
const RESPONSE: usize = 88;
const ONE: [u8; 10] = [0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f];

fn real(hex: &str) -> [u8; 10] {
    assert_eq!(hex.len(), 20);
    std::array::from_fn(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
}

fn packet(getter: u32, offset: u32, stack: X87Stack) -> Vec<u8> {
    let mut data = Vec::with_capacity(REQUEST + RESPONSE);
    data.extend_from_slice(&getter.to_le_bytes());
    data.extend_from_slice(&offset.to_le_bytes());
    data.extend_from_slice(&stack.status.to_le_bytes());
    data.extend_from_slice(&stack.tags.to_le_bytes());
    data.extend_from_slice(stack.st.as_flattened());
    assert_eq!(data.len(), REQUEST);
    data.resize(REQUEST + RESPONSE, 0);
    data
}

fn evaluate(data: &[u8]) -> [u8; RESPONSE] {
    assert_eq!(data.len(), REQUEST);
    let word = |i| u32::from_le_bytes(data[i..i + 4].try_into().unwrap());
    let short = |i| u16::from_le_bytes(data[i..i + 2].try_into().unwrap());
    let mut stack = X87Stack {
        status: short(8),
        tags: short(10),
        st: std::array::from_fn(|i| data[12 + 10 * i..22 + 10 * i].try_into().unwrap()),
    };
    match word(0) {
        0 => sample_offset_294b0(word(4), &mut stack),
        1 => zero_sample_offset_21810(&mut stack),
        _ => panic!("unknown getter"),
    }
    let mut out = [0; RESPONSE];
    for (i, value) in [0x007f_u16, stack.status, stack.tags, 0].iter().enumerate() {
        out[2 * i..2 * i + 2].copy_from_slice(&value.to_le_bytes());
    }
    out[8..].copy_from_slice(stack.st.as_flattened());
    out
}

fn run(data: &mut [u8]) -> u32 {
    let (input, output) = data.split_at_mut(REQUEST);
    output.copy_from_slice(&evaluate(input));
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_TURRET_OFFSET_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-turret-offset.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn occupied(full: bool) -> X87Stack {
    let mut stack = X87Stack::EMPTY;
    if full {
        stack.tags = 0;
        stack.st.fill(ONE);
    } else {
        stack.status = 0x3800;
        stack.tags = 0x3fff;
        stack.st[0] = ONE;
    }
    stack
}

#[test]
fn getters_match_native_vectors() {
    // Each result includes the complete logical x87 register image.
    let cases = [
        (
            0,
            0,
            X87Stack::EMPTY,
            0x3800,
            0x7fff,
            "00000000000000000000",
        ),
        (
            0,
            0x8000_0000,
            X87Stack::EMPTY,
            0x3800,
            0x7fff,
            "00000000000000000080",
        ),
        (
            0,
            1,
            X87Stack::EMPTY,
            0x3802,
            0x3fff,
            "00000000000000806a3f",
        ),
        (
            0,
            0x7f81_2345,
            X87Stack::EMPTY,
            0x3801,
            0xbfff,
            "00000000004523c1ff7f",
        ),
        (
            0,
            0xffc5_4321,
            X87Stack::EMPTY,
            0x3800,
            0xbfff,
            "00000000002143c5ffff",
        ),
        (
            0,
            0x3f80_0000,
            occupied(false),
            0x3000,
            0x0fff,
            "0000000000000080ff3f",
        ),
        (
            0,
            0x7f80_0000,
            occupied(true),
            0x3a41,
            0x8000,
            "00000000000000c0ffff",
        ),
        (
            1,
            0x7f81_2345,
            X87Stack::EMPTY,
            0x3800,
            0x7fff,
            "00000000000000000000",
        ),
    ];
    for (i, (getter, offset, stack, status, tags, top)) in cases.into_iter().enumerate() {
        let input = packet(getter, offset, stack);
        let mut expected = X87Stack {
            status,
            tags,
            ..X87Stack::EMPTY
        };
        expected.st[0] = real(top);
        if i == 5 {
            expected.st[1] = ONE;
        }
        if i == 6 {
            expected.st[1..].fill(ONE);
        }
        let mut bytes = Vec::new();
        for word in [0x007f_u16, expected.status, expected.tags, 0] {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        bytes.extend_from_slice(expected.st.as_flattened());
        assert_eq!(evaluate(&input[..REQUEST]).as_slice(), bytes, "case {i}");
    }
}

#[test]
#[ignore = "requires the 32-bit control-turret-offset.exe and GOG DLLs"]
fn getters_generated_match_original() {
    let offsets = prop_oneof![
        4 => any::<u32>(),
        4 => proptest::sample::select(vec![
            0, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff, 0x0080_0000,
            0x3f80_0000, 0xbf80_0000, 0x7f80_0000, 0xff80_0000,
            0x7f81_2345, 0xff81_2345, 0x7fc5_4321, 0xffc5_4321,
        ]),
    ];
    let strategy = (
        0_u32..2,
        offsets,
        0_u16..8,
        0_usize..=8,
        any::<u16>(),
        any::<u8>(),
    );
    for seed in [property::seed(0x21810), property::seed(0x294b0)] {
        property::compare(
            "Control.dll RVA 0x21810 and 0x294b0",
            seed,
            1024,
            strategy.clone(),
            |(getter, offset, top, depth, flags, signs)| {
                let mut stack = X87Stack::EMPTY;
                stack.status = (top << 11) | (flags & 0x473f);
                for i in 0..8 {
                    stack.st[i] = ONE;
                    if signs & (1 << i) != 0 {
                        stack.st[i][9] |= 0x80;
                    }
                    if i < depth {
                        let physical = (usize::from(top) + i) & 7;
                        stack.tags &= !(3 << (2 * physical));
                    }
                }
                packet(getter, offset, stack)
            },
            original,
            run,
        );
    }
}
