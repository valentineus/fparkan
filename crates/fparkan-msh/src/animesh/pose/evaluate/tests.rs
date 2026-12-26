use super::*;
use crate::animesh::pose::sample::{NodeSampleAuthor, NodeSampleKey, NodeSampleSource};

mod live;

struct Case(&'static str, [u32; 2], u32, [i16; 4]);

const NEAR: [i16; 4] = [32767, 611, -518, 1];
const WIDE: [i16; 4] = [0, 32767, 0, 0];
const CASES: [Case; 9] = [
    Case("first_only", [0, 0x40800000], 0, NEAR),
    Case("second_only", [0, 0x40800000], ONE, NEAR),
    Case("negative_a", [0xbf800000, 0x40800000], 0x3e800000, NEAR),
    Case("negative_b", [0, 0xbf800000], 0x3e800000, NEAR),
    Case("unordered_weight", [0, 0x40800000], 0x7fc12345, NEAR),
    Case("both_near", [0, 0x40800000], 0x3e800000, NEAR),
    Case(
        "both_short_arc",
        [0, 0x40800000],
        0x3f400000,
        [-32767, -128, 256, 0],
    ),
    Case("both_wide", [0, 0x40800000], 0x3eaaaaab, WIDE),
    Case("fractional_second", [0xbf800000, 0x40733333], ONE, WIDE),
];

const SCRATCH_A: LocalPoseScratch = LocalPoseScratch {
    quaternions: [[ONE, 0, 0, 0], [0, ONE, 0, 0]],
    positions: [
        [0x3f800000, 0x40000000, 0x40400000],
        [0x41100000, 0x41200000, 0x41300000],
    ],
};
const SCRATCH_B: LocalPoseScratch = LocalPoseScratch {
    quaternions: [[0, ONE, 0, 0], [ONE, 0, 0, 0]],
    positions: [
        [0xc1000000, 0x41000000, 0x41000000],
        [0xbf800000, 0x40000000, 0x41000000],
    ],
};
const SCRATCH_CASES: [(Case, &LocalPoseScratch); 2] = [
    (
        Case("scratch_a", [0xbf800000; 2], 0x3e800000, NEAR),
        &SCRATCH_A,
    ),
    (
        Case("scratch_b", [0xbf800000; 2], 0x3e800000, NEAR),
        &SCRATCH_B,
    ),
];

fn run(case: &Case, scratch: Option<&LocalPoseScratch>) -> (LocalNodeMatrix, u32, u32, X87Stack) {
    let keys = [
        NodeSampleKey {
            position: [0x80000000, 0x3f8d5678, 0x40432101],
            frame: 0,
            rotation: [32767, 513, -517, 0],
        },
        NodeSampleKey {
            position: [0x40a87f01, 0xc0901223, 0x3e1c0d33],
            frame: 0x40800000,
            rotation: case.3,
        },
    ];
    let source = NodeSampleSource {
        authors: &[NodeSampleAuthor {
            map_start: 0,
            last_key: 1,
        }],
        frame_map: &[0; 8],
        keys: &keys,
        frame_count: 8,
    };
    let mut stack = X87Stack::EMPTY;
    let mut cell = 0x12345678;
    let mut mxcsr = 0x1f80;
    let request = LocalPoseRequest {
        phase: case.1,
        scratch,
    };
    let matrix = node_local_matrix_12560(
        source, 0, request, case.2, 0x38000100, &mut stack, &mut cell, &mut mxcsr,
    )
    .unwrap();
    (matrix, cell, mxcsr, stack)
}

#[test]
fn single_native_sample_keeps_fixed_point_words_and_signed_zero() {
    let (matrix, cell, mxcsr, stack) = run(&CASES[0], None);
    assert_eq!(
        matrix.words,
        [
            0x3f7fdf5f, 0xba0182a5, 0x3d014102, 0x80000000, 0xba0182a5, 0x3f7fdfdf, 0x3d004100,
            0x3f8d5678, 0xbd014102, 0xbd004100, 0x3f7fbf3e, 0x40432101, 0, 0, 0, ONE,
        ]
    );
    assert_eq!(matrix.eax, LocalMatrixEax::PositionZ(0x40432101));
    assert_eq!(
        (cell, mxcsr, stack.status, stack.tags),
        (0x12345678, 0x1fa0, 0x4020, 0xffff)
    );
}

#[test]
fn absent_phases_use_both_supplied_native_scratch_buffers() {
    let (case, scratch) = &SCRATCH_CASES[0];
    let (matrix, cell, mxcsr, stack) = run(case, Some(scratch));
    assert_eq!(
        matrix.words,
        [
            ONE, 0, 0, 0x40400000, 0, 0x3f3509a2, 0x3f34ff4b, 0x40800000, 0, 0xbf34ff4b,
            0x3f3509a2, 0x40a00000, 0, 0, 0, ONE,
        ]
    );
    assert_eq!(matrix.eax, LocalMatrixEax::QuaternionMatrixStack);
    assert_eq!(
        (cell, mxcsr, stack.status, stack.tags),
        (0x3f7ff800, 0x1fa0, 0x0020, 0xffff)
    );
    assert_eq!(run(&CASES[0], Some(scratch)), run(&CASES[0], None));
}

#[test]
#[ignore = "set FPARKAN_ANIMESH_POSE_MATRIX_ORACLE to animesh_pose_matrix.cpp output"]
fn local_pose_matrix_replays_native_calls() {
    let path = std::env::var_os("FPARKAN_ANIMESH_POSE_MATRIX_ORACLE").unwrap();
    let rows = std::fs::read_to_string(path).unwrap();
    let mut lines = rows.lines();
    for (case, scratch) in CASES.iter().map(|case| (case, None)).chain(
        SCRATCH_CASES
            .iter()
            .map(|(case, scratch)| (case, Some(*scratch))),
    ) {
        let mut fields = lines.next().unwrap().split_ascii_whitespace();
        assert_eq!(fields.next(), Some(case.0));
        let mut field = |key: &str| {
            let (name, value) = fields.next().unwrap().split_once('=').unwrap();
            assert_eq!(name, key, "{}", case.0);
            value
        };
        let parse = |word| u32::from_str_radix(word, 16).unwrap();
        assert_eq!([parse(field("a")), parse(field("b"))], case.1);
        assert_eq!(parse(field("weight")), case.2);
        let (matrix, cell, mxcsr, stack) = run(case, scratch);
        let eax = match field("eax") {
            "stack" => LocalMatrixEax::QuaternionMatrixStack,
            word => LocalMatrixEax::PositionZ(parse(word)),
        };
        assert_eq!(matrix.eax, eax, "{} EAX", case.0);
        assert_eq!(cell, parse(field("cell")), "{} length cell", case.0);
        assert_eq!(mxcsr, parse(field("csr")), "{} MXCSR", case.0);
        assert_eq!(u32::from(stack.status), parse(field("sw")), "{} SW", case.0);
        assert_eq!(u32::from(stack.tags), parse(field("tags")), "{} TW", case.0);
        let words: Vec<_> = field("matrix").split(',').map(parse).collect();
        assert_eq!(matrix.words, words.as_slice(), "{} matrix", case.0);
        let actual = stack
            .st
            .iter()
            .flatten()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        assert_eq!(actual, field("st"), "{} x87 registers", case.0);
        assert_eq!(fields.next(), None);
    }
    assert_eq!(lines.next(), None);
}
