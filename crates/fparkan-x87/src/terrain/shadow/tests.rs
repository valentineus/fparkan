use super::*;
use crate::{fld32, Real};

// GOG Terrain.dll SHA-256 af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
// GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
// s7k1-column.txt (M, C) and s7k1-world.txt (D).
const SCALES: [[u32; 3]; 16] = [
    [0x3f800000, 0x3f800000, 0x3f800000],
    [0x40000000, 0x40400000, 0x40800000],
    [0x40400000, 0x40000000, 0x3f800000],
    [0xbf800000, 0, 0xc0800000],
    [0x3f800000, 0x40000000, 0x40000000],
    [0x40000000, 0x3f800000, 0x40000000],
    [0x40000000, 0x40000000, 0x3f800000],
    [0x80000000, 0, 0x80000000],
    [0x7fc12345, 0x3f800000, 0x3f800000],
    [0x3f800000, 0x7f812345, 0x3f800000],
    [0x3f800000, 0x3f800000, 0x7f812345],
    [0x7f800000, 0xff800000, 0x7f7fffff],
    [0x00800000, 1, 0x80000001],
    [0x3dfff463, 0x3dfff5dd, 0x3dfffec5],
    [0x3f800001, 0x3f000001, 0xbf7fffff],
    [0xffc02111, 0x7fc02222, 0xff802333],
];

fn matrix(which: u32) -> [u32; 16] {
    let mut matrix = [
        0xbf76a77e, 0x3e891446, 0, 0x43ef8fde, 0xbe891446, 0xbf76a77e, 0, 0x4446fd04, 0, 0,
        0x3f800000, 0x3fcfb9c3, 0, 0, 0, 0x3f800000,
    ];
    match which {
        0 => matrix,
        1 => {
            matrix[1] = 0x7f801234;
            matrix[7] = 0xff811111;
            matrix[10] = 0x80000000;
            matrix[14] = 0x80001234;
            matrix
        }
        2 => std::array::from_fn(|i| 0x40100101 + i as u32 * 0x8315),
        _ => unreachable!(),
    }
}

fn stack(depth: u32) -> X87Stack {
    let mut stack = X87Stack::EMPTY;
    stack.st = [fld32(1.0); 8];
    for _ in 0..depth {
        stack.fld_m32(0x3f800000);
    }
    stack
}

#[test]
fn largest_scale_from_original() {
    let indices = [0, 2, 0, 1, 1, 0, 0, 0, 1, 2, 2, 0, 0, 2, 0, 2];
    let statuses = [
        0x4000, 0x0100, 0, 0, 0x4000, 0x4000, 0, 0x4000, 0x4001, 0x4501, 0x4501, 0, 2, 0x0100, 0,
        0x4501,
    ];
    for (si, scale) in SCALES.into_iter().enumerate() {
        let mut stack = stack(0);
        assert_eq!(
            largest_scale_31f20(&mut stack, scale),
            indices[si],
            "M {si:x} index"
        );
        assert_eq!(stack.status, statuses[si], "M {si:x} status");
        assert_eq!(stack.tags, 0xffff, "M {si:x} tags");
    }
}

#[test]
fn scaled_column_from_original() {
    let mut matrix = matrix(2);
    let mut stack = stack(0);
    scale_column_19670(&mut stack, &mut matrix, 3, SCALES[1][2]);
    assert_eq!(
        matrix,
        [
            0x40100101, 0x40108416, 0x4011072b, 0x41118a40, 0x40120d55, 0x4012906a, 0x4013137f,
            0x41139694, 0x401419a9, 0x40149cbe, 0x40151fd3, 0x4115a2e8, 0x401625fd, 0x4016a912,
            0x40172c27, 0x4017af3c,
        ]
    );
}

#[test]
fn scaled_shadow_matrix_from_original() {
    let cases = [
        (
            0xd,
            [
                0x3dfff463, 0x3dfff5dd, 0x3dfffec5, 0x410005cf, 0x41000512, 0x4100009e, 0x00080002,
            ],
            [
                0xbdf69c4e, 0x3d090ed8, 0, 0x43ef8fde, 0xbd090e0e, 0xbdf69dba, 0, 0x4446fd04, 0, 0,
                0x3dfffec5, 0x3fcfb9c3, 0, 0, 0, 0x3f800000,
            ],
            0x0120,
        ),
        (
            7,
            [
                0x80000000, 0, 0x80000000, 0xff800000, 0x7f800000, 0xff800000, 0x00080000,
            ],
            [
                0, 0, 0x80000000, 0x43ef8fde, 0, 0x80000000, 0x80000000, 0x4446fd04, 0x80000000, 0,
                0x80000000, 0x3fcfb9c3, 0, 0, 0, 0x3f800000,
            ],
            0x4004,
        ),
    ];
    for (si, expected_local, expected_matrix, status) in cases {
        let mut stack = stack(0);
        let (matrix, local) = scale_shadow_matrix_30d00(&mut stack, matrix(0), SCALES[si]);
        assert_eq!(matrix, expected_matrix, "D {si:x} matrix");
        assert_eq!(local, expected_local, "D {si:x} local");
        assert_eq!(stack.status, status, "D {si:x} status");
        assert_eq!(stack.tags, 0xffff, "D {si:x} tags");
    }
}

