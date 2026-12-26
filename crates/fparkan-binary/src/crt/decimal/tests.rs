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

fn one() -> Ld12 {
    from_parts(1 << 79, 0x3fff)
}

#[test]
fn coefficients_from_original() {
    let cases = [
        (vec![1], "00000000000000000080ff3f"),
        (vec![2], "000000000000000000800040"),
        (vec![9], "000000000000000000900240"),
        (vec![1, 0], "000000000000000000a00240"),
        (vec![1, 10], "000000000000000000a00340"),
        (vec![1, 2, 5], "000000000000000000fa0540"),
        (vec![5; 24], "c6711c41961c3b7449eb4d40"),
        (
            vec![9; 23].into_iter().chain([10]).collect(),
            "000000a1edccce1bc2d34e40",
        ),
        ([vec![1], vec![0; 23]].concat(), "000000b4570a3f1668a94b40"),
    ];
    for (digits, expected) in cases {
        assert_eq!(
            coefficient_1ec02(&digits),
            Some(raw(expected)),
            "{digits:?}"
        );
    }
}

#[test]
fn products_from_original() {
    let cases = [
        (
            "14992ed662a7bbbadabaff3f",
            "1c58a47342313bfca29fff3f",
            "d23d43e0c877fea009e9ff3f",
        ),
        (
            "00000000000000000080ff3f",
            "000000000000000000800040",
            "000000000000000000800040",
        ),
        (
            "fffffffffffffffffffffe7f",
            "fffffffffffffffffffffe7f",
            "00000000000000000080ff7f",
        ),
        (
            "000000000000000000000000",
            "00000000000000000080ffff",
            "00000000000000000080ffff",
        ),
        (
            "010000000000000000000000",
            "010000000000000000000040",
            "000000000000000000000000",
        ),
    ];
    for (left, right, expected) in cases {
        assert_eq!(multiply_1f7ee(raw(left), raw(right)), raw(expected));
    }
}

#[test]
fn scales_from_original() {
    let cases = [
        (0, 0, "00000000000000000080ff3f"),
        (1, 0, "000000000000000000a00240"),
        (-1, 0, "cdccccccccccccccccccfb3f"),
        (7, 1, "000000000000008096981640"),
        (8, 1, "0000000000000020bcbe1940"),
        (4096, 0, "4cc99a97208a025260c42575"),
        (-5200, 1, "000000000000000000000000"),
        (5200, 1, "00000000000000000080ff7f"),
        (0, 123, "00000000000000000080ff3f"),
    ];
    for (exponent, mode, expected) in cases {
        assert_eq!(
            scale_1fa0e(one(), exponent, mode),
            Some(raw(expected)),
            "{exponent}, {mode}"
        );
    }
    let value = raw("14992ed662a7bbbadabaff3f");
    assert_eq!(scale_1fa0e(value, 0, 0), Some(value));
    assert_ne!(scale_1fa0e(value, 1, 0), scale_1fa0e(value, 1, 1));
}

#[test]
fn rejects_inputs_outside_supported_domains() {
    for digits in [
        vec![],
        vec![0],
        vec![0; 24],
        vec![0, 1],
        vec![1; 25],
        vec![1, 10, 2],
        vec![10, 0],
        vec![1, 11],
    ] {
        assert_eq!(coefficient_1ec02(&digits), None, "{digits:?}");
    }
    assert!(coefficient_1ec02(&[10]).is_some());
    assert!(coefficient_1ec02(&[1, 10]).is_some());
    for exponent in [i32::MIN, -5201, 5201, i32::MAX] {
        assert_eq!(scale_1fa0e(one(), exponent, 0), None, "{exponent}");
    }
    for exponent in [-5200, 5200] {
        assert!(scale_1fa0e(one(), exponent, 0).is_some());
    }
}

fn packet(request: &[u8]) -> Vec<u8> {
    let mut out = vec![0xcc; request.len() + 16];
    out[..request.len()].copy_from_slice(request);
    out
}

fn coefficient_packet(digits: Vec<u8>) -> Vec<u8> {
    let mut request = [0; 25];
    request[0] = digits.len() as u8;
    request[1..1 + digits.len()].copy_from_slice(&digits);
    packet(&request)
}

fn multiply_packet((left, right): (Ld12, Ld12)) -> Vec<u8> {
    let mut request = [0; 24];
    request[..12].copy_from_slice(&left.to_le_bytes());
    request[12..].copy_from_slice(&right.to_le_bytes());
    packet(&request)
}

fn scale_packet((value, exponent, mode): (Ld12, i32, u32)) -> Vec<u8> {
    let mut request = [0; 20];
    request[..12].copy_from_slice(&value.to_le_bytes());
    request[12..16].copy_from_slice(&exponent.to_le_bytes());
    request[16..].copy_from_slice(&mode.to_le_bytes());
    packet(&request)
}

fn output(bytes: &mut [u8], value: Ld12) {
    let start = bytes.len() - 16;
    bytes[start + 2..start + 14].copy_from_slice(&value.to_le_bytes());
}

fn run_coefficient(bytes: &mut [u8]) -> u32 {
    let count = usize::from(bytes[0]);
    let value = coefficient_1ec02(&bytes[1..1 + count]).unwrap();
    output(bytes, value);
    0
}

fn run_multiply(bytes: &mut [u8]) -> u32 {
    let left = Ld12::from_le_bytes(bytes[..12].try_into().unwrap());
    let right = Ld12::from_le_bytes(bytes[12..24].try_into().unwrap());
    output(bytes, multiply_1f7ee(left, right));
    0
}

