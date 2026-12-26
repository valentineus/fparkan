use super::*;
use crate::{oracle, property};
use std::{path::PathBuf, process::Command};

fn raw(hex: &str) -> Ld12 {
    assert_eq!(hex.len(), 24);
    let mut bytes = [0; 12];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap();
    }
    Ld12::from_le_bytes(bytes)
}

fn options(mode: u32, default: i32, fraction: i32, implicit: u32) -> DecimalOptions {
    DecimalOptions {
        scale_mode: mode,
        default_exponent: default,
        implicit_fraction: fraction,
        implicit_exponent: implicit,
    }
}

#[test]
fn scanner_vectors_from_original() {
    use DecimalStatus::*;
    let default = DecimalOptions::default();
    let cases: &[(&[u8], DecimalOptions, &str, usize, DecimalStatus)] = &[
        (b"", default, "000000000000000000000000", 0, NoConversion),
        (
            b" \t\r\n",
            default,
            "000000000000000000000000",
            4,
            NoConversion,
        ),
        (
            b"  -x",
            default,
            "000000000000000000000080",
            0,
            NoConversion,
        ),
        (b" +.", default, "000000000000000000000000", 0, NoConversion),
        (b"  x", default, "000000000000000000000000", 2, NoConversion),
        (
            b"\x0b12",
            default,
            "000000000000000000000000",
            0,
            NoConversion,
        ),
        (
            b"\x0c12",
            default,
            "000000000000000000000000",
            0,
            NoConversion,
        ),
        (b"-0", default, "000000000000000000000080", 2, Success),
        (
            b"-1e-5201",
            default,
            "000000000000000000000080",
            8,
            Underflow,
        ),
        (b"1e5200", default, "00000000000000000080ff7f", 6, Success),
        (b"1e5201", default, "00000000000000000080ff7f", 6, Overflow),
        (b"1e-5200", default, "000000000000000000000000", 7, Success),
        (
            b"1e-5201",
            default,
            "000000000000000000000000",
            7,
            Underflow,
        ),
        (b"0e5201", default, "000000000000000000000000", 6, Success),
        (b".1\0e100", default, "cdccccccccccccccccccfb3f", 2, Success),
        (
            b"1e+",
            options(0, 3, 2, 0),
            "000000000000000000a00240",
            1,
            Success,
        ),
        (
            b"1+2",
            options(1, 3, 2, 0),
            "000000000000000000a00240",
            1,
            Success,
        ),
        (
            b"1+2",
            options(1, 3, 2, 1),
            "00000000000000000080ff3f",
            3,
            Success,
        ),
        (
            b"123",
            options(1, 3, 2, 0),
            "0000000000000000c0990940",
            3,
            Success,
        ),
        (
            b"123.",
            options(1, 3, 2, 0),
            "00000000000000003cf00f40",
            4,
            Success,
        ),
        (
            b"1e0000000000000000002",
            options(1, 0, 0, 0),
            "000000000000000000c80540",
            21,
            Success,
        ),
        (
            b"1",
            options(1, i32::MAX, -1, 0),
            "000000000000000000000000",
            1,
            Underflow,
        ),
        (
            b"1",
            options(1, i32::MIN, 1, 0),
            "00000000000000000080ff7f",
            1,
            Overflow,
        ),
        (
            b"123456789012345678901234",
            default,
            "907fb5640385f8d824d14b40",
            24,
            Success,
        ),
        (
            b"1234567890123456789012345",
            default,
            "0020f11e22539b07b7824f40",
            25,
            Success,
        ),
        (
            b"1234567890123456789012350",
            default,
            "0020f11e22539b07b7824f40",
            25,
            Success,
        ),
        (
            b"1234567890123456789012359",
            default,
            "0020f11e22539b07b7824f40",
            25,
            Success,
        ),
        (
            b"9999999999999999999999999",
            default,
            "0000a0841440615159845240",
            25,
            Success,
        ),
        (
            b"1000.0000",
            options(1, -3, 2, 0),
            "00000000000000000080ff3f",
            9,
            Success,
        ),
    ];
    for &(input, options, expected, consumed, status) in cases {
        assert_eq!(
            parse_ld12_1ecc9(input, options),
            DecimalParse {
                value: raw(expected),
                consumed,
                status
            },
            "{input:?}, {options:?}"
        );
    }
}

#[test]
fn single_and_double_assignment_thresholds_from_original() {
    let cases: &[(&[u8], &str, u32, u64)] = &[
        (
            b"1.0000000596046448",
            "3efbe200000080000080ff3f",
            0x3f80_0001,
            0x3ff0_0000_1000_0000,
        ),
        (
            b"1.0000000596046447",
            "eba448fdffff7f000080ff3f",
            0x3f80_0000,
            0x3ff0_0000_1000_0000,
        ),
        (
            b"1.000000059604644775390624",
            "babdffffffff7f000080ff3f",
            0x3f80_0000,
            0x3ff0_0000_1000_0000,
        ),
        (
            b"1.000000059604644775390626",
            "babdffffffff7f000080ff3f",
            0x3f80_0000,
            0x3ff0_0000_1000_0000,
        ),
        (
            b"1.0000000000000001",
            "53569a03000000000080ff3f",
            0x3f80_0000,
            0x3ff0_0000_0000_0000,
        ),
        (
            b"1.0000000000000002",
            "a6ac3407000000000080ff3f",
            0x3f80_0000,
            0x3ff0_0000_0000_0001,
        ),
    ];
    for &(input, expected, single, double) in cases {
        let parsed = parse_ld12_1ecc9(input, DecimalOptions::default());
        assert_eq!(parsed.status, DecimalStatus::Success);
        assert_eq!(parsed.consumed, input.len());
        assert_eq!(parsed.value, raw(expected));
        assert_eq!(parsed.value.to_ieee32().0, single, "{input:?}");
        assert_eq!(parsed.value.to_ieee64().0, double, "{input:?}");
    }
}

