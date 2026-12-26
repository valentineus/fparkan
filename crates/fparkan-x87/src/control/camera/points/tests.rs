use super::*;

const ONE: u32 = 0x3f80_0000;

// Matrices supplied to the native mesh callback. The surrounding bytes are
// initialized to 0xa5. The first two represent captured camera bases.
#[rustfmt::skip]
const MATRICES: [[u32; 16]; 3] = [
    [
        0x00000000, 0xbf7fff9b, 0x00000000, 0xb065f340,
        0x3f714dc8, 0x00000000, 0xbeaac770, 0x3e40d100,
        0x3eaac7b3, 0x00000000, 0x3f714d69, 0x3f4c7e10,
        0x00000000, 0x00000000, 0x00000000, 0x3f800000,
    ],
    [
        0xb31dfa16, 0xbf800000, 0xb2cadf23, 0x44240fc6,
        0x3f576aa4, 0xb33bbd2e, 0x3f0a5141, 0x447d6d8f,
        0xbf0a5141, 0x00000000, 0x3f576aa4, 0x43108be0,
        0x00000000, 0x00000000, 0x00000000, 0x3f800000,
    ],
    [
        0x3f800000, 0x00000000, 0x00000000, 0x41a00000,
        0x00000000, 0x3f800000, 0x00000000, 0x41f00000,
        0x4c800000, 0x3f000000, 0xcc800000, 0x3e800000,
        0x00000000, 0x00000000, 0x00000000, 0x3f800000,
    ],
];

struct Case {
    name: &'static str,
    point: CameraPoint,
    scale: [u32; 3],
    mode: u32,
    matrix: usize,
    matrix_index: usize,
    outputs: PointOutputs,
    depth: usize,
    reply: bool,
    mutate: bool,
    lookup: u16,
    status: u16,
    tags: u16,
    patches: &'static [(usize, &'static str)],
    st: &'static str,
}

