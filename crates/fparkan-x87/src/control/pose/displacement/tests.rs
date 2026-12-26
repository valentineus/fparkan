use super::*;
use crate::{oracle, property};
use proptest::{
    array::{uniform16, uniform3},
    prelude::*,
};
use std::{path::PathBuf, process::Command};

mod direction;
mod direction_live;
mod live;

const REQUEST: usize = 184;
const RESPONSE: usize = 168;
const ONE: u32 = 0x3f80_0000;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn short(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}

fn words<const N: usize>(bytes: &[u8], at: usize) -> [u32; N] {
    std::array::from_fn(|i| word(bytes, at + 4 * i))
}

fn put_words(bytes: &mut Vec<u8>, words: &[u32]) {
    for word in words {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
}

fn evaluate(request: &[u8]) -> [u8; RESPONSE] {
    assert_eq!(request.len(), REQUEST);
    let mut current = words(request, 24);
    let mut velocity = words(request, 88);
    let vector = words(request, 12);
    let mut stack = X87Stack {
        status: short(request, 100),
        tags: short(request, 102),
        st: std::array::from_fn(|i| request[104 + 10 * i..114 + 10 * i].try_into().unwrap()),
    };
    match word(request, 0) {
        0 => apply_world_displacement_15920(
            &mut current,
            &mut velocity,
            vector,
            word(request, 4),
            &mut stack,
        ),
        1 => apply_local_displacement_15990(
            &mut current,
            &mut velocity,
            vector,
            word(request, 4),
            &mut stack,
        ),
        mode => panic!("unknown displacement mode {mode}"),
    }
    let mut result = Vec::with_capacity(RESPONSE);
    put_words(&mut result, &current);
    put_words(&mut result, &velocity);
    put_words(&mut result, &[word(request, 8)]);
    for value in [0x007f, stack.status, stack.tags, 0] {
        result.extend_from_slice(&value.to_le_bytes());
    }
    result.extend_from_slice(stack.st.as_flattened());
    result.try_into().unwrap()
}

fn run(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let response = evaluate(&packet[..REQUEST]);
    packet[REQUEST..].copy_from_slice(&response);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_POSE_DISPLACEMENT_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-pose-displacement.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn fixed(case: usize) -> Vec<u8> {
    let identity = [
        ONE,
        0,
        0,
        0x4000_0000,
        0,
        ONE,
        0,
        0xc000_0000,
        0,
        0,
        ONE,
        0x4040_0000,
        0,
        0,
        0,
        ONE,
    ];
    let turn = [
        0,
        0xbf80_0000,
        0,
        0x42c8_0000,
        ONE,
        0,
        0,
        0xc2c8_0000,
        0,
        0,
        ONE,
        0x4120_0000,
        0,
        0,
        0,
        ONE,
    ];
    let ordinary = [ONE, 0x4000_0000, 0xbf80_0000];
    let (mode, dt, vector, current, csr, occupied) = match case {
        0 => (0, 0x3f00_0000, ordinary, identity, 0x1f80, false),
        1 => (
            0,
            0x8000_0000,
            [0x8000_0000, ONE, 0xbf80_0000],
            identity,
            0x1f80,
            false,
        ),
        2 => (
            0,
            ONE,
            [0x7f81_2345, ONE, 0xff80_0000],
            identity,
            0x9f80,
            true,
        ),
        3 => (1, 0x3f00_0000, ordinary, turn, 0x1f80, false),
        4 => (1, 0, ordinary, turn, 0x1f80, true),
        5 => (1, 0xbf00_0000, ordinary, turn, 0x1f80, false),
        6 => (
            1,
            1,
            [0x7fc4_3210, 0x8000_0001, 0x7f80_0000],
            turn,
            0x9f80,
            false,
        ),
        7 => (
            1,
            ONE,
            [0x3380_0001, 0x3400_0001, 0x3440_0001],
            identity,
            0x1f80,
            false,
        ),
        _ => panic!("unknown displacement case"),
    };
    let mut packet = Vec::with_capacity(REQUEST + RESPONSE);
    put_words(&mut packet, &[mode, dt, csr]);
    put_words(&mut packet, &vector);
    put_words(&mut packet, &current);
    put_words(&mut packet, &[0x7fc1_2345; 3]);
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
fn displacement_matches_native_vectors() {
    for (case, expected) in FIXED_RESPONSES.iter().enumerate() {
        let packet = fixed(case);
        assert_eq!(
            evaluate(&packet[..REQUEST]).as_slice(),
            unhex(expected),
            "case {case}"
        );
    }
}

fn word_strategy() -> BoxedStrategy<u32> {
    prop_oneof![
        3 => any::<u32>(),
        3 => any::<u32>().prop_map(|bits| (bits & 0x807f_ffff) | 0x3f00_0000),
        4 => proptest::sample::select(vec![
            0, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff, 0x0080_0000,
            0x3f00_0000, ONE, 0xbf80_0000, 0x4000_0000, 0x7f7f_ffff,
            0xff7f_ffff, 0x7f80_0000, 0xff80_0000, 0x7fc1_2345,
            0xffc5_4321, 0x7f81_2345, 0xff81_2345,
        ]),
    ]
    .boxed()
}

#[test]
#[ignore = "requires the 32-bit control-pose-displacement.exe and GOG DLLs"]
fn displacement_generated_matches_original() {
    let strategy = (
        word_strategy(),
        uniform3(word_strategy()),
        uniform16(word_strategy()),
        uniform3(word_strategy()),
        (any::<u16>(), any::<bool>(), any::<u16>(), any::<bool>()),
    );
    for (mode, seed) in [(0, property::seed(0x15920)), (1, property::seed(0x15990))] {
        property::compare(
            if mode == 0 {
                "Control.dll RVA 0x15920"
            } else {
                "Control.dll RVA 0x15990"
            },
            seed,
            1024,
            strategy.clone(),
            |(dt, vector, current, velocity, (status, occupied, csr, flush))| {
                let mut packet = Vec::with_capacity(REQUEST + RESPONSE);
                let mxcsr = 0x1f80 | u32::from(csr & 0x3f) | if flush { 0x8000 } else { 0 };
                put_words(&mut packet, &[mode, dt, mxcsr]);
                put_words(&mut packet, &vector);
                put_words(&mut packet, &current);
                put_words(&mut packet, &velocity);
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

// Full native responses for the fixed vectors above.
const FIXED_RESPONSES: [&str; 8] = [
    // direct
    concat!(
        "0000803f000000000000000000002040000000000000803f00000000000080bf",
        "00000000000000000000803f000020400000000000000000000000000000803f",
        "0000803f00000040000080bf801f00007f000000ffff00000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "00000000000000000000000000000000000000000000000000000080febf0000",
        "0000000000a00040",
    ),
    // direct-signed-zero
    concat!(
        "0000803f000000000000000000000040000000000000803f00000000000000c0",
        "00000000000000000000803f000040400000000000000000000000000000803f",
        "000000800000803f000080bf801f00007f000000ffff00000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "0000000000c00040",
    ),
    // direct-nan-cache
    concat!(
        "0000803f00000000000000004523c17f000000000000803f00000000000080bf",
        "00000000000000000000803f000080ff0000000000000000000000000000803f",
        "4523817f0000803f000080ff809f00007f002138ff3f00000000000000000080",
        "ff3f000000000000000000000000000000000000000000000000000000000000",
        "00000000000000000000000000000000000000000000000000000080ffff0000",
        "000000000080ffff",
    ),
    // local-turn
    concat!(
        "00000000000080bf000000000000c4420000803f00000000000000000000c6c2",
        "00000000000000000000803f000010410000000000000000000000000000803f",
        "000080c000000040000000c0801f00007f000000ffff00000000000000000000",
        "0000000000000000008000c0000000000000000000000000000000000080ff3f",
        "0000000000000080ffbf0000000000000080ff3f000000000000000000000000",
        "0000000000900240",
    ),
    // local-zero-dt
    concat!(
        "00000000000080bf000000000000c4420000803f00000000000000000000c6c2",
        "00000000000000000000803f000010410000000000000000000000000000803f",
        "000080ff0000807f000080ff801f00007f002438ff3f00000000000000000080",
        "ff3f000000000000008000c0000000000000000000000000000000000080ff3f",
        "0000000000000080ffbf0000000000000080ff3f000000000000000000000000",
        "0000000000900240",
    ),
    // local-negative-dt
    concat!(
        "00000000000080bf000000000000c4420000803f00000000000000000000c6c2",
        "00000000000000000000803f000010410000000000000000000000000000803f",
        "00008040000000c000000040801f00007f000000ffff00000000000000000000",
        "0000000000000000008000c0000000000000000000000000000000000080ff3f",
        "0000000000000080ffbf0000000000000080ff3f000000000000000000000000",
        "0000000000900240",
    ),
    // local-fp-special
    concat!(
        "00000000000080bf000000001032c47f0000803f00000000000000001032c47f",
        "00000000000000000000803f1032c47f0000000000000000000000000000803f",
        "1032c47f1032c47f1032c47f809f00007f000300ffff00000000000000000000",
        "000000000000001032c4ff7f0000000000000000008000000000001032c4ff7f",
        "0000000000000080ff7f00000000001032c4ff7f000000000000000000800000",
        "0000001032c4ff7f",
    ),
    // local-ulp
    concat!(
        "0000803f000000000000000000000040000000000000803f00000000ffffffbf",
        "00000000000000000000803f010040400000000000000000000000000000803f",
        "010080330100003401004034801f00007f002000ffff00000000000000000000",
        "00000000000000010080e73f0000000000010080e83f0000000000010080e83f",
        "00000000000100c0e83f0000000000010080e83f000000000000000000000000",
        "0000000100c00040",
    ),
];