fn run_scale(bytes: &mut [u8]) -> u32 {
    let value = Ld12::from_le_bytes(bytes[..12].try_into().unwrap());
    let exponent = i32::from_le_bytes(bytes[12..16].try_into().unwrap());
    let mode = u32::from_le_bytes(bytes[16..20].try_into().unwrap());
    output(bytes, scale_1fa0e(value, exponent, mode).unwrap());
    0
}

fn native(mode: char, request: usize, inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CRT_DECIMAL_ORACLE")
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
        .arg(mode.to_string());
    oracle::standalone_results(command, request, 16, inputs)
}

fn compare_fixed(inputs: &[Vec<u8>], mode: char, request: usize, run: fn(&mut [u8]) -> u32) {
    for (input, (status, expected)) in inputs.iter().zip(native(mode, request, inputs)) {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), status, "{input:02x?}");
        assert_eq!(actual, expected, "{input:02x?}");
    }
}

#[test]
#[ignore = "requires x86 decimal oracle and original GOG World3D.dll"]
fn fixed_and_scale_factors_match_original() {
    let digits = [
        vec![1],
        vec![10],
        vec![1, 0],
        vec![1, 10],
        vec![5; 24],
        [vec![9; 23], vec![10]].concat(),
    ];
    let inputs: Vec<_> = digits.into_iter().map(coefficient_packet).collect();
    compare_fixed(&inputs, 'c', 25, run_coefficient);

    let inputs = [
        (
            raw("14992ed662a7bbbadabaff3f"),
            raw("1c58a47342313bfca29fff3f"),
        ),
        (one(), one()),
        (from_parts(0, 0), from_parts(1 << 79, 0xffff)),
        (from_parts(MASK80, 0x7ffe), from_parts(MASK80, 0x7ffe)),
    ]
    .map(multiply_packet);
    compare_fixed(&inputs, 'm', 24, run_multiply);

    let mut inputs: Vec<_> = (-5200..=5200)
        .map(|e| scale_packet((one(), e, 0)))
        .collect();
    for group in 0..5 {
        for digit in 1..=7 {
            let power = digit << (3 * group);
            if power <= 4096 {
                for sign in [-1, 1] {
                    let index = usize::from(sign < 0) * 29 + group * 7 + digit as usize - 1;
                    let factor = powers::POWERS[index];
                    assert_eq!(scale_1fa0e(one(), sign * power, 1), Some(factor));
                    inputs.push(scale_packet((one(), sign * power, 1)));
                }
            }
        }
    }
    compare_fixed(&inputs, 's', 20, run_scale);
}

fn raw_strategy() -> impl proptest::strategy::Strategy<Value = Ld12> + Clone {
    use proptest::{prelude::*, sample};
    let exponent = prop_oneof![
        4 => sample::select(vec![0, 1, 0x3fbf, 0x3fc0, 0x3ffe, 0x3fff, 0x4000, 0x7ffe, 0x7fff])
            .prop_flat_map(|e| (Just(e), any::<bool>()).prop_map(|(e, sign)| e | (u16::from(sign) << 15))),
        2 => any::<u16>(),
    ];
    let mantissa = prop_oneof![
        4 => (any::<u64>(), any::<u16>()).prop_map(|(lo, hi)| u128::from(lo) | (u128::from(hi) << 64)),
        2 => sample::select(vec![0, 1, 0xffff, 1 << 79, (1 << 79) + 1, MASK80]),
    ];
    (mantissa, exponent).prop_map(|(m, e)| from_parts(m, e))
}

#[test]
#[ignore = "requires x86 decimal oracle and original GOG World3D.dll"]
fn generated_matches_original() {
    use proptest::{prelude::*, sample};
    let digits = (proptest::collection::vec(0u8..=9, 1..=24), any::<bool>()).prop_map(
        |(mut digits, carry)| {
            digits[0] = digits[0] % 9 + 1;
            if carry {
                let last = digits.len() - 1;
                digits[last] = 10;
            }
            digits
        },
    );
    let products = prop_oneof![
        3 => (raw_strategy(), raw_strategy()),
        4 => (raw_strategy(), raw_strategy(), sample::select(vec![0x3fbf, 0x3fc0, 0x3ffe, 0xbffd, 0xbffe]), -4i32..=4)
            .prop_map(|(a, b, pivot, delta)| {
                let (_, ae) = parts(a);
                let (bm, be) = parts(b);
                let eb = (pivot + delta - i32::from(ae & 0x7fff)).clamp(0, 0x7fff) as u16;
                (a, from_parts(bm, (be & 0x8000) | eb))
            }),
    ];
    let scales = (
        raw_strategy(),
        prop_oneof![5 => -5200i32..=5200, 3 => sample::select(vec![-5200, -4096, -8, -7, -1, 0, 1, 7, 8, 4096, 5200])],
        prop_oneof![3 => Just(0u32), 2 => Just(1u32), 1 => any::<u32>()],
    );
    for seed in [property::seed(0x1ec02), 26] {
        property::compare(
            "World3D.dll RVA 0x1ec02 coefficient",
            seed,
            1024,
            digits.clone(),
            coefficient_packet,
            |i| native('c', 25, i),
            run_coefficient,
        );
    }
    for seed in [property::seed(0x1f7ee), 26] {
        property::compare(
            "World3D.dll RVA 0x1f7ee multiply",
            seed,
            1024,
            products.clone(),
            multiply_packet,
            |i| native('m', 24, i),
            run_multiply,
        );
    }
    for seed in [property::seed(0x1fa0e), 26] {
        property::compare(
            "World3D.dll RVA 0x1fa0e scale",
            seed,
            1024,
            scales.clone(),
            scale_packet,
            |i| native('s', 20, i),
            run_scale,
        );
    }
}
