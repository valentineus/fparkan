use super::*;
use crate::property;
use std::{path::PathBuf, process::Command};

fn raw(exponent: u16, significand: u128) -> Ld12 {
    assert!(significand < 1u128 << 80);
    let mut bytes = [0; 12];
    bytes[..10].copy_from_slice(&significand.to_le_bytes()[..10]);
    bytes[10..].copy_from_slice(&exponent.to_le_bytes());
    Ld12::from_le_bytes(bytes)
}

fn results(value: Ld12) -> (u32, u32, u32, u64) {
    let (single, single_status) = value.to_ieee32();
    let (double, double_status) = value.to_ieee64();
    (single_status as u32, single, double_status as u32, double)
}

// Values measured from the two native encoders. Exponents include the sign.
fn fixed() -> Vec<(Ld12, (u32, u32, u32, u64))> {
    let vectors = [
        (0x0000, 0, (0, 0, 0, 0)),
        (0x8000, 0, (0, 0x8000_0000, 0, 0x8000_0000_0000_0000)),
        (
            0x8000,
            0x8000_0000_0000_0000_0000,
            (2, 0x8000_0000, 2, 0x8000_0000_0000_0000),
        ),
        (0x0001, 0x8000_0000_0000_0000_0000, (2, 0, 2, 0)),
        (
            0x3fff,
            0x0000_0000_0000_0000_0001,
            (0, 0x3f80_0000, 0, 0x3ff0_0000_0000_0000),
        ),
        (
            0x3fff,
            0x8000_007f_ffff_ffff_ffff,
            (0, 0x3f80_0000, 0, 0x3ff0_0000_1000_0000),
        ),
        (
            0x3fff,
            0x8000_0080_0000_0000_0000,
            (0, 0x3f80_0000, 0, 0x3ff0_0000_1000_0000),
        ),
        (
            0x3fff,
            0x8000_0080_0000_0000_0001,
            (0, 0x3f80_0001, 0, 0x3ff0_0000_1000_0000),
        ),
        (
            0x3fff,
            0x8000_0180_0000_0000_0000,
            (0, 0x3f80_0001, 0, 0x3ff0_0000_3000_0000),
        ),
        (
            0x3fff,
            0x8000_0180_0000_0000_0001,
            (0, 0x3f80_0002, 0, 0x3ff0_0000_3000_0000),
        ),
        (
            0x3fff,
            0x8000_0000_0000_0c00_0000,
            (0, 0x3f80_0000, 0, 0x3ff0_0000_0000_0001),
        ),
        (
            0x3fff,
            0x8000_0000_0000_0c00_0001,
            (0, 0x3f80_0000, 0, 0x3ff0_0000_0000_0002),
        ),
        (
            0x3fff,
            0xffff_ffff_ffff_ffff_ffff,
            (0, 0x4000_0000, 0, 0x4000_0000_0000_0000),
        ),
        (
            0x3f81,
            0x8000_0000_0000_0000_0000,
            (0, 0x0080_0000, 0, 0x3810_0000_0000_0000),
        ),
        (
            0x3f80,
            0x8000_0000_0000_0000_0000,
            (2, 0x0040_0000, 0, 0x3800_0000_0000_0000),
        ),
        (
            0x3f80,
            0xffff_ffff_ffff_ffff_ffff,
            (0, 0x0080_0000, 0, 0x3810_0000_0000_0000),
        ),
        (
            0x3f7f,
            0xffff_ffff_ffff_ffff_ffff,
            (2, 0, 0, 0x3800_0000_0000_0000),
        ),
        (
            0x3f6a,
            0x8000_0000_0000_0000_0000,
            (2, 1, 0, 0x36a0_0000_0000_0000),
        ),
        (
            0x3f6a,
            0xffff_ffff_ffff_ffff_ffff,
            (2, 4, 0, 0x36b0_0000_0000_0000),
        ),
        (
            0x3f69,
            0x8000_0000_0000_0000_0000,
            (2, 0, 0, 0x3690_0000_0000_0000),
        ),
        (
            0x407e,
            0xffff_ffff_ffff_ffff_ffff,
            (1, 0x7f80_0000, 0, 0x47f0_0000_0000_0000),
        ),
        (0x407f, 0, (1, 0x7f80_0000, 0, 0x47f0_0000_0000_0000)),
        (
            0x3c01,
            0x8000_0000_0000_0000_0000,
            (2, 0, 0, 0x0010_0000_0000_0000),
        ),
        (0x3bff, 0xffff_ffff_ffff_ffff_ffff, (2, 0, 2, 0)),
        (0x3bcd, 0x8000_0000_0000_0000_0000, (2, 0, 2, 1)),
        (0x3bcd, 0xffff_ffff_ffff_ffff_ffff, (2, 0, 2, 4)),
        (0x3bcc, 0x8000_0000_0000_0000_0000, (2, 0, 2, 0)),
        (0x7fff, 0, (1, 0x7f80_0000, 1, 0x7ff0_0000_0000_0000)),
        (
            0x7fff,
            0xffff_ffff_ffff_ffff_ffff,
            (1, 0x7f80_0000, 1, 0x7ff0_0000_0000_0000),
        ),
        (
            0xffff,
            0xffff_ffff_ffff_ffff_ffff,
            (1, 0xff80_0000, 1, 0xfff0_0000_0000_0000),
        ),
    ];
    vectors
        .into_iter()
        .map(|(exponent, significand, result)| (raw(exponent, significand), result))
        .collect()
}

