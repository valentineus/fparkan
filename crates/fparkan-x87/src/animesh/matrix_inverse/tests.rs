use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::path::{Path, PathBuf};
use std::process::Command;

const PACKET: usize = 192;
const IDENTITY: [u32; 16] = [ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE];

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn half(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}

fn put_word(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn put_half(bytes: &mut [u8], at: usize, value: u16) {
    bytes[at..at + 2].copy_from_slice(&value.to_le_bytes());
}

fn put_words(bytes: &mut [u8], at: usize, values: &[u32]) {
    for (index, &value) in values.iter().enumerate() {
        put_word(bytes, at + index * 4, value);
    }
}

fn words<const N: usize>(bytes: &[u8], at: usize) -> [u32; N] {
    std::array::from_fn(|index| word(bytes, at + index * 4))
}

fn initial_stack(kind: u8) -> X87Stack {
    let mut stack = X87Stack::EMPTY;
    match kind {
        0 => {}
        1 => stack.status = 0x0120,
        2 => {
            stack.fld_m32(ONE);
            stack.fdiv_m32(ZERO);
            stack.fstp_st0();
            stack.fld_m32(0x3f81_2345);
            stack.fld_m32(0xc020_0000);
        }
        _ => unreachable!(),
    }
    stack
}

#[derive(Clone, Copy)]
struct Input {
    operation: u32,
    matrix: [u32; 16],
    pivots: [u32; 4],
    sign: u32,
    rhs: [u32; 4],
    stack: X87Stack,
    csr: u32,
}

impl Input {
    fn packet(self) -> Vec<u8> {
        let mut bytes = vec![0; PACKET];
        put_word(&mut bytes, 0, self.operation);
        put_half(&mut bytes, 4, self.stack.status);
        put_half(&mut bytes, 6, self.stack.tags);
        for (dst, reg) in bytes[8..88].chunks_exact_mut(10).zip(self.stack.st) {
            dst.copy_from_slice(&reg);
        }
        put_word(&mut bytes, 88, self.csr);
        put_words(&mut bytes, 92, &self.matrix);
        put_words(&mut bytes, 156, &self.pivots);
        put_word(&mut bytes, 172, self.sign);
        put_words(&mut bytes, 176, &self.rhs);
        bytes
    }
}

fn input(operation: u32, matrix: [u32; 16]) -> Input {
    Input {
        operation,
        matrix,
        pivots: [0, 1, 2, 3],
        sign: 0xdead_beef,
        rhs: [ONE, 0, 0, 0],
        stack: initial_stack(0),
        csr: 0x1fa2,
    }
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), PACKET);
    let operation = word(bytes, 0);
    let mut stack = X87Stack {
        status: half(bytes, 4),
        tags: half(bytes, 6),
        st: std::array::from_fn(|index| bytes[8 + index * 10..18 + index * 10].try_into().unwrap()),
    };
    let csr = word(bytes, 88);
    let mut matrix = words(bytes, 92);
    let mut pivots = words(bytes, 156);
    let mut sign = word(bytes, 172);
    let mut rhs = words(bytes, 176);
    match operation {
        0 => factor_17ee0(&mut matrix, &mut pivots, &mut sign, &mut stack).unwrap(),
        1 => solve_26a0(&matrix, &pivots, &mut rhs, &mut stack).unwrap(),
        _ => unreachable!(),
    }
    bytes.fill(0);
    put_half(bytes, 0, 0x007f);
    put_half(bytes, 2, stack.status);
    put_half(bytes, 4, stack.tags);
    put_word(bytes, 8, csr);
    for (dst, reg) in bytes[12..92].chunks_exact_mut(10).zip(stack.st) {
        dst.copy_from_slice(&reg);
    }
    put_words(bytes, 92, &matrix);
    put_words(bytes, 156, &pivots);
    put_word(bytes, 172, sign);
    put_words(bytes, 176, &rhs);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_ANIMESH_SCENE_SOLVER_ORACLE").unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp/animesh-scene-solver.exe")
            .into_os_string()
    });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy").into_os_string());
    let mut command = Command::new(exe);
    command
        .arg(Path::new(&root).join("AniMesh.dll"))
        .arg("--stdio");
    oracle::standalone_results(command, PACKET, PACKET, inputs)
}

fn exact(f: f32) -> u32 {
    f.to_bits()
}