// Control.dll 0x1b4f0, SHA-256 bcb86318089028548a178b03a21accdce15df0cc85ddd91674cf3c2f55012c6e.
// Captured with CW=0x007f, MXCSR=0x1f80 and FLD1 for each live stack entry.
// Patches cover every changed byte of the 112-byte memory image.
#[rustfmt::skip]
const CASES: &[Case] = &[
    Case {
        name: "ltw_center", point: CameraPoint { node: 11,
            position: [0x00000000, 0x00000000, 0x00000000], direction: [0x00000000, 0x00000000, 0x3f800000] },
        scale: [ONE; 3], mode: 0x00000000, matrix: 16, matrix_index: 0,
        outputs: PointOutputs { position: Some(0x50), direction: Some(0x60) },
        depth: 0, reply: true, mutate: false,
        lookup: 0x0000, status: 0x0000, tags: 0xffff,
        patches: &[(80, "40f365b000d1403e107e4c3f"), (96, "0000000070c7aabe694d713f")],
        st: "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000694df1fe3f000000000070c7aafdbf000000000000000000000000000000694df1fe3f",
    },
    Case {
        name: "ltw_target", point: CameraPoint { node: 8,
            position: [0x00000000, 0x3f000000, 0x00000000], direction: [0x00000000, 0x3f800000, 0x00000000] },
        scale: [ONE; 3], mode: 0x00000000, matrix: 16, matrix_index: 0,
        outputs: PointOutputs { position: None, direction: Some(0x60) },
        depth: 0, reply: true, mutate: false,
        lookup: 0x0000, status: 0x0000, tags: 0xffff,
        patches: &[(96, "9bff7fbf0000000000000000")],
        st: "0000000000000000000000000000009bfffffebf000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    },
    Case {
        name: "mtw_center", point: CameraPoint { node: 8,
            position: [0x80000000, 0x00000000, 0x00000000], direction: [0x00000000, 0x00000000, 0x3f800000] },
        scale: [ONE; 3], mode: 0x00000000, matrix: 16, matrix_index: 1,
        outputs: PointOutputs { position: Some(0x50), direction: Some(0x60) },
        depth: 0, reply: true, mutate: false,
        lookup: 0x0000, status: 0x0000, tags: 0xffff,
        patches: &[(80, "c60f24448f6d7d44e08b1043"), (96, "23dfcab241510a3fa46a573f")],
        st: "00000000000000000000000000000023dfcae5bf00000000000000000080000000000000000000000000000000a46ad7fe3f000000000041518afe3f000000000000000000000000000000a46ad7fe3f",
    },
    Case {
        name: "mtw_target", point: CameraPoint { node: 7,
            position: [0x00000000, 0x3f000000, 0x00000000], direction: [0x00000000, 0x3f800000, 0x00000000] },
        scale: [ONE; 3], mode: 0x00000000, matrix: 16, matrix_index: 1,
        outputs: PointOutputs { position: None, direction: Some(0x60) },
        depth: 0, reply: true, mutate: false,
        lookup: 0x0000, status: 0x0000, tags: 0xffff,
        patches: &[(96, "000080bf2ebd3bb300000000")],
        st: "000000000000000000000000000000000080ffbf00000000002ebdbbe6bf00000000002ebdbbe6bf0000000000000000000000000000002ebdbbe6bf0000000000000000000000000000000000000000",
    },
    Case {
        name: "nonzero_mode", point: CameraPoint { node: 23,
            position: [0x3f800000, 0x3f800000, 0x3f800000], direction: [0x3f800000, 0x3f800000, 0x3f800000] },
        scale: [ONE; 3], mode: 0x00000002, matrix: 16, matrix_index: 2,
        outputs: PointOutputs { position: Some(0x50), direction: Some(0x60) },
        depth: 1, reply: true, mutate: false,
        lookup: 0x3800, status: 0x3800, tags: 0x3fff,
        patches: &[(80, "0000a8410000f8410000403f"), (96, "0000803f0000803f0000003f")],
        st: "0000000000000080ff3f0000000000000080ff3f0000000000000080ff3f0000000000000080ff3f000000000000008019c00000000000000080ff3f0000000000000080fe3f0000000000000080fe3f",
    },
    Case {
        name: "unstored_pose", point: CameraPoint { node: 23,
            position: [0x3f800000, 0x3f800000, 0x3f800000], direction: [0x3f800000, 0x3f800000, 0x3f800000] },
        scale: [ONE; 3], mode: 0x00000001, matrix: 16, matrix_index: 2,
        outputs: PointOutputs { position: Some(0x50), direction: Some(0x60) },
        depth: 0, reply: true, mutate: false,
        lookup: 0x0000, status: 0x0000, tags: 0xffff,
        patches: &[(80, "0000803f0000803f0000803f"), (96, "0000803f0000803f0000803f")],
        st: "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ff3f",
    },
    Case {
        name: "callback_only", point: CameraPoint { node: 44,
            position: [0x7fc12345, 0x7fa11234, 0x00000000], direction: [0x7fc12345, 0x7fa11234, 0x80000000] },
        scale: [0xffc56789, 0x7fc67890, 0x3f800000], mode: 0x00000000, matrix: 16, matrix_index: 2,
        outputs: PointOutputs { position: None, direction: None },
        depth: 1, reply: false, mutate: false,
        lookup: 0x3801, status: 0x3801, tags: 0x3fff,
        patches: &[],
        st: "0000000000000080ff3f00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080",
    },
    Case {
        name: "local_outputs_null", point: CameraPoint { node: 44,
            position: [0x7fc12345, 0x7fa11234, 0x00000000], direction: [0x7fc12345, 0x7fa11234, 0x80000000] },
        scale: [0xffc56789, 0x7fc67890, 0x3f800000], mode: 0x00000001, matrix: 16, matrix_index: 2,
        outputs: PointOutputs { position: None, direction: None },
        depth: 1, reply: false, mutate: false,
        lookup: 0x0000, status: 0x3801, tags: 0x3fff,
        patches: &[],
        st: "0000000000000080ff3f00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080",
    },
    Case {
        name: "local_distinct_nan", point: CameraPoint { node: 44,
            position: [0x7fc12345, 0x7fa11234, 0x00000000], direction: [0x7fc12345, 0x7fa11234, 0x80000000] },
        scale: [0xffc56789, 0x7fc67890, 0x3f800000], mode: 0x00000001, matrix: 16, matrix_index: 2,
        outputs: PointOutputs { position: Some(0x50), direction: Some(0x60) },
        depth: 0, reply: true, mutate: false,
        lookup: 0x0000, status: 0x0001, tags: 0xffff,
        patches: &[(80, "8967c5ff9078c67f00000000"), (96, "8967c5ff3412e17f00000080")],
        st: "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080",
    },
    Case {
        name: "position_overwrites_matrix", point: CameraPoint { node: 23,
            position: [0x3f800000, 0x3f800000, 0x3f800000], direction: [0x3f800000, 0x3f800000, 0x3f800000] },
        scale: [ONE; 3], mode: 0x00000000, matrix: 16, matrix_index: 2,
        outputs: PointOutputs { position: Some(0x10), direction: Some(0x60) },
        depth: 0, reply: true, mutate: false,
        lookup: 0x0000, status: 0x0000, tags: 0xffff,
        patches: &[(16, "0000b8410000f8410000403f"), (96, "00005b420000803f0000003f")],
        st: "0000000000000000000000000000000000db04400000000000000080ff3f0000000000000080ff3f000000000000008019c00000000000000080ff3f0000000000000080fe3f0000000000000080fe3f",
    },
    Case {
        name: "direction_overwrites_matrix", point: CameraPoint { node: 23,
            position: [0x3f800000, 0x3f800000, 0x3f800000], direction: [0x3f800000, 0x3f800000, 0x3f800000] },
        scale: [ONE; 3], mode: 0x00000000, matrix: 16, matrix_index: 2,
        outputs: PointOutputs { position: Some(0x50), direction: Some(0x10) },
        depth: 0, reply: true, mutate: false,
        lookup: 0x0000, status: 0x0000, tags: 0xffff,
        patches: &[(16, "0000803f0000803f0000003f"), (80, "0000a8410000f8410000403f")],
        st: "000000000000000000000000000000000080ff3f0000000000000080ff3f0000000000000080ff3f000000000000008019c00000000000000080ff3f0000000000000080fe3f0000000000000080fe3f",
    },
    Case {
        name: "overlapping_outputs", point: CameraPoint { node: 23,
            position: [0x3f800000, 0x3f800000, 0x3f800000], direction: [0x3f800000, 0x3f800000, 0x3f800000] },
        scale: [ONE; 3], mode: 0x00000000, matrix: 17, matrix_index: 2,
        outputs: PointOutputs { position: Some(0x53), direction: Some(0x58) },
        depth: 1, reply: true, mutate: false,
        lookup: 0x3800, status: 0x3800, tags: 0x3fff,
        patches: &[(83, "0000a841000000803f0000803f0000003f")],
        st: "0000000000000080ff3f0000000000000080ff3f0000000000000080ff3f0000000000000080ff3f000000000000008019c00000000000000080ff3f0000000000000080fe3f0000000000000080fe3f",
    },
    Case {
        name: "reloaded_matrix_with_pos_only", point: CameraPoint { node: 23,
            position: [0x3f800000, 0x3f800000, 0x3f800000], direction: [0x3f800000, 0x3f800000, 0x3f800000] },
        scale: [ONE; 3], mode: 0x00000000, matrix: 16, matrix_index: 2,
        outputs: PointOutputs { position: Some(0x50), direction: None },
        depth: 0, reply: true, mutate: true,
        lookup: 0x0000, status: 0x0000, tags: 0xffff,
        patches: &[(28, "0000b040"), (80, "0000d0400000f8410000403f")],
        st: "000000000000000000000000000000000000000000000000000000d001400000000000000080ff3f0000000000000080194000000000000000f8034000000000000000c0fe3f00000000000000c0fe3f",
    },
    Case {
        name: "occupied_stack", point: CameraPoint { node: 23,
            position: [0x3f800000, 0x3f800000, 0x3f800000], direction: [0x3f800000, 0x3f800000, 0x3f800000] },
        scale: [ONE; 3], mode: 0x00000000, matrix: 16, matrix_index: 2,
        outputs: PointOutputs { position: Some(0x50), direction: None },
        depth: 2, reply: true, mutate: false,
        lookup: 0x3000, status: 0x3041, tags: 0xcfff,
        patches: &[(80, "0000a8410000c0ff0000403f")],
        st: "0000000000000080ff3f0000000000000000000000000000000000a803400000000000000080ff3f0000000000000080194000000000000000c0ffff00000000000000c0fe3f00000000000000c0fe3f",
    },
    Case {
        name: "local_shared_output", point: CameraPoint { node: 8,
            position: [0x00000000, 0x3f000000, 0x00000000], direction: [0x00000000, 0x3f800000, 0x00000000] },
        scale: [ONE; 3], mode: 0x00000001, matrix: 16, matrix_index: 2,
        outputs: PointOutputs { position: Some(0x50), direction: Some(0x50) },
        depth: 0, reply: true, mutate: false,
        lookup: 0x0000, status: 0x0000, tags: 0xffff,
        patches: &[(80, "000000000000803f00000000")],
        st: "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    },
];

fn decode_hex(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len() % 2, 0);
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn initial_memory(case: &Case) -> [u8; 112] {
    let mut memory = [0xa5; 112];
    for (slot, word) in memory[case.matrix..case.matrix + 64]
        .chunks_exact_mut(4)
        .zip(MATRICES[case.matrix_index])
    {
        slot.copy_from_slice(&word.to_le_bytes());
    }
    memory
}

fn run_case(case: &Case) -> ([u8; 112], X87Stack, u32) {
    let mut memory = initial_memory(case);
    let mut stack = X87Stack::EMPTY;
    for _ in 0..case.depth {
        stack.fld_m32(ONE);
    }
    let mut mxcsr = 0x1f80;
    let mut calls = 0;
    let result = evaluate_point_1b4f0(
        case.point,
        case.scale,
        case.mode,
        case.outputs,
        &mut memory,
        PointArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
        },
        |node, mode, memory, stack, _| {
            calls += 1;
            assert_eq!(
                (node, mode),
                (case.point.node, case.mode),
                "{} query",
                case.name
            );
            assert_eq!(stack.status, case.lookup, "{} query SW", case.name);
            if case.mutate {
                memory[case.matrix + 12..case.matrix + 16]
                    .copy_from_slice(&0x40b0_0000_u32.to_le_bytes());
            }
            case.reply.then_some(case.matrix as u32)
        },
    );
    assert_eq!(result, Ok(()), "{} result", case.name);
    assert_eq!(calls, u32::from(case.mode != 1), "{} calls", case.name);
    (memory, stack, mxcsr)
}

#[test]
fn point_matches_native_vectors() {
    for case in CASES {
        let mut expected = initial_memory(case);
        for &(offset, hex) in case.patches {
            let bytes = decode_hex(hex);
            expected[offset..offset + bytes.len()].copy_from_slice(&bytes);
        }
        let (memory, stack, mxcsr) = run_case(case);
        assert_eq!(memory, expected, "{} memory", case.name);
        assert_eq!(stack.status, case.status, "{} SW", case.name);
        assert_eq!(stack.tags, case.tags, "{} TW", case.name);
        assert_eq!(
            stack.st.as_flattened(),
            decode_hex(case.st).as_slice(),
            "{} ST",
            case.name
        );
        assert_eq!(mxcsr, 0x1f80, "{} MXCSR", case.name);
    }
}

#[test]
fn a_failed_mesh_update_stops_before_the_first_point_store() {
    let mut memory = [0x5a; 24];
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let result = try_evaluate_point_1b4f0(
        CameraPoint {
            node: 17,
            position: [ONE; 3],
            direction: [0; 3],
        },
        [ONE; 3],
        0,
        PointOutputs {
            position: Some(0),
            direction: Some(12),
        },
        &mut memory,
        PointArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
        },
        |node, selector, _, _, _| {
            assert_eq!((node, selector), (17, 0));
            Err(super::super::evaluation::CameraEvaluationError::Mesh(
                0x8b30u32,
            ))
        },
    );
    assert_eq!(
        result,
        Err(super::super::evaluation::CameraEvaluationError::Mesh(
            0x8b30
        ))
    );
    assert_eq!(memory, [0x5a; 24]);
}