#[test]
fn native_rounding_and_status_vectors() {
    for (input, expected) in fixed() {
        assert_eq!(Ld12::from_le_bytes(input.to_le_bytes()), input);
        assert_eq!(results(input), expected, "{input:02x?}");
    }
}

#[test]
fn captured_decimal_intermediate_words() {
    // 1.000000059604644775390626 and 1.0000000596046448 take
    // different paths through the original decimal parser.
    let cases = [
        (
            [
                0xba, 0xbd, 0xff, 0xff, 0xff, 0xff, 0x7f, 0, 0, 0x80, 0xff, 0x3f,
            ],
            0x3f80_0000,
        ),
        (
            [0x3e, 0xfb, 0xe2, 0, 0, 0, 0x80, 0, 0, 0x80, 0xff, 0x3f],
            0x3f80_0001,
        ),
    ];
    for (bytes, single) in cases {
        let value = Ld12::from_le_bytes(bytes);
        assert_eq!(value.to_le_bytes(), bytes);
        assert_eq!(results(value), (0, single, 0, 0x3ff0_0000_1000_0000));
    }
}

const REQUEST: usize = 12;
const RESPONSE: usize = 20;

fn packet(value: Ld12) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    bytes[..REQUEST].copy_from_slice(&value.to_le_bytes());
    bytes
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    let value = Ld12::from_le_bytes(bytes[..REQUEST].try_into().unwrap());
    let (status32, bits32, status64, bits64) = results(value);
    let words = [
        status32,
        bits32,
        status64,
        bits64 as u32,
        (bits64 >> 32) as u32,
    ];
    for (slot, word) in bytes[REQUEST..].chunks_exact_mut(4).zip(words) {
        slot.copy_from_slice(&word.to_le_bytes());
    }
    0
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CRT_LD12_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/oracle/crt_ld12.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut command = Command::new(exe);
    command.current_dir(&root).arg(root.join("World3D.dll"));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
#[ignore = "requires x86 LD12 oracle and original GOG World3D.dll"]
fn fixed_matches_original() {
    let mut inputs: Vec<_> = fixed()
        .into_iter()
        .map(|(value, _)| packet(value))
        .collect();
    inputs.extend(
        [
            Ld12::from_le_bytes([
                0xba, 0xbd, 0xff, 0xff, 0xff, 0xff, 0x7f, 0, 0, 0x80, 0xff, 0x3f,
            ]),
            Ld12::from_le_bytes([0x3e, 0xfb, 0xe2, 0, 0, 0, 0x80, 0, 0, 0x80, 0xff, 0x3f]),
        ]
        .map(packet),
    );
    for (input, (status, expected)) in inputs.iter().zip(native(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run_packet(&mut actual), status);
        assert_eq!(actual, expected);
    }
}

#[test]
#[ignore = "requires x86 LD12 oracle and original GOG World3D.dll"]
fn generated_matches_original() {
    use proptest::{prelude::*, sample};
    let boundaries: Vec<u16> = [127i32, 1023]
        .into_iter()
        .flat_map(|bias| {
            let precision = if bias == 127 { 24 } else { 53 };
            [-bias - precision, -bias, 0, bias]
                .into_iter()
                .flat_map(|e| (-2..=2).map(move |delta| (0x3fff + e + delta) as u16))
        })
        .chain([0, 1, 0x7ffe, 0x7fff])
        .collect();
    let exponent = prop_oneof![
        4 => sample::select(boundaries).prop_flat_map(|e| (Just(e), any::<bool>()).prop_map(|(e, sign)| e | if sign { 0x8000 } else { 0 })),
        2 => any::<u16>(),
    ];
    let mantissa = prop_oneof![
        4 => (any::<u64>(), any::<u16>()).prop_map(|(lo, hi)| u128::from(lo) | (u128::from(hi) << 64)),
        3 => (0u8..2, 0u8..5, -2i8..=2).prop_map(|(p, base, delta)| {
            let precision = if p == 0 { 24 } else { 53 };
            let half = 1u128 << (79 - precision);
            ((1u128 << 79) + half * (2 * u128::from(base) + 1)).wrapping_add_signed(i128::from(delta))
        }),
        2 => sample::select(vec![0, 1, (1u128 << 79) - 1, 1u128 << 79, (1u128 << 80) - 1]),
    ];
    let strategy = (exponent, mantissa).prop_map(|(e, m)| raw(e, m)).boxed();
    for seed in [property::seed(0x1d330), 0, 4_194_304_001] {
        property::compare(
            "World3D.dll RVA 0x1d330 LD12 to IEEE32/64",
            seed,
            1024,
            strategy.clone(),
            packet,
            native,
            run_packet,
        );
    }
}