fn hex(word: &str) -> u32 {
    u32::from_str_radix(word, 16).unwrap()
}

fn real(word: &str) -> Real {
    assert_eq!(word.len(), 20);
    std::array::from_fn(|i| u8::from_str_radix(&word[2 * i..2 * i + 2], 16).unwrap())
}

fn check_stack(stack: &X87Stack, expected: &[&str], location: &[&str]) {
    assert_eq!(expected.len(), 10);
    assert_eq!(
        u32::from(stack.status),
        hex(expected[0]),
        "{location:?} status"
    );
    assert_eq!(u32::from(stack.tags), hex(expected[1]), "{location:?} tags");
    let registers: [Real; 8] = std::array::from_fn(|i| real(expected[i + 2]));
    assert_eq!(stack.st, registers, "{location:?} registers");
}

#[test]
#[ignore = "requires original GOG s7k1-column.txt and s7k1-world.txt captures"]
fn terrain_shadow_scale_matches_original() {
    let directory = std::path::PathBuf::from(
        std::env::var_os("FPARKAN_SHADOW_VECTORS").expect("FPARKAN_SHADOW_VECTORS"),
    );
    let column = std::fs::read_to_string(directory.join("s7k1-column.txt")).unwrap();
    let mut count_m = 0;
    let mut count_c = 0;
    let mut lines = column.lines();
    for line in lines.by_ref().take(2960) {
        let fields: Vec<_> = line.split_whitespace().collect();
        match fields[0] {
            "M" => {
                assert_eq!(fields.len(), 14);
                let si = hex(fields[1]) as usize;
                let mut stack = stack(hex(fields[2]));
                let result = largest_scale_31f20(&mut stack, SCALES[si]);
                assert_eq!(result, hex(fields[3]), "{:?} EAX", &fields[..3]);
                check_stack(&stack, &fields[4..], &fields[..3]);
                count_m += 1;
            }
            "C" => {
                assert_eq!(fields.len(), 32);
                let mut matrix = matrix(hex(fields[1]));
                let si = hex(fields[2]) as usize;
                let j = hex(fields[3]) as usize;
                let mut stack = stack(hex(fields[4]));
                scale_column_19670(&mut stack, &mut matrix, hex(fields[5]), SCALES[si][j]);
                let expected: [u32; 16] = std::array::from_fn(|i| hex(fields[6 + i]));
                assert_eq!(matrix, expected, "{:?} matrix", &fields[..6]);
                check_stack(&stack, &fields[22..], &fields[..6]);
                count_c += 1;
            }
            _ => panic!("unexpected row {line}"),
        }
    }
    assert_eq!((count_m, count_c), (80, 2880));
    assert_eq!(lines.next(), Some("OK"));
    assert_eq!(lines.next(), None);

    let world = std::fs::read_to_string(directory.join("s7k1-world.txt")).unwrap();
    let mut count_d = 0;
    for line in world.lines().skip(28) {
        let fields: Vec<_> = line.split_whitespace().collect();
        if fields.len() != 106
            || fields[0] != "D"
            || fields[5..8] != ["5", "2", "3"]
            || fields[8..10] != ["1", "1"]
        {
            continue;
        }
        let si = hex(fields[1]) as usize;
        let matrix = matrix(hex(fields[2]));
        let mut stack = stack(hex(fields[3]));
        let (matrix, local) = scale_shadow_matrix_30d00(&mut stack, matrix, SCALES[si]);
        let expected_local: [u32; 7] = std::array::from_fn(|i| hex(fields[15 + i]));
        let expected_matrix: [u32; 16] = std::array::from_fn(|i| hex(fields[22 + i]));
        assert_eq!(local, expected_local, "{:?} local", &fields[..5]);
        assert_eq!(matrix, expected_matrix, "{:?} matrix", &fields[..5]);
        check_stack(&stack, &fields[76..86], &fields[..5]);
        count_d += 1;
    }
    assert_eq!(count_d, 480);
    eprintln!("matched {count_m} largest-scale, {count_c} scaled-column and {count_d} shadow-matrix states");
}