#[test]
fn null_matrix_preserves_the_native_store_order() {
    let point = CameraPoint {
        node: 17,
        position: [0x3f80_0000, 0x4000_0000, 0x4040_0000],
        direction: [0x4040_0000, 0x4000_0000, 0x3f80_0000],
    };
    let scale = [0x4000_0000, 0x4040_0000, 0x4080_0000];
    for (outputs, expected) in [
        (
            PointOutputs {
                position: Some(0),
                direction: Some(12),
            },
            [2.0_f32, 6.0, 12.0],
        ),
        (
            PointOutputs {
                position: Some(0),
                direction: None,
            },
            [2.0_f32, 6.0, 12.0],
        ),
        (
            PointOutputs {
                position: None,
                direction: Some(0),
            },
            [0.0_f32; 3],
        ),
    ] {
        let mut memory = [0xa5; 24];
        let mut stack = X87Stack::EMPTY;
        let mut mxcsr = 0x1f80;
        let result = evaluate_point_1b4f0(
            point,
            scale,
            0,
            outputs,
            &mut memory,
            PointArithmetic {
                stack: &mut stack,
                mxcsr: &mut mxcsr,
            },
            |node, mode, _, _, _| {
                assert_eq!((node, mode), (17, 0));
                None
            },
        );
        assert_eq!(result, Err(PointError::NullMatrix));
        let mut expected_memory = [0xa5; 24];
        if outputs.position.is_some() {
            for (slot, value) in expected_memory[..12].chunks_exact_mut(4).zip(expected) {
                slot.copy_from_slice(&value.to_bits().to_le_bytes());
            }
        }
        assert_eq!(memory, expected_memory);
    }
}

