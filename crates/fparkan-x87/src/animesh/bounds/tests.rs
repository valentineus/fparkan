use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::path::{Path, PathBuf};
use std::process::Command;

const REQUEST: usize = 268;
const RESPONSE: usize = 260;
const MEMORY: usize = 160;
const DATA: usize = 108;
const CORNERS: usize = 16;
const ONE: u32 = 0x3f80_0000;
const TWO: u32 = 0x4000_0000;
const THREE: u32 = 0x4040_0000;
const FOUR: u32 = 0x4080_0000;
const FIVE: u32 = 0x40a0_0000;
const SIX: u32 = 0x40c0_0000;
const SEVEN: u32 = 0x40e0_0000;

fn read(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn write(bytes: &mut [u8], at: usize, word: u32) {
    bytes[at..at + 4].copy_from_slice(&word.to_le_bytes());
}

fn words<const N: usize>(bytes: &[u8], at: usize) -> [u32; N] {
    std::array::from_fn(|i| read(bytes, at + 4 * i))
}

fn put(bytes: &mut [u8], at: usize, words: impl IntoIterator<Item = u32>) {
    for (i, word) in words.into_iter().enumerate() {
        write(bytes, at + 4 * i, word);
    }
}

fn next(state: &mut u32) -> u32 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    *state
}

#[allow(clippy::too_many_arguments)]
fn packet(
    operation: u32,
    point: usize,
    vector: [u32; 3],
    corners: [u32; 24],
    seed: u32,
    live: u32,
    flags: u16,
    mxcsr: u32,
) -> Vec<u8> {
    assert!(point <= MEMORY - 12 && live <= if operation == 0 { 3 } else { 7 });
    let mut bytes = vec![0; REQUEST + RESPONSE];
    put(
        &mut bytes,
        0,
        [
            operation,
            0x89ab_cdef,
            point as u32,
            0x007f,
            (((8 - live) & 7) << 11) | u32::from(flags & 0x473f),
            0xffff >> (2 * live),
            mxcsr,
        ],
    );
    let mut state = seed | 1;
    for reg in bytes[28..DATA].chunks_exact_mut(10) {
        let n = next(&mut state);
        let significand = 0x8000_0000_0000_0000 | (u64::from(n) << 31);
        reg[..8].copy_from_slice(&significand.to_le_bytes());
        let exponent = 0x3f00 | ((n >> 16) as u16 & 0x80ff);
        reg[8..].copy_from_slice(&exponent.to_le_bytes());
    }
    let memory = &mut bytes[DATA..REQUEST];
    for byte in memory.iter_mut() {
        *byte = next(&mut state) as u8;
    }
    put(memory, CORNERS, corners);
    put(memory, 128, vector);
    bytes
}

