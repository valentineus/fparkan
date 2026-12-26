use std::path::PathBuf;
use std::process::Command;

use proptest::prelude::*;

use crate::{oracle, property};

use super::*;

const REQUEST: usize = 104;
const RESPONSE: usize = 92;
const STOCK: [[u32; 3]; 7] = [
    [0x4246_7320, 0x4246_731c, 0x0000_0000],
    [0xc32a_a434, 0x4294_ba34, 0x4080_7698],
    [0xc2d0_c59c, 0x0000_0000, 0xbfd5_5580],
    [0xc1b2_09c0, 0x41b8_88f0, 0xbfe1_e1c0],
    [0xc226_5780, 0xc226_5780, 0xbf27_5200],
    [0x42d0_c5a0, 0x3fd4_1700, 0xc07e_bec0],
    [0xc18b_ba30, 0x420e_38e8, 0x3dc0_c100],
];

fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn initial_stack(top: u16, depth: u16, flags: u16, seed: u32) -> X87Stack {
    let mut stack = X87Stack::EMPTY;
    stack.status = (top << 11) | flags;
    for i in 0..depth {
        stack.tags &= !(3 << (2 * ((top + i) & 7)));
    }
    for (i, register) in stack.st.iter_mut().enumerate() {
        let bits = 0x8000_0000_0000_0000 | u64::from(seed.rotate_left(i as u32));
        register[..8].copy_from_slice(&bits.to_le_bytes());
        register[8..].copy_from_slice(&(0x3fff_u16 + i as u16).to_le_bytes());
    }
    stack
}

fn packet(vector: [u32; 3], stack: X87Stack) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, value) in vector.into_iter().enumerate() {
        put(&mut bytes, 4 * i, value);
    }
    put(&mut bytes, 12, 0x007f);
    put(&mut bytes, 16, u32::from(stack.status));
    put(&mut bytes, 20, u32::from(stack.tags));
    for (i, register) in stack.st.iter().enumerate() {
        bytes[24 + i * 10..34 + i * 10].copy_from_slice(register);
    }
    bytes
}

fn evaluate(bytes: &mut [u8]) -> u32 {
    let mut stack = X87Stack {
        status: word(bytes, 16) as u16,
        tags: word(bytes, 20) as u16,
        st: std::array::from_fn(|i| bytes[24 + i * 10..34 + i * 10].try_into().unwrap()),
    };
    let vector = std::array::from_fn(|i| word(bytes, i * 4));
    horizontal_length_17660(&mut stack, &vector);
    put(bytes, REQUEST, 0x007f);
    put(bytes, REQUEST + 4, u32::from(stack.status));
    put(bytes, REQUEST + 8, u32::from(stack.tags));
    for (i, register) in stack.st.iter().enumerate() {
        bytes[REQUEST + 12 + i * 10..REQUEST + 22 + i * 10].copy_from_slice(register);
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let exe = std::env::var_os("FPARKAN_AREALMAP_LENGTH_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-length-xy.exe")
        });
    let mut command = Command::new(exe);
    command
        .arg(root.join("ArealMap.dll"))
        .arg(root.join("Behavior.dll"));
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn automap_first_neighbor_keeps_the_xy_length_on_the_x87_stack() {
    let mut stack = X87Stack {
        status: 0x0120,
        ..X87Stack::EMPTY
    };
    horizontal_length_17660(&mut stack, &STOCK[0]);
    assert_eq!(stack.status, 0x3920);
    assert_eq!(stack.tags, 0x3fff);
    assert_eq!(stack.st[0], [0, 0, 0, 0, 0, 0x3a, 0x53, 0x8c, 5, 0x40]);
    stack.fadd_m32(0x3f80_0000);
    assert_eq!(stack.fstp_m32(), 0x428e_533a);
}

#[test]
#[ignore = "requires the licensed GOG DLLs and the x86 fixture"]
fn live_xy_length_matches_both_originals() {
    let fixed: Vec<_> = STOCK
        .into_iter()
        .map(|v| {
            packet(
                v,
                X87Stack {
                    status: 0x0120,
                    ..X87Stack::EMPTY
                },
            )
        })
        .collect();
    for (mut input, (eax, expected)) in fixed.clone().into_iter().zip(original(&fixed)) {
        assert_eq!(evaluate(&mut input), eax);
        assert_eq!(input, expected);
    }
    let coord = prop_oneof![
        2 => prop::sample::select(vec![0, 0x8000_0000, 1, 0x8000_0001,
            0x3f80_0000, 0xbf80_0000, 0x7f80_0000, 0xff80_0000, 0x7fc0_1337]),
        8 => any::<u32>(),
    ];
    property::compare(
        "ArealMap.dll RVA 0x17660 / Behavior.dll RVA 0x20f70",
        property::seed(0x17660),
        1024,
        (
            prop::array::uniform3(coord),
            0u16..8,
            0u16..=4,
            0u16..64,
            any::<u32>(),
        ),
        |(vector, top, depth, flags, seed)| packet(vector, initial_stack(top, depth, flags, seed)),
        original,
        evaluate,
    );
}
