use super::*;
use crate::{oracle, property};
use proptest::{
    array::{uniform16, uniform3},
    prelude::*,
};
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 252;
const RESPONSE: usize = 168;
const DIRECTION: u32 = 0x0400_0000;
const ONE: u32 = 0x3f80_0000;
const TWO: u32 = 0x4000_0000;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn short(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}

fn words<const N: usize>(bytes: &[u8], at: usize) -> [u32; N] {
    std::array::from_fn(|i| word(bytes, at + i * 4))
}

fn put_words(bytes: &mut Vec<u8>, values: &[u32]) {
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
}

fn evaluate(request: &[u8]) -> [u8; RESPONSE] {
    assert_eq!(request.len(), REQUEST);
    assert!(word(request, 12) < 4);
    let current = words(request, 28);
    let mut previous = words(request, 92);
    let mut cached = words(request, 156);
    let mut stack = X87Stack {
        status: short(request, 168),
        tags: short(request, 170),
        st: std::array::from_fn(|i| request[172 + i * 10..182 + i * 10].try_into().unwrap()),
    };
    save_pose_history_145b0(&current, &mut previous, &mut cached);
    let rate = movement_rate_28990(
        word(request, 24),
        word(request, 0),
        word(request, 4),
        &mut stack,
    );
    let mut response = Vec::with_capacity(RESPONSE);
    put_words(&mut response, &previous);
    put_words(&mut response, &cached);
    put_words(&mut response, &[rate]);
    for value in [0x007f, stack.status, stack.tags, 0] {
        response.extend_from_slice(&value.to_le_bytes());
    }
    response.extend_from_slice(stack.st.as_flattened());
    response.try_into().unwrap()
}

