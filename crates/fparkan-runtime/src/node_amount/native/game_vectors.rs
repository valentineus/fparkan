//! Amounts and deltas from a GOG gameplay recording with synthetic owner state.

use super::{original, put, run, word, REQUEST, RESPONSE};

fn game_packet(ordinal: u32, previous: u32, delta: u32) -> Vec<u8> {
    // The first two cases are consecutive hits on recorded node 9 at 16000 ms.
    // Map that node to fixture row 1. The third is a different owner's root.
    // The second result matches node 9 at 17220 ms. Maximum, accumulator,
    // flags, ratio, and other owner fields are synthetic fixture inputs.
    let mut bytes = vec![0; REQUEST + RESPONSE];
    let header = [
        ordinal,
        delta,
        1,
        previous,
        0,
        0,
        0,
        4,
        20,
        0x3f00_0000,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0xffff,
        0,
    ];
    for (i, value) in header.into_iter().enumerate() {
        put(&mut bytes, 4 * i, value);
    }
    let maximum = 0x4489_8000;
    for i in 0..2 {
        let amount = if i == ordinal as usize { previous } else { 0 };
        let ratio = (f32::from_bits(amount) / f32::from_bits(maximum)).to_bits();
        let flags = if i != ordinal as usize {
            0x12
        } else if ordinal == 0 {
            3
        } else {
            2
        };
        let row = [amount, amount, 0, ratio, 0, 4, flags, maximum, ratio];
        for (j, value) in row.into_iter().enumerate() {
            put(&mut bytes, 164 + 36 * i + 4 * j, value);
        }
    }
    bytes
}

const CASES: [(u32, u32, u32, [u32; 6]); 3] = [
    (
        1,
        0x4416_0000,
        0xc302_3e7a,
        [0x43ea_e0c3, 0x4416_0000, 0xc302_3e7a, 0x3eda_a669, 0, 2],
    ),
    (
        1,
        0x43ea_e0c3,
        0xc227_5894,
        [0x43d5_f5b0, 0x43ea_e0c3, 0xc227_5898, 0x3ec7_2d53, 0, 2],
    ),
    (
        0,
        0x43e1_0000,
        0xc47f_2774,
        [0, 0, 0xc3e1_0000, 0, 4, 0x213],
    ),
];

#[test]
fn recorded_damage_with_synthetic_owner_matches_native_bits() {
    for (ordinal, previous, delta, expected) in CASES {
        let mut bytes = game_packet(ordinal, previous, delta);
        run(&mut bytes);
        let out = &bytes[REQUEST..];
        let row = 548 + 32 * ordinal as usize;
        let actual = std::array::from_fn(|i| word(out, row + 4 * i));
        assert_eq!(actual, expected);
    }
}

#[test]
#[ignore = "requires the SHA-checked x86 Control/AniMesh oracle"]
fn recorded_damage_matches_original() {
    let inputs: Vec<_> = CASES
        .iter()
        .map(|&(ordinal, previous, delta, _)| game_packet(ordinal, previous, delta))
        .collect();
    for (i, (input, (_, expected))) in inputs.iter().zip(original(&inputs)).enumerate() {
        let mut actual = input.clone();
        run(&mut actual);
        if let Some(at) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
            panic!(
                "0x10f30 game vector {i}, byte {at:#x}: Rust {:02x}, DLL {:02x}",
                actual[at], expected[at]
            );
        }
    }
}