fn fixed(operation: u32, point: usize, vector: [u32; 3]) -> Vec<u8> {
    let mut corners = [0xa5a5_a5a5; 24];
    corners[..3].copy_from_slice(&[ONE, TWO, THREE]);
    corners[21..].copy_from_slice(&[FOUR, FIVE, SIX]);
    let mut bytes = packet(operation, point, vector, corners, 1, 0, 0, 0x1f80);
    bytes[28..DATA].fill(0);
    bytes[DATA..REQUEST].fill(0xa5);
    put(&mut bytes[DATA..REQUEST], CORNERS, corners);
    put(&mut bytes[DATA..REQUEST], 128, vector);
    bytes
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let mut stack = X87Stack {
        status: read(bytes, 16) as u16,
        tags: read(bytes, 20) as u16,
        st: [[0; 10]; 8],
    };
    stack
        .st
        .as_flattened_mut()
        .copy_from_slice(&bytes[28..DATA]);
    let operation = read(bytes, 0);
    let seed = read(bytes, 4);
    let point = read(bytes, 8) as usize;
    let mxcsr = read(bytes, 24);
    let mut memory = [0; MEMORY];
    memory.copy_from_slice(&bytes[DATA..REQUEST]);
    let vector = words::<3>(&memory, point);
    let eax = match operation {
        0 => {
            length_squared_0aef0(&mut stack, vector);
            seed
        }
        1 => {
            let mut corners = std::array::from_fn(|i| words::<3>(&memory, CORNERS + 12 * i));
            let eax = expand_corners_0c3b0(&mut corners, vector, &mut stack);
            put(&mut memory, CORNERS, corners.into_iter().flatten());
            eax
        }
        _ => panic!("invalid bounds operation"),
    };
    let reply = &mut bytes[REQUEST..];
    put(
        reply,
        0,
        [
            eax,
            0x007f,
            u32::from(stack.status),
            u32::from(stack.tags),
            mxcsr,
        ],
    );
    reply[20..100].copy_from_slice(stack.st.as_flattened());
    reply[100..].copy_from_slice(&memory);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_ANIMESH_BOUNDS_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/animesh-pose-20261226/bounds/animesh_bounds.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(Path::new(&root).join("AniMesh.dll"));
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn squared_length_leaves_extended_result_on_stack() {
    let mut input = fixed(0, 128, [THREE, FOUR, 0x4140_0000]);
    let before = input[DATA..REQUEST].to_vec();
    run_packet(&mut input);
    let reply = &input[REQUEST..];
    assert_eq!(
        words::<5>(reply, 0),
        [0x89ab_cdef, 0x007f, 0x3800, 0x3fff, 0x1f80]
    );
    assert_eq!(&reply[20..30], &[0, 0, 0, 0, 0, 0, 0, 0xa9, 0x06, 0x40]);
    assert_eq!(&reply[100..], before);
}

#[test]
fn corners_finite_and_signaling_nan() {
    for (point, eax, status, expected) in [
        (
            [0, SEVEN, FOUR],
            TWO,
            0x0100,
            [
                0, TWO, THREE, FOUR, TWO, THREE, FOUR, SEVEN, THREE, 0, SEVEN, THREE, 0, SEVEN,
                SIX, 0, TWO, SIX, FOUR, TWO, SIX, FOUR, SEVEN, SIX,
            ],
        ),
        (
            [0x7f81_2345, 0x8000_0000, 0x7f80_0000],
            0x8000_0000,
            0x0001,
            [
                0x7fc1_2345,
                0x8000_0000,
                THREE,
                FOUR,
                0x8000_0000,
                THREE,
                FOUR,
                FIVE,
                THREE,
                0x7fc1_2345,
                FIVE,
                THREE,
                0x7fc1_2345,
                FIVE,
                0x7f80_0000,
                0x7fc1_2345,
                0x8000_0000,
                0x7f80_0000,
                FOUR,
                0x8000_0000,
                0x7f80_0000,
                FOUR,
                FIVE,
                0x7f80_0000,
            ],
        ),
    ] {
        let mut input = fixed(1, 128, point);
        let guard = input[DATA..REQUEST].to_vec();
        run_packet(&mut input);
        let reply = &input[REQUEST..];
        assert_eq!(words::<5>(reply, 0), [eax, 0x007f, status, 0xffff, 0x1f80]);
        assert_eq!(words::<24>(reply, 100 + CORNERS), expected);
        assert_eq!(&reply[100..100 + CORNERS], &guard[..CORNERS]);
        assert_eq!(&reply[100 + CORNERS + 96..], &guard[CORNERS + 96..]);
    }
}

#[test]
#[ignore = "requires the SHA-checked x86 AniMesh bounds oracle"]
fn fixed_matches_native() {
    let inputs: Vec<_> = [
        (0, 128, [THREE, FOUR, 0x4140_0000]),
        (0, 128, [0x8000_0000, 0, 0x8000_0000]),
        (0, 128, [0x7f81_2345, 0x7f80_0000, 1]),
        (1, 128, [0, SEVEN, FOUR]),
        (1, 128, [0x7f81_2345, 0x8000_0000, 0x7f80_0000]),
        (1, CORNERS + 24, [0; 3]),
        (1, CORNERS + 1, [0; 3]),
    ]
    .into_iter()
    .map(|(op, point, vector)| fixed(op, point, vector))
    .collect();
    for (mut input, (eax, expected)) in inputs.clone().into_iter().zip(original(&inputs)) {
        assert_eq!(run_packet(&mut input), eax);
        assert_eq!(input, expected);
    }
}

fn number() -> impl Strategy<Value = u32> + Clone {
    prop_oneof![
        4 => proptest::sample::select(vec![
            0, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff, 0x0080_0000,
            ONE, 0xbf80_0000, 0x7f80_0000, 0xff80_0000, 0x7fc1_2345, 0x7f81_2345,
        ]),
        3 => any::<u32>(),
        4 => (any::<u32>(), 112_u32..=142)
            .prop_map(|(bits, exponent)| (bits & 0x807f_ffff) | (exponent << 23)),
    ]
}

fn compare_generated(operation: u32, seed: u64, label: &str) {
    let points = prop_oneof![
        3 => Just(128usize),
        3 => (0usize..8).prop_map(|row| CORNERS + 12 * row),
        3 => CORNERS..CORNERS + 96,
        1 => 0usize..=MEMORY - 12,
    ];
    let strategy = (
        points,
        proptest::array::uniform3(number()),
        proptest::array::uniform::<_, 24>(number()),
        any::<u32>(),
        0u32..=if operation == 0 { 3 } else { 7 },
        any::<u16>(),
        proptest::sample::select(vec![0x1f80, 0x3f81, 0x5fa0, 0x9fc0]),
    );
    property::compare(
        label,
        property::seed(seed),
        1024,
        strategy,
        |(point, vector, corners, salt, live, flags, mxcsr)| {
            packet(operation, point, vector, corners, salt, live, flags, mxcsr)
        },
        original,
        run_packet,
    );
}

#[test]
#[ignore = "requires the SHA-checked x86 AniMesh bounds oracle"]
fn generated_length_matches_native() {
    compare_generated(0, 0xaef0, "AniMesh.dll RVA 0xaef0");
}

#[test]
#[ignore = "requires the SHA-checked x86 AniMesh bounds oracle"]
fn generated_corners_match_native() {
    compare_generated(1, 0xc3b0, "AniMesh.dll RVA 0xc3b0");
}