#[test]
fn local_output_order_and_checked_offsets() {
    let point = CameraPoint {
        node: 0,
        position: [ONE; 3],
        direction: [0x4000_0000; 3],
    };
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut memory = [0xa5; 16];
    let result = evaluate_point_1b4f0(
        point,
        [ONE; 3],
        1,
        PointOutputs {
            position: Some(0),
            direction: Some(0),
        },
        &mut memory,
        PointArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
        },
        |_, _, _, _, _| panic!("local mode must not query the mesh"),
    );
    assert_eq!(result, Ok(()));
    for slot in memory[..12].chunks_exact(4) {
        assert_eq!(slot, &0x4000_0000_u32.to_le_bytes());
    }
    assert_eq!(&memory[12..], &[0xa5; 4]);

    let mut short = [0xa5; 10];
    let result = evaluate_point_1b4f0(
        point,
        [ONE; 3],
        1,
        PointOutputs {
            position: Some(4),
            direction: None,
        },
        &mut short,
        PointArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
        },
        |_, _, _, _, _| panic!("local mode must not query the mesh"),
    );
    assert_eq!(result, Err(PointError::MemoryRange { offset: 8, size: 4 }));
    assert_eq!(&short[..4], &[0xa5; 4]);
    assert_eq!(&short[4..8], &ONE.to_le_bytes());
    assert_eq!(&short[8..], &[0xa5; 2]);
    assert_eq!(
        checked_range(&short, u32::MAX, 4),
        Err(PointError::MemoryRange {
            offset: u32::MAX,
            size: 4
        })
    );
}

