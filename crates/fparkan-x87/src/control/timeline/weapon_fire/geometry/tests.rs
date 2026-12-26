use super::launch_basis_2b0f0;
use crate::X87Stack;

#[derive(Clone, Copy, Debug)]
struct Input {
    direction: [u32; 3],
    reference: [u32; 3],
    translation: [u32; 3],
    mxcsr: u32,
    mode: u32,
}

struct NativeCase {
    name: &'static str,
    input: Input,
    matrix: [u32; 16],
    status: u16,
    tags: u16,
    st_hex: &'static str,
    mxcsr: u32,
    cell: u32,
}

// Native Control.dll and Ngi32.dll results, including the x87 register image.
#[rustfmt::skip]
const NATIVE: &[NativeCase] = &[
    NativeCase {
        name: "axis_x",
        input: Input {
            direction: [0x3f800000, 0x00000000, 0x00000000],
            reference: [0x00000000, 0x00000000, 0x3f800000],
            translation: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x00000000, 0x3f800000, 0x80000000, 0x00000000,
            0xbf7ff800, 0x00000000, 0x00000000, 0x3e4cccce,
            0x00000000, 0x00000000, 0x3f7ff800, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0000, tags: 0xffff,
        st_hex: "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000f8fffebf0000000000000080ff3f0000000000000080ff3f",
        mxcsr: 0x00001f80, cell: 0x3f7ff800,
    },
    NativeCase {
        name: "general",
        input: Input {
            direction: [0x3f800000, 0x40000000, 0x40400000],
            reference: [0x40800000, 0xc0a00000, 0x40c00000],
            translation: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00001f80, mode: 2,
        },
        matrix: [
            0x3f622d80, 0x3f800000, 0x3fb84b00, 0x00000000,
            0x3e490c00, 0x40000000, 0xc044dbc0, 0x3e4cccce,
            0xbed9cd00, 0x40400000, 0x3fc90c00, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3020, tags: 0x0fff,
        st_hex: "000000000000009000c000000000000000c0ff3f0000000000000000000000000000000000000000000000000000000000000000000000000cc9fc3f0000000000000080ff3f0000000000000080ff3f",
        mxcsr: 0x00001f80, cell: 0x41f48098,
    },
    NativeCase {
        name: "parallel_x",
        input: Input {
            direction: [0x3f800000, 0x00000000, 0x00000000],
            reference: [0x40000000, 0x00000000, 0x00000000],
            translation: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00001f80, mode: 1,
        },
        matrix: [
            0x00000000, 0x3f800000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x3e4cccce,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3800, tags: 0x3fff,
        st_hex: "00000000000000c0ff3f00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ff3f0000000000000080ff3f",
        mxcsr: 0x00001f80, cell: 0x20ca6200,
    },
    NativeCase {
        name: "parallel_y",
        input: Input {
            direction: [0x00000000, 0x3f800000, 0x00000000],
            reference: [0x00000000, 0x40000000, 0x00000000],
            translation: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x3f800000, 0x00000000, 0x3e4cccce,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0000, tags: 0xffff,
        st_hex: "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ff3f",
        mxcsr: 0x00001f80, cell: 0x20ca6200,
    },
    NativeCase {
        name: "parallel_z",
        input: Input {
            direction: [0x00000000, 0x00000000, 0x3f800000],
            reference: [0x00000000, 0x00000000, 0x3f800000],
            translation: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00001f80, mode: 2,
        },
        matrix: [
            0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x3e4cccce,
            0x00000000, 0x3f800000, 0x00000000, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3020, tags: 0x0fff,
        st_hex: "000000000000009000c000000000000000c0ff3f00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ff3f",
        mxcsr: 0x00001f80, cell: 0x20ca6200,
    },
    NativeCase {
        name: "parallel_xy",
        input: Input {
            direction: [0x3f800000, 0x40000000, 0x00000000],
            reference: [0x40000000, 0x40800000, 0x00000000],
            translation: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x00000000, 0x3f800000, 0x00000000, 0x00000000,
            0x00000000, 0x40000000, 0x00000000, 0x3e4cccce,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0000, tags: 0xffff,
        st_hex: "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ff3f0000000000000080ff3f",
        mxcsr: 0x00001f80, cell: 0x20ca6200,
    },
    NativeCase {
        name: "parallel_xyz",
        input: Input {
            direction: [0x3f800000, 0x40000000, 0x40400000],
            reference: [0x3f800000, 0x40000000, 0x40400000],
            translation: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00009f80, mode: 1,
        },
        matrix: [
            0x00000000, 0x3f800000, 0x00000000, 0x00000000,
            0x00000000, 0x40000000, 0x00000000, 0x3e4cccce,
            0x00000000, 0x40400000, 0x00000000, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3800, tags: 0x3fff,
        st_hex: "00000000000000c0ff3f00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ff3f0000000000000080ff3f",
        mxcsr: 0x00009f80, cell: 0x20ca6200,
    },
    NativeCase {
        name: "zero_direction",
        input: Input {
            direction: [0x80000000, 0x00000000, 0x80000000],
            reference: [0x00000000, 0x00000000, 0x3f800000],
            translation: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x00000000, 0x80000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x3e4cccce,
            0x80000000, 0x80000000, 0x00000000, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0000, tags: 0xffff,
        st_hex: "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080000000000000000000800000000000000080ff3f",
        mxcsr: 0x00001f80, cell: 0x20ca6200,
    },
    NativeCase {
        name: "nan_reference",
        input: Input {
            direction: [0x3f800000, 0x40000000, 0x40400000],
            reference: [0x7fc12345, 0x3f800000, 0x3f800000],
            translation: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00001f80, mode: 2,
        },
        matrix: [
            0xde21e800, 0x3f800000, 0x7fc12345, 0x00000000,
            0x7fc12345, 0x40000000, 0x7fc12345, 0x3e4cccce,
            0x7fc12345, 0x40400000, 0x7fc12345, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3020, tags: 0x0fff,
        st_hex: "000000000000009000c000000000000000c0ff3f00000000000000000000000000000000000000000000000000000000000000000000004523c1ff7f0000000000000080ff3f0000000000000080ff3f",
        mxcsr: 0x00001f81, cell: 0x20ca6200,
    },
    NativeCase {
        name: "snan_translation",
        input: Input {
            direction: [0x3f800000, 0x00000000, 0x00000000],
            reference: [0x00000000, 0x00000000, 0x3f800000],
            translation: [0x7fa12345, 0x80000000, 0x00000000],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x00000000, 0x3f800000, 0x80000000, 0x7fe12345,
            0xbf7ff800, 0x00000000, 0x00000000, 0x80000000,
            0x00000000, 0x00000000, 0x3f7ff800, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0001, tags: 0xffff,
        st_hex: "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000f8fffebf0000000000000080ff3f00000000000000000000",
        mxcsr: 0x00001f80, cell: 0x3f7ff800,
    },
    NativeCase {
        name: "raw_fallback_translation",
        input: Input {
            direction: [0x3f800000, 0x00000000, 0x00000000],
            reference: [0x40000000, 0x00000000, 0x00000000],
            translation: [0x7fa12345, 0x80000000, 0x00000000],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x00000000, 0x3f800000, 0x00000000, 0x7fe12345,
            0x00000000, 0x00000000, 0x00000000, 0x80000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0001, tags: 0xffff,
        st_hex: "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ff3f00000000000000000000",
        mxcsr: 0x00001f80, cell: 0x20ca6200,
    },
    NativeCase {
        name: "tiny",
        input: Input {
            direction: [0x00000001, 0x007fffff, 0x00800000],
            reference: [0x3f800000, 0xbf800000, 0x40000000],
            translation: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00009f80, mode: 1,
        },
        matrix: [
            0x1ff2dbff, 0x00000001, 0x00000000, 0x00000000,
            0x1f21e7fd, 0x007fffff, 0x80000000, 0x3e4cccce,
            0x9f21e800, 0x00800000, 0x00000000, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3832, tags: 0x3fff,
        st_hex: "00000000000000c0ff3f000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000fde7a1293f00000000000000806a3f0000000000000080ff3f",
        mxcsr: 0x00009fb2, cell: 0x20ca6200,
    },
    NativeCase {
        name: "infinite",
        input: Input {
            direction: [0x7f800000, 0x3f800000, 0x00000000],
            reference: [0x00000000, 0x3f800000, 0x00000000],
            translation: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x00000000, 0x7f800000, 0xffc00000, 0x00000000,
            0xffc00000, 0x3f800000, 0x7f800000, 0x3e4cccce,
            0x7f800000, 0x00000000, 0xffc00000, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0001, tags: 0xffff,
        st_hex: "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000c0ffff0000000000000080ff7f0000000000000080ff3f",
        mxcsr: 0x00001f81, cell: 0x20ca6200,
    },
    NativeCase {
        name: "signed_zero",
        input: Input {
            direction: [0x80000000, 0x3f800000, 0x80000000],
            reference: [0x00000000, 0x3f800000, 0x00000000],
            translation: [0x80000000, 0x00000000, 0x80000000],
            mxcsr: 0x00001fa0, mode: 2,
        },
        matrix: [
            0x00000000, 0x80000000, 0x00000000, 0x80000000,
            0x00000000, 0x3f800000, 0x00000000, 0x00000000,
            0x80000000, 0x80000000, 0x00000000, 0x80000000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3020, tags: 0x0fff,
        st_hex: "000000000000009000c000000000000000c0ff3f000000000000000000000000000000000000000000000000000000000000000000000000000000800000000000000000008000000000000000000080",
        mxcsr: 0x00001fa0, cell: 0x20ca6200,
    },
];

fn initial_stack(mode: u32) -> X87Stack {
    let mut stack = X87Stack::EMPTY;
    if mode >= 1 {
        stack.fld_m32(0x3fc0_0000);
    }
    if mode >= 2 {
        stack.fld_m32(0xc010_0000);
        stack.status |= 0x0020;
    }
    stack
}

fn evaluate(input: Input) -> ([u32; 16], X87Stack, u32, u32) {
    let mut stack = initial_stack(input.mode);
    let mut mxcsr = input.mxcsr;
    let mut cell = 0xdead_beef;
    let matrix = launch_basis_2b0f0(
        &mut stack,
        input.direction,
        input.reference,
        input.translation,
        &mut mxcsr,
        &mut cell,
    );
    (matrix, stack, mxcsr, cell)
}

#[test]
fn native_matrix_and_machine_state() {
    for case in NATIVE {
        let (matrix, stack, mxcsr, cell) = evaluate(case.input);
        assert_eq!(matrix, case.matrix, "{} matrix", case.name);
        assert_eq!(stack.status, case.status, "{} SW", case.name);
        assert_eq!(stack.tags, case.tags, "{} TW", case.name);
        assert_eq!(
            crate::oracle::hex(&stack.st.concat()),
            case.st_hex,
            "{} ST",
            case.name
        );
        assert_eq!(mxcsr, case.mxcsr, "{} MXCSR", case.name);
        assert_eq!(cell, case.cell, "{} normalization cell", case.name);
    }
}

const REQUEST: usize = 44;
const RESULT: usize = 160;

fn packet(input: Input) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(REQUEST + RESULT);
    for word in input
        .direction
        .into_iter()
        .chain(input.reference)
        .chain(input.translation)
        .chain([input.mxcsr, input.mode])
    {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.resize(REQUEST + RESULT, 0xa5);
    bytes
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESULT);
    let words: [u32; 11] =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap()));
    let input = Input {
        direction: words[..3].try_into().unwrap(),
        reference: words[3..6].try_into().unwrap(),
        translation: words[6..9].try_into().unwrap(),
        mxcsr: words[9],
        mode: words[10],
    };
    let (matrix, stack, mxcsr, cell) = evaluate(input);
    let mut result = Vec::with_capacity(RESULT);
    for word in matrix
        .into_iter()
        .chain([u32::from(stack.status), u32::from(stack.tags)])
    {
        result.extend_from_slice(&word.to_le_bytes());
    }
    result.extend_from_slice(&stack.st.concat());
    result.extend_from_slice(&mxcsr.to_le_bytes());
    result.extend_from_slice(&cell.to_le_bytes());
    bytes[REQUEST..].copy_from_slice(&result);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    use std::{path::Path, process::Command};
    let exe = std::env::var_os("FPARKAN_CONTROL_WEAPON_FIRE_GEOMETRY_ORACLE").unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/control-weapon-fire-geometry/control-weapon-fire-geometry.exe")
            .into_os_string()
    });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root).arg("--stdio");
    crate::oracle::standalone_results(command, REQUEST, RESULT, inputs)
}

#[test]
#[ignore = "requires the x86 control-weapon-fire-geometry.exe and GOG DLLs"]
fn branch_vectors_match_original() {
    let inputs: Vec<_> = NATIVE.iter().map(|case| packet(case.input)).collect();
    let results = original(&inputs);
    for ((case, input), (_, expected)) in NATIVE.iter().zip(inputs).zip(results) {
        let mut actual = input;
        run_packet(&mut actual);
        assert_eq!(actual, expected, "{} packet", case.name);
    }
}

#[test]
#[ignore = "requires the x86 control-weapon-fire-geometry.exe and GOG DLLs"]
fn generated_inputs_match_original() {
    use crate::property;
    use proptest::prelude::*;
    const SPECIAL: [u32; 16] = [
        0,
        0x8000_0000,
        1,
        0x8000_0001,
        0x007f_ffff,
        0x0080_0000,
        0x3f00_0000,
        0x3f80_0000,
        0xbf80_0000,
        0x4000_0000,
        0x7f7f_ffff,
        0xff7f_ffff,
        0x7f80_0000,
        0xff80_0000,
        0x7fc1_2345,
        0xffa5_4321,
    ];
    let word = || {
        prop_oneof![
            3 => any::<u32>(),
            4 => proptest::sample::select(SPECIAL.to_vec()),
            4 => (any::<u32>(), 120_u32..=134).prop_map(|(bits, exponent)|
                (bits & 0x807f_ffff) | (exponent << 23)),
        ]
    };
    let vector = || {
        prop_oneof![
            4 => proptest::array::uniform3(word()),
            2 => (word(), word(), proptest::sample::select(vec![0, 0x8000_0000]))
                .prop_map(|(x, y, z)| [x, y, z]),
            2 => proptest::sample::select(NATIVE.iter().map(|c| c.input.direction).collect::<Vec<_>>()),
        ]
    };
    let reference = prop_oneof![
        4 => vector(),
        2 => proptest::sample::select(vec![[0, 0, 0x3f80_0000]]),
        2 => proptest::sample::select(NATIVE.iter().map(|c| c.input.reference).collect::<Vec<_>>()),
    ];
    property::compare(
        "Control.dll RVA 0x2b0f0",
        property::seed(0x2b0f0),
        1024,
        (
            vector(),
            reference,
            vector(),
            proptest::sample::select(vec![0x1f80, 0x1fa0, 0x9f80, 0x9fa0]),
            0_u32..3,
        ),
        |(direction, reference, translation, mxcsr, mode)| {
            packet(Input {
                direction,
                reference,
                translation,
                mxcsr,
                mode,
            })
        },
        original,
        run_packet,
    );
}
