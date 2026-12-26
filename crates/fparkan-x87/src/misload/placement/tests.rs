use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 112;
const REPLY: usize = 152;
const AUTODEMO_POSITION: [u32; 3] = [0x43d1_0d35, 0x4433_5bb6, 0x4042_9ebe];
const AUTODEMO_ORIENTATION: [u32; 3] = [0, 0, 0xc015_cf8c];

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn packet(position: [u32; 3], orientation: [u32; 3], stack: X87Stack) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + REPLY];
    for (i, value) in position.into_iter().chain(orientation).enumerate() {
        put(&mut bytes, i * 4, value);
    }
    put(&mut bytes, 24, u32::from(stack.status));
    put(&mut bytes, 28, u32::from(stack.tags));
    bytes[32..112].copy_from_slice(stack.st.as_flattened());
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + REPLY);
    let position = std::array::from_fn(|i| word(bytes, i * 4));
    let orientation = std::array::from_fn(|i| word(bytes, 12 + i * 4));
    let mut stack = X87Stack {
        status: word(bytes, 24) as u16,
        tags: word(bytes, 28) as u16,
        st: std::array::from_fn(|i| bytes[32 + i * 10..42 + i * 10].try_into().unwrap()),
    };
    let matrix = placement_matrix_01d80(&mut stack, position, orientation);
    for (i, value) in matrix.into_iter().enumerate() {
        put(bytes, REQUEST + i * 4, value);
    }
    put(bytes, REQUEST + 64, u32::from(stack.status));
    put(bytes, REQUEST + 68, u32::from(stack.tags));
    bytes[REQUEST + 72..].copy_from_slice(stack.st.as_flattened());
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_MISLOAD_PLACEMENT_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/misload_placement.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("MisLoad.dll")).arg("--stdio");
    oracle::standalone_results(command, REQUEST, REPLY, inputs)
}

// GOG MisLoad.dll C607762BB67DB14CA530927C8E1347339B62B0A163AC90C708EE83142292E2BF.
#[test]
fn placement_captured_matrix_and_stack() {
    let position = [0x3f80_0000, 0x8000_0000, 0x4040_0000];
    let mut stack = X87Stack::EMPTY;
    let matrix = placement_matrix_01d80(&mut stack, position, [0; 3]);
    assert_eq!(
        matrix,
        [
            0x3f80_0000,
            0,
            0,
            0x3f80_0000,
            0,
            0x3f80_0000,
            0,
            0x8000_0000,
            0x8000_0000,
            0,
            0x3f80_0000,
            0x4040_0000,
            0,
            0,
            0,
            0x3f80_0000,
        ]
    );
    let one = [0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f];
    let mut registers = [[0; 10]; 8];
    registers[6] = one;
    registers[7] = one;
    assert_eq!(
        stack,
        X87Stack {
            status: 0,
            tags: 0xffff,
            st: registers
        }
    );

    let mut stack = X87Stack::EMPTY;
    let matrix = placement_matrix_01d80(
        &mut stack,
        position,
        [0x3f00_0000, 0xbf40_0000, 0x3fa0_0000],
    );
    assert_eq!(
        matrix,
        [
            0x3e6c_414e,
            0xbf6f_9466,
            0x3e88_5e2a,
            0x3f80_0000,
            0x3f31_c1ac,
            0xbd08_d098,
            0xbf38_069b,
            0x8000_0000,
            0x3f2e_7fe1,
            0x3eb3_9aca,
            0x3f24_61ce,
            0x4040_0000,
            0,
            0,
            0,
            0x3f80_0000,
        ]
    );
    let registers = [
        [0; 10],
        [0; 10],
        [0; 10],
        [0, 0, 0, 0, 0, 0x7f, 0xf1, 0xe8, 0xfd, 0x3f],
        [0, 0, 0, 0, 0, 0x40, 0xcd, 0x9a, 0xfc, 0x3f],
        [0, 0, 0, 0, 0, 0x9b, 0x06, 0xb8, 0xfe, 0xbf],
        [0, 0, 0, 0, 0, 0xce, 0x61, 0xa4, 0xfe, 0x3f],
        [0xee, 0x7c, 0xea, 0xdb, 0x32, 0x40, 0xa9, 0xe0, 0xfe, 0x3f],
    ];
    assert_eq!(
        stack,
        X87Stack {
            status: 0x20,
            tags: 0xffff,
            st: registers
        }
    );
}

