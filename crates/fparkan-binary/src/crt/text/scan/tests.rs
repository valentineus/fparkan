use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const CAPACITY: usize = 416;
const REQUEST: usize = 8 + CAPACITY;
const RESPONSE: usize = 16 + CAPACITY;

#[derive(Clone, Copy, Debug)]
enum Conversion {
    Word = 0,
    Decimal = 1,
    Float = 2,
}

fn packet((conversion, input): (Conversion, Vec<u8>)) -> Vec<u8> {
    assert!(input.len() <= CAPACITY);
    let mut bytes = vec![0; REQUEST + RESPONSE];
    bytes[..4].copy_from_slice(&(conversion as u32).to_le_bytes());
    bytes[4..8].copy_from_slice(&(input.len() as u32).to_le_bytes());
    bytes[8..8 + input.len()].copy_from_slice(&input);
    bytes
}

fn run_packet(packet: &mut [u8]) -> u32 {
    let (request, response) = packet.split_at_mut(REQUEST);
    let size = u32::from_le_bytes(request[4..8].try_into().unwrap()) as usize;
    let mut cursor = CrtScanCursor::new(&request[8..8 + size]);
    response[8..].fill(0xcc);
    let destination = &mut response[12..];
    let assigned = match request[0] {
        0 => cursor.scan_word_1bc61().map(|bytes| {
            destination[..bytes.len()].copy_from_slice(bytes);
            destination[bytes.len()] = 0;
        }),
        1 => cursor.scan_decimal_word_1bc61().map(|word| {
            destination[..4].copy_from_slice(&word.to_le_bytes());
        }),
        2 => cursor.scan_float_word_1bc61().map(|word| {
            destination[..4].copy_from_slice(&word.to_le_bytes());
        }),
        _ => unreachable!(),
    };
    let count = match assigned {
        Ok(()) => 1i32,
        Err(CrtScanError::EndOfInput) => -1,
        Err(CrtScanError::NoMatch) => 0,
    };
    response[..4].copy_from_slice(&count.to_le_bytes());
    response[4..8].copy_from_slice(&((size - cursor.remaining().len()) as u32).to_le_bytes());
    0
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CRT_PROFILE_SCAN_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/crt_profile_scan.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut command = Command::new(exe);
    command.current_dir(&root).arg(root.join("World3D.dll"));
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn profile_scanner_preserves_the_native_cursor_and_words() {
    let mut cursor = CrtScanCursor::new(b" \x0bKey\x00suffix \x0c-4294967297 1e-x");
    assert_eq!(cursor.scan_word_1bc61(), Ok(b"Key\x00suffix".as_slice()));
    assert_eq!(cursor.scan_decimal_word_1bc61(), Ok(0xffff_ffff));
    assert_eq!(cursor.scan_float_word_1bc61(), Ok(0x3f80_0000));
    assert_eq!(cursor.remaining(), b"x");

    let mut cursor = CrtScanCursor::new(b"1d2");
    assert_eq!(cursor.scan_float_word_1bc61(), Ok(0x3f80_0000));
    assert_eq!(cursor.remaining(), b"d2");
    assert_eq!(cursor.scan_decimal_word_1bc61(), Err(CrtScanError::NoMatch));
    assert_eq!(cursor.remaining(), b"d2");

    let mut cursor = CrtScanCursor::new(b" \t.\r\n");
    assert_eq!(cursor.scan_float_word_1bc61(), Err(CrtScanError::NoMatch));
    assert_eq!(cursor.remaining(), b"\r\n");
    cursor.skip_through_line_end();
    assert_eq!(
        cursor.scan_float_word_1bc61(),
        Err(CrtScanError::EndOfInput)
    );

    let mut cursor = CrtScanCursor::new(b"1.000000059604644775390626 1.0000000596046448");
    assert_eq!(cursor.scan_float_word_1bc61(), Ok(0x3f80_0000));
    assert_eq!(cursor.scan_float_word_1bc61(), Ok(0x3f80_0001));
}

fn fixed() -> Vec<Vec<u8>> {
    let mut inputs = Vec::new();
    for kind in [Conversion::Word, Conversion::Decimal, Conversion::Float] {
        for input in [
            b"".as_slice(),
            b"  ",
            b"-",
            b"+x",
            b".",
            b".x",
            b"1e-",
            b"1d2",
            b"  A\0B C",
            b"\0",
            b"1\0n",
            b"\x0b\x0c 12",
            b"\xff12",
            b"-4294967297",
            b"1.000000059604644775390626",
            b"1.0000000596046448",
        ] {
            inputs.push(packet((kind, input.to_vec())));
        }
    }
    for sign in [b"".as_slice(), b"+", b"-", b" \t-"] {
        for count in 344..=352 {
            for suffix in [b"".as_slice(), b"1e+", b"1e-2", b".25", b"1e+2"] {
                let mut input = sign.to_vec();
                input.resize(input.len() + count, b'0');
                input.extend_from_slice(suffix);
                inputs.push(packet((Conversion::Float, input)));
            }
        }
    }
    inputs
}

#[test]
#[ignore = "requires the original GOG World3D DLL and x86 profile scanner oracle"]
fn anchored_native_records_match() {
    let inputs = fixed();
    for ((status, expected), input) in native(&inputs).into_iter().zip(inputs) {
        let mut actual = input;
        assert_eq!(run_packet(&mut actual), status);
        assert_eq!(actual, expected);
    }
}

#[test]
#[ignore = "requires the original GOG World3D DLL and x86 profile scanner oracle"]
fn generated_native_records_match() {
    let kind = prop_oneof![
        1 => Just(Conversion::Word),
        1 => Just(Conversion::Decimal),
        2 => Just(Conversion::Float),
    ];
    let input = prop_oneof![
        1 => proptest::collection::vec(any::<u8>(), 0..=CAPACITY),
        2 => proptest::collection::vec(
            proptest::sample::select(b"000123456789-+.dDeE \t\r\n\x0b\x0c\0q".to_vec()),
            0..=CAPACITY,
        ),
        1 => (
            proptest::sample::select(vec![b"", b"+".as_slice(), b"-", b"\t-"]),
            0..=CAPACITY - 16,
            proptest::sample::select(vec![b"e+".as_slice(), b".2D3", b"e-5201x", b".2\0"]),
        ).prop_map(|(sign, digits, suffix)| {
            let mut input = sign.to_vec();
            input.resize(input.len() + digits, b'9');
            input.extend_from_slice(suffix);
            input
        }),
    ];
    let strategy = (kind, input);
    for seed in [property::seed(0x1bc61), 26] {
        property::compare(
            "World3D.dll RVA 0x1bc61, profile %s %d %f",
            seed,
            1024,
            strategy.clone(),
            packet,
            native,
            run_packet,
        );
    }
}