const REQUEST: usize = 148;
const RESPONSE: usize = 24;

fn packet((input, options): (Vec<u8>, DecimalOptions)) -> Vec<u8> {
    assert!(input.len() <= 128);
    let mut bytes = vec![0xcc; REQUEST + RESPONSE];
    bytes[..4].copy_from_slice(&options.scale_mode.to_le_bytes());
    bytes[4..8].copy_from_slice(&options.default_exponent.to_le_bytes());
    bytes[8..12].copy_from_slice(&options.implicit_fraction.to_le_bytes());
    bytes[12..16].copy_from_slice(&options.implicit_exponent.to_le_bytes());
    bytes[16..20].copy_from_slice(&(input.len() as u32).to_le_bytes());
    bytes[20..REQUEST].fill(0);
    bytes[20..20 + input.len()].copy_from_slice(&input);
    bytes
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    let options = options(
        u32::from_le_bytes(bytes[..4].try_into().unwrap()),
        i32::from_le_bytes(bytes[4..8].try_into().unwrap()),
        i32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        u32::from_le_bytes(bytes[12..16].try_into().unwrap()),
    );
    let length = u32::from_le_bytes(bytes[16..20].try_into().unwrap()) as usize;
    let result = parse_ld12_1ecc9(&bytes[20..20 + length], options);
    bytes[REQUEST + 2..REQUEST + 14].copy_from_slice(&result.value.to_le_bytes());
    bytes[REQUEST + 16..REQUEST + 20].copy_from_slice(&(result.status as u32).to_le_bytes());
    bytes[REQUEST + 20..REQUEST + 24].copy_from_slice(&(result.consumed as u32).to_le_bytes());
    0
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CRT_DECIMAL_PARSE_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/oracle/crt_decimal.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut command = Command::new(exe);
    command
        .current_dir(&root)
        .arg(root.join("World3D.dll"))
        .arg("p");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
#[ignore = "requires x86 decimal parser oracle and original GOG World3D.dll"]
fn all_leading_bytes_match_original() {
    let inputs: Vec<_> = (0..=255)
        .map(|byte| packet((vec![byte, b'1', b'2'], DecimalOptions::default())))
        .collect();
    for (input, (status, expected)) in inputs.iter().zip(native(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run_packet(&mut actual), status, "{input:02x?}");
        assert_eq!(actual, expected, "{input:02x?}");
    }
}

fn generated_input() -> impl proptest::strategy::Strategy<Value = (Vec<u8>, DecimalOptions)> + Clone
{
    use proptest::{prelude::*, sample};
    let digits = || proptest::collection::vec(0u8..=9, 0..=40);
    let grammar = (
        sample::select(vec![
            b"".to_vec(),
            b" ".to_vec(),
            b"\t\r\n".to_vec(),
            b"\x0b".to_vec(),
            b"\x0c".to_vec(),
        ]),
        sample::select(vec![0u8, b'+', b'-']),
        digits(),
        any::<bool>(),
        digits(),
        sample::select(vec![0u8, b'e', b'E', b'd', b'D', b'+', b'-']),
        sample::select(vec![0u8, b'+', b'-']),
        proptest::collection::vec(0u8..=9, 0..=12),
        sample::select(vec![
            b"".to_vec(),
            b"x".to_vec(),
            b".6".to_vec(),
            b"\0e100".to_vec(),
            b"\x80".to_vec(),
        ]),
    )
        .prop_map(
            |(mut bytes, sign, whole, dot, fraction, marker, exp_sign, exp, suffix)| {
                if sign != 0 {
                    bytes.push(sign);
                }
                bytes.extend(whole.into_iter().map(|d| b'0' + d));
                if dot {
                    bytes.push(b'.');
                    bytes.extend(fraction.into_iter().map(|d| b'0' + d));
                }
                if marker != 0 {
                    bytes.push(marker);
                    if exp_sign != 0 {
                        bytes.push(exp_sign);
                    }
                    bytes.extend(exp.into_iter().map(|d| b'0' + d));
                }
                bytes.extend(suffix);
                bytes
            },
        );
    let input = prop_oneof![
        6 => grammar,
        1 => proptest::collection::vec(any::<u8>(), 0..=128),
        2 => sample::select(vec![b"".to_vec(), b"-.".to_vec(), b"1e-".to_vec(),
            b"1234567890123456789012345".to_vec(), b".0000000000000000000000001e5226".to_vec(),
            b"1e5200".to_vec(), b"-1e-5201".to_vec(), b"1+2".to_vec()]),
    ];
    let signed = prop_oneof![
        3 => any::<i32>(),
        4 => -5202i32..=5202,
        3 => sample::select(vec![i32::MIN, -5201, -5200, -1, 0, 1, 5200, 5201, i32::MAX]),
    ];
    let word = prop_oneof![3 => Just(0u32), 2 => Just(1u32), 1 => any::<u32>()];
    (input, word.clone(), signed.clone(), signed, word).prop_map(
        |(input, mode, default, fraction, implicit)| {
            (input, options(mode, default, fraction, implicit))
        },
    )
}

#[test]
#[ignore = "requires x86 decimal parser oracle and original GOG World3D.dll"]
fn generated_matches_original() {
    for seed in [property::seed(0x1ecc9), 26] {
        property::compare(
            "World3D.dll RVA 0x1ecc9 decimal scanner",
            seed,
            1024,
            generated_input(),
            packet,
            native,
            run_packet,
        );
    }
}