#[test]
#[ignore = "requires GOG MisLoad.dll and the standalone x86 fixture"]
fn fixed_vectors_match_original() {
    let values = [
        0,
        0x8000_0000,
        0x3f80_0000,
        0xbf80_0000,
        0x3fc9_0fdb,
        1,
        0x7f80_0000,
        0xff80_0000,
        0x7fc1_2345,
        0x7f81_2345,
    ];
    let mut inputs: Vec<_> = values
        .into_iter()
        .flat_map(|v| {
            [[v, 0, 0], [0, v, 0], [0, 0, v], [v; 3]].map(|angles| {
                packet(
                    [0x3f80_0000, 0x8000_0000, 0x7fc1_2345],
                    angles,
                    X87Stack::EMPTY,
                )
            })
        })
        .collect();
    inputs.push(packet(
        AUTODEMO_POSITION,
        AUTODEMO_ORIENTATION,
        X87Stack::EMPTY,
    ));
    let expected = original(&inputs);
    assert_eq!(inputs.len(), expected.len());
    for (input, (eax, expected)) in inputs.iter().zip(expected) {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), eax);
        assert_eq!(actual, expected, "input {:08x?}", &input[..24]);
    }
}

#[test]
fn autodemo_keeps_tma_height_until_later_ground_placement() {
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        placement_matrix_01d80(&mut stack, AUTODEMO_POSITION, AUTODEMO_ORIENTATION),
        [
            0xbf32_35bf,
            0x3f37_c929,
            0x8000_0000,
            0x43d1_0d35,
            0xbf37_c929,
            0xbf32_35bf,
            0,
            0x4433_5bb6,
            0x8000_0000,
            0,
            0x3f80_0000,
            0x4042_9ebe,
            0,
            0,
            0,
            0x3f80_0000,
        ]
    );
    let mut registers = [[0; 10]; 8];
    registers[3][9] = 0x80;
    registers[4][9] = 0x80;
    registers[6] = [0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f];
    registers[7] = registers[6];
    assert_eq!(
        stack,
        X87Stack {
            status: 0x20,
            tags: 0xffff,
            st: registers
        }
    );
}

fn float_word() -> impl Strategy<Value = u32> + Clone {
    prop_oneof![
        5 => any::<u32>().prop_map(|v| (v & 0x807f_ffff) | 0x3f00_0000),
        3 => proptest::sample::select(vec![0, 0x8000_0000, 0x3f80_0000, 1,
            0x7f80_0000, 0xff80_0000, 0x7fc1_2345, 0x7f81_2345]),
        2 => any::<u32>(),
    ]
}

#[test]
#[ignore = "requires GOG MisLoad.dll and the standalone x86 fixture"]
fn generated_vectors_match_original() {
    let strategy = (
        proptest::array::uniform3(float_word()),
        proptest::array::uniform3(float_word()),
        0_u16..8,
        0_u16..=2,
        any::<u8>(),
        any::<u64>(),
    );
    for seed in [property::seed(0x1d80), property::seed(0x1d81)] {
        property::compare(
            "MisLoad.dll RVA 0x1d80",
            seed,
            1024,
            strategy.clone(),
            |(position, orientation, top, occupied, flags, payload)| {
                let mut stack = X87Stack::EMPTY;
                stack.status =
                    (top << 11) | (u16::from(flags & 0x0f) << 8) | u16::from(flags & 0x3f);
                for i in 0..occupied {
                    let physical = (top + i) & 7;
                    stack.tags &= !(3 << (physical * 2));
                    stack.st[i as usize] = [0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f];
                }
                // Empty registers still retain their previous 80-bit payloads.
                for i in 2..8 {
                    stack.st[i][..8]
                        .copy_from_slice(&payload.rotate_left(i as u32 * 9).to_le_bytes());
                    stack.st[i][8..].copy_from_slice(&(0x5a00 | i as u16).to_le_bytes());
                }
                packet(position, orientation, stack)
            },
            original,
            run,
        );
    }
}