fn fixed_inputs() -> Vec<Input> {
    let mut negative_zero = IDENTITY;
    negative_zero[8] = 0x8000_0000;
    let uneven = [
        3.0, -2.0, 0.5, 7.0, 1.0, 4.0, -3.0, 0.25, 2.0, 0.75, 5.0, -1.0, 0.125, 2.0, 1.0, 3.0,
    ]
    .map(exact);
    let swaps = [
        0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
    .map(exact);
    let ties = [
        2.0, 1.0, 0.0, 0.0, 4.0, 0.0, 2.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 1.0, 3.0,
    ]
    .map(exact);
    let singular = [1.0, 2.0, 3.0, 4.0]
        .map(exact)
        .repeat(4)
        .try_into()
        .unwrap();
    let zero_column = [
        0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 2.0, 3.0, 4.0,
    ]
    .map(exact);
    let mut qnan = IDENTITY;
    qnan[10] = 0x7fc1_2345;
    let mut snan = IDENTITY;
    snan[10] = 0x7f81_2345;
    let mut cases = vec![
        input(0, negative_zero),
        input(0, uneven),
        input(0, swaps),
        input(0, ties),
        input(0, singular),
        input(0, zero_column),
        input(0, qnan),
        input(0, snan),
    ];
    for (index, case) in cases.iter_mut().enumerate() {
        case.stack = initial_stack((index % 3) as u8);
    }
    for (index, rhs) in [
        [ZERO, 0x8000_0000, ONE, 0x4000_0000],
        [0x8000_0000, ZERO, ZERO, ZERO],
        [0x7fc1_2345, ONE, ZERO, ZERO],
        [0x7f81_2345, 0x0000_0001, 0x8000_0001, ONE],
    ]
    .into_iter()
    .enumerate()
    {
        let mut case = input(1, uneven);
        case.pivots = [2, 0, 3, 1];
        case.rhs = rhs;
        case.stack = initial_stack((index % 3) as u8);
        cases.push(case);
    }
    cases
}

#[test]
fn live_negative_zero_identity_inverts_to_positive_zero() {
    let mut matrix = IDENTITY;
    matrix[8] = 0x8000_0000;
    let original = matrix;
    let mut pivots = [u32::MAX; 4];
    let mut sign = 0;
    let mut stack = initial_stack(1);
    factor_17ee0(&mut matrix, &mut pivots, &mut sign, &mut stack).unwrap();
    assert_eq!((matrix, pivots, sign), (original, [0, 1, 2, 3], ONE));
    let mut inverse = [0; 16];
    for column in 0..4 {
        let mut rhs = [0; 4];
        rhs[column] = ONE;
        solve_26a0(&matrix, &pivots, &mut rhs, &mut stack).unwrap();
        for row in 0..4 {
            inverse[row * 4 + column] = rhs[row];
        }
    }
    assert_eq!(inverse, IDENTITY);
    assert_eq!(
        stack,
        X87Stack {
            status: 0x0020,
            ..X87Stack::EMPTY
        }
    );
}

#[test]
fn singular_pivots_and_invalid_addresses_follow_native_boundaries() {
    let mut matrix = [1.0, 2.0, 3.0, 4.0]
        .map(exact)
        .repeat(4)
        .try_into()
        .unwrap();
    let mut pivots = [u32::MAX; 4];
    let mut sign = 0;
    let mut stack = X87Stack::EMPTY;
    factor_17ee0(&mut matrix, &mut pivots, &mut sign, &mut stack).unwrap();
    assert_eq!((pivots, sign), ([3; 4], 0xbf80_0000));
    assert_eq!([matrix[5], matrix[10], matrix[15]], [SMALL_PIVOT; 3]);

    let mut zero = [0; 16];
    let error = factor_17ee0(&mut zero, &mut pivots, &mut sign, &mut stack).unwrap_err();
    assert_eq!(error, MatrixInverseError::UnselectedPivot { column: 0 });

    let mut rhs = [ONE, 0x4000_0000, ZERO, ZERO];
    let error = solve_26a0(&IDENTITY, &[1, 4, 2, 3], &mut rhs, &mut stack).unwrap_err();
    assert_eq!(
        error,
        MatrixInverseError::InvalidPivot {
            rva: 0x26ba,
            column: 1,
            pivot: 4
        }
    );
    assert_eq!(rhs, [0x4000_0000, ONE, ZERO, ZERO]);
}

#[test]
#[ignore = "requires GOG AniMesh.dll and the standalone x86 solver fixture"]
fn fixed_vectors_match_original_full() {
    let inputs: Vec<_> = fixed_inputs().into_iter().map(Input::packet).collect();
    let results = original(&inputs);
    assert_eq!(results.len(), inputs.len());
    for (index, (mut input, (eax, expected))) in inputs.into_iter().zip(results).enumerate() {
        let actual_eax = run(&mut input);
        assert_eq!(actual_eax, eax, "case {index}");
        for (at, (&actual, &expected)) in input.iter().zip(&expected).enumerate() {
            assert_eq!(actual, expected, "case {index}, response byte {at:#x}");
        }
    }
}

#[test]
#[ignore = "set FPARKAN_ANIMESH_SCENE_PARENT_LIVE_REPLAY to scene-parent-live.tsv"]
fn parent_inverse_matches_live_words_and_status() {
    fn hex(text: &str) -> u32 {
        u32::from_str_radix(text, 16).unwrap()
    }
    fn matrix(text: &str) -> [u32; 16] {
        text.split(',')
            .map(hex)
            .collect::<Vec<_>>()
            .try_into()
            .unwrap()
    }
    let path = std::env::var_os("FPARKAN_ANIMESH_SCENE_PARENT_LIVE_REPLAY").unwrap();
    let tsv = std::fs::read_to_string(path).unwrap();
    let mut lines = tsv.lines();
    let header: Vec<_> = lines.next().unwrap().split('\t').collect();
    let mut count = 0;
    for line in lines {
        let fields: Vec<_> = line.split('\t').collect();
        assert_eq!(fields.len(), header.len());
        let field = |key: &str| fields[header.iter().position(|name| *name == key).unwrap()];
        let seq = field("seq");
        assert_eq!(hex(field("query_cw")), 0x007f, "row {seq}");
        let mut stack = X87Stack {
            status: hex(field("query_sw")) as u16,
            tags: hex(field("query_tw")) as u16,
            // The capture contains the status and tags, but no register image.
            ..X87Stack::EMPTY
        };
        let mut factors = matrix(field("parent_words"));
        let mut pivots = [0; 4];
        let mut sign = 0;
        factor_17ee0(&mut factors, &mut pivots, &mut sign, &mut stack).unwrap();
        let mut inverse = [0; 16];
        for column in 0..4 {
            let mut rhs = [0; 4];
            rhs[column] = ONE;
            solve_26a0(&factors, &pivots, &mut rhs, &mut stack).unwrap();
            for row in 0..4 {
                inverse[row * 4 + column] = rhs[row];
            }
        }
        assert_eq!(inverse, matrix(field("inverse_words")), "row {seq}");
        assert_eq!(
            u32::from(stack.status),
            hex(field("compose_sw")),
            "row {seq}"
        );
        assert_eq!(u32::from(stack.tags), hex(field("compose_tw")), "row {seq}");
        count += 1;
    }
    assert!(count > 0);
    eprintln!("matched {count} parent inverse matrices and observed x87 SW/TW");
}

fn finite(value: i16) -> u32 {
    (f32::from(value) * 0.0625).to_bits()
}

fn dominant(values: [i16; 16], mut permutation: u8) -> [u32; 16] {
    let mut matrix = std::array::from_fn(|index| {
        if index / 4 == index % 4 {
            (32.0 + f32::from(values[index].unsigned_abs()) * 0.0625).to_bits()
        } else {
            finite(values[index])
        }
    });
    for row in 0..3 {
        let other = row + usize::from(permutation) % (4 - row);
        permutation /= (4 - row) as u8;
        for column in 0..4 {
            matrix.swap(row * 4 + column, other * 4 + column);
        }
    }
    matrix
}

fn special_word() -> impl Strategy<Value = u32> {
    prop_oneof![
        6 => (-64_i16..=64).prop_map(finite),
        2 => proptest::sample::select(vec![
            0, 0x8000_0000, 1, 0x8000_0001, 0x7f80_0000, 0xff80_0000,
            0x7fc1_2345, 0x7f81_2345, 0xffc5_4321,
        ]),
    ]
}

#[test]
#[ignore = "requires GOG AniMesh.dll and the standalone x86 solver fixture"]
fn factor_generated_matches_original() {
    property::compare(
        "AniMesh.dll RVA 0x17ee0",
        property::seed(0x17ee0),
        1024,
        (
            proptest::array::uniform16(-64_i16..=64),
            0_u8..24,
            0_u8..3,
            any::<u32>(),
        ),
        |(values, permutation, stack, sign)| {
            let mut case = input(0, dominant(values, permutation));
            case.stack = initial_stack(stack);
            case.sign = sign;
            case.pivots = [sign; 4];
            case.packet()
        },
        original,
        run,
    );
}

#[test]
#[ignore = "requires GOG AniMesh.dll and the standalone x86 solver fixture"]
fn solve_generated_matches_original() {
    property::compare(
        "AniMesh.dll RVA 0x26a0",
        property::seed(0x26a0),
        1024,
        (
            proptest::array::uniform16(-64_i16..=64),
            proptest::array::uniform4(0_u32..4),
            proptest::array::uniform4(special_word()),
            0_u8..3,
            any::<u32>(),
        ),
        |(values, pivots, rhs, stack, sign)| {
            let mut case = input(1, values.map(finite));
            for row in 0..4 {
                case.matrix[row * 4 + row] = if row % 2 == 0 { ONE } else { 0xbf80_0000 };
            }
            case.pivots = pivots;
            case.rhs = rhs;
            case.stack = initial_stack(stack);
            case.sign = sign;
            case.packet()
        },
        original,
        run,
    );
}