#[test]
fn transformed_direction_preserves_each_native_store_before_a_fault() {
    let point = CameraPoint {
        node: 17,
        position: [0; 3],
        direction: [ONE, 0x4000_0000, 0x4040_0000],
    };
    let mut memory = [0xa5; 78];
    for (slot, word) in memory[..64].chunks_exact_mut(4).zip(MATRICES[2]) {
        slot.copy_from_slice(&word.to_le_bytes());
    }
    let original_matrix = memory[..64].to_vec();
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let result = evaluate_point_1b4f0(
        point,
        [ONE; 3],
        0,
        PointOutputs {
            position: None,
            direction: Some(68),
        },
        &mut memory,
        PointArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
        },
        |node, mode, _, _, _| {
            assert_eq!((node, mode), (17, 0));
            Some(0)
        },
    );
    assert_eq!(
        result,
        Err(PointError::MemoryRange {
            offset: 76,
            size: 4
        })
    );
    assert_eq!(&memory[..64], original_matrix);
    assert_eq!(&memory[64..68], &[0xa5; 4]);
    assert_eq!(&memory[68..72], &ONE.to_le_bytes());
    assert_eq!(&memory[72..76], &0x4000_0000_u32.to_le_bytes());
    assert_eq!(&memory[76..], &[0xa5; 2]);
}