fn run(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let response = evaluate(&packet[..REQUEST]);
    packet[REQUEST..].copy_from_slice(&response);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_PHASE_LEAVES_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-pose-phase-leaves.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn fixed(case: usize) -> Vec<u8> {
    let (flags, z, divisor, selector, occupied) = match case {
        0 => (0, ONE, TWO, 0, false),
        1 => (DIRECTION, ONE, TWO, 1, false),
        2 => (0, 0x8000_0000, TWO, 2, false),
        3 => (DIRECTION, 1, ONE, 3, false),
        4 => (0, ONE, 0x8000_0000, 0, true),
        5 => (DIRECTION, 0x7f80_0000, 0x7f80_0000, 1, false),
        6 => (0, 0x7f81_2345, 0x7fc5_6789, 2, false),
        7 => (DIRECTION, 0x7f7f_ffff, 0x0080_0000, 3, true),
        _ => panic!("unknown fixed case"),
    };
    let mut packet = Vec::with_capacity(REQUEST + RESPONSE);
    put_words(&mut packet, &[flags, divisor, 0xdead_beef, selector]);
    put_words(&mut packet, &[0x7f81_2345, 0xff80_0001, z]);
    let current: [u32; 16] = std::array::from_fn(|i| 0x3f80_0000 + i as u32 * 0x0010_0001);
    let previous: [u32; 16] = std::array::from_fn(|i| 0x7f81_1230 + i as u32);
    put_words(&mut packet, &current);
    put_words(&mut packet, &previous);
    put_words(&mut packet, &[0x7fc0_1234, 0x8000_0000, ONE]);
    let mut stack = X87Stack::EMPTY;
    if occupied {
        stack.status = 0x3820;
        stack.tags = 0x3fff;
        stack.st[0][7..].copy_from_slice(&[0x80, 0xff, 0x3f]);
    }
    packet.extend_from_slice(&stack.status.to_le_bytes());
    packet.extend_from_slice(&stack.tags.to_le_bytes());
    packet.extend_from_slice(stack.st.as_flattened());
    assert_eq!(packet.len(), REQUEST);
    packet.resize(REQUEST + RESPONSE, 0);
    packet
}

fn unhex(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len() % 2, 0);
    hex.as_bytes()
        .chunks_exact(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

#[test]
fn phase_leaves_match_native_vectors() {
    for (case, expected_tail) in FIXED_TAILS.iter().enumerate() {
        let request = fixed(case);
        let response = evaluate(&request[..REQUEST]);
        assert_eq!(&response[..64], &request[28..92], "case {case} matrix");
        assert_eq!(&response[64..76], &[0; 12], "case {case} cached delta");
        assert_eq!(
            &response[76..],
            unhex(expected_tail),
            "case {case} arithmetic"
        );
    }
}

fn word_strategy() -> impl Strategy<Value = u32> {
    prop_oneof![
        3 => any::<u32>(),
        3 => any::<u32>().prop_map(|bits| (bits & 0x807f_ffff) | 0x3f00_0000),
        4 => proptest::sample::select(vec![
            0, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff, 0x0080_0000,
            0x3f00_0000, ONE, 0xbf80_0000, TWO, 0x7f7f_ffff, 0xff7f_ffff,
            0x7f80_0000, 0xff80_0000, 0x7fc1_2345, 0xffc5_4321,
            0x7f81_2345, 0xff81_2345,
        ]),
    ]
}

#[test]
#[ignore = "requires the 32-bit control-pose-phase-leaves.exe and GOG DLLs"]
fn phase_leaves_generated_matches_original() {
    let strategy = || {
        (
            (any::<u32>(), any::<bool>(), 0_u32..4),
            (word_strategy(), word_strategy(), word_strategy()),
            uniform3(word_strategy()),
            uniform16(word_strategy()),
            uniform16(word_strategy()),
            uniform3(word_strategy()),
            (any::<u16>(), any::<bool>()),
        )
    };
    for seed in [property::seed(0x145b0), property::seed(0x28990)] {
        property::compare(
            "Control.dll RVA 0x145b0 and 0x28990",
            seed,
            1024,
            strategy(),
            |(
                (flags, direction, selector),
                (divisor, old_rate, z),
                mut vector,
                current,
                previous,
                cached,
                (status, occupied),
            )| {
                let mut packet = Vec::with_capacity(REQUEST + RESPONSE);
                let flags = (flags & !DIRECTION) | if direction { DIRECTION } else { 0 };
                put_words(&mut packet, &[flags, divisor, old_rate, selector]);
                vector[2] = z;
                put_words(&mut packet, &vector);
                put_words(&mut packet, &current);
                put_words(&mut packet, &previous);
                put_words(&mut packet, &cached);
                let mut stack = X87Stack::EMPTY;
                if occupied {
                    stack.tags = 0x3fff;
                    stack.st[0][7..].copy_from_slice(&[0x80, 0xff, 0x3f]);
                }
                stack.status = (if occupied { 0x3800 } else { 0 }) | (status & 0x473f);
                packet.extend_from_slice(&stack.status.to_le_bytes());
                packet.extend_from_slice(&stack.tags.to_le_bytes());
                packet.extend_from_slice(stack.st.as_flattened());
                assert_eq!(packet.len(), REQUEST);
                packet.resize(REQUEST + RESPONSE, 0);
                packet
            },
            original,
            run,
        );
    }
}

const FIXED_TAILS: [&str; 8] = [
    // negative-direction
    concat!(
        "000000bf7f000000ffff00000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000080febf",
    ),
    // positive-direction
    concat!(
        "0000003f7f000000ffff00000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000080fe3f",
    ),
    // signed-zero
    concat!(
        "000000007f000000ffff00000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "00000000000000000000000000000000000000000000000000000000",
    ),
    // positive-subnormal
    concat!(
        "010000007f000200ffff00000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "00000000000000000000000000000000000000000000000000806a3f",
    ),
    // masked-zero-divisor
    concat!(
        "0000807f7f002438ff3f00000000000000000080ff3f00000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000080ff7f",
    ),
    // masked-infinity
    concat!(
        "0000c0ff7f000100ffff00000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "00000000000000000000000000000000000000000000000000c0ffff",
    ),
    // nan-payload
    concat!(
        "8967c57f7f000100ffff00000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "00000000000000000000000000000000000000000000008967c5ff7f",
    ),
    // overflow
    concat!(
        "0000807f7f00283aff3f00000000000000000080ff3f00000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000fffffffc40",
    ),
];
