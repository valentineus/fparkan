use super::{cross_4350, effect_basis_4070, matrix_42d0};
use crate::X87Stack;

#[derive(Clone, Copy, Debug)]
struct Input {
    axis: [u32; 3],
    aim: [u32; 3],
    position: [u32; 3],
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

// Raw results from the unmodified GOG Control.dll and Ngi32.dll. The first
// case uses the r_h_01.cpt Smoke_X/Y/Z source data at unit scale.
#[rustfmt::skip]
const NATIVE: &[NativeCase] = &[
    NativeCase {
        name: "cpt_smoke",
        input: Input {
            axis: [0x3f800000, 0x00000000, 0x00000000],
            aim: [0x00000000, 0x00000000, 0x3f800000],
            position: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x3f800000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x3f7ff800, 0x00000000, 0x3e4cccce,
            0x00000000, 0x00000000, 0x3f7ff800, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0000, tags: 0xffff,
        st_hex: "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ff3f",
        mxcsr: 0x00001f80, cell: 0x3f7ff800,
    },
    NativeCase {
        name: "parallel_resource_shaped",
        input: Input {
            axis: [0x3f800000, 0x00000000, 0x00000000],
            aim: [0x40000000, 0x00000000, 0x00000000],
            position: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00001f80, mode: 1,
        },
        matrix: [
            0x3f800000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x3e4cccce,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3800, tags: 0x3fff,
        st_hex: "00000000000000c0ff3f0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ff3f",
        mxcsr: 0x00001f80, cell: 0x20ca6200,
    },
    NativeCase {
        name: "zero_cross_all_high_s",
        input: Input {
            axis: [0x3f800000, 0x3f800000, 0x3f800000],
            aim: [0x40000000, 0x40000000, 0x40000000],
            position: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00001f80, mode: 2,
        },
        matrix: [
            0x3f800000, 0x00000000, 0x00000000, 0x00000000,
            0x3f800000, 0x00000000, 0x00000000, 0x3e4cccce,
            0x3f800000, 0x00000000, 0x00000000, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3020, tags: 0x0fff,
        st_hex: "000000000000009000c000000000000000c0ff3f00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ff3f",
        mxcsr: 0x00001f80, cell: 0x20ca6200,
    },
    NativeCase {
        name: "positive_length_qnan_axis",
        input: Input {
            axis: [0x3f800000, 0x3f800000, 0x3f800000],
            aim: [0x7fc12345, 0x3f800000, 0x3f800000],
            position: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x3f800000, 0x00000000, 0x7fc12345, 0x00000000,
            0x3f800000, 0x7fc12345, 0x7fc12345, 0x3e4cccce,
            0x3f800000, 0x7fc12345, 0x7fc12345, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0000, tags: 0xffff,
        st_hex: "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ff3f",
        mxcsr: 0x00001f81, cell: 0x20ca6200,
    },
    NativeCase {
        name: "fallback_normalize",
        input: Input {
            axis: [0x3f800000, 0x3f800000, 0x3f800000],
            aim: [0x7f7fffff, 0x00000000, 0x00000000],
            position: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00001f80, mode: 2,
        },
        matrix: [
            0x3f800000, 0xbf350000, 0xbf350000, 0x00000000,
            0x3f800000, 0x3f350000, 0xbf350000, 0x3e4cccce,
            0x3f800000, 0x00000000, 0x3fb50000, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3021, tags: 0x0fff,
        st_hex: "000000000000009000c000000000000000c0ff3f0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000b5febf00000000000000b5ff3f",
        mxcsr: 0x00001fa9, cell: 0xffc00000,
    },
    NativeCase {
        name: "fallback_z_zero",
        input: Input {
            axis: [0x3f800000, 0x3f800000, 0x80000000],
            aim: [0x00000000, 0x00000000, 0x7f7fffff],
            position: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x3f800000, 0xbf800000, 0x00000000, 0x00000000,
            0x3f800000, 0x3f800000, 0x00000000, 0x3e4cccce,
            0x80000000, 0x00000000, 0x40000000, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x4001, tags: 0xffff,
        st_hex: "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ffbf00000000000000800040",
        mxcsr: 0x00001fa9, cell: 0xffc00000,
    },
    NativeCase {
        name: "fallback_x_zero",
        input: Input {
            axis: [0x80000000, 0x3f800000, 0x3f800000],
            aim: [0x7f7fffff, 0x00000000, 0x00000000],
            position: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x80000000, 0x3f800000, 0x00000000, 0x00000000,
            0x3f800000, 0x00000000, 0x3f800000, 0x3e4cccce,
            0x3f800000, 0x00000000, 0xbf800000, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x4001, tags: 0xffff,
        st_hex: "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ff3f0000000000000080ffbf",
        mxcsr: 0x00001fa9, cell: 0xffc00000,
    },
    NativeCase {
        name: "fallback_y_zero",
        input: Input {
            axis: [0x3f800000, 0x80000000, 0x3f800000],
            aim: [0x00000000, 0x7f7fffff, 0x00000000],
            position: [0x7fa12345, 0x80000000, 0x00000000],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x3f800000, 0x00000000, 0xbf800000, 0x7fa12345,
            0x80000000, 0x3f800000, 0x00000000, 0x80000000,
            0x3f800000, 0x00000000, 0x3f800000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0001, tags: 0xffff,
        st_hex: "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000800000000000000080ff3f",
        mxcsr: 0x00001fa9, cell: 0xffc00000,
    },
    NativeCase {
        name: "old_app_pair_collinear",
        input: Input {
            axis: [0x40000000, 0x00000000, 0x00000000],
            aim: [0x40800000, 0x00000000, 0x00000000],
            position: [0x00000000, 0x00000000, 0x00000000],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x40000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0000, tags: 0xffff,
        st_hex: "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        mxcsr: 0x00001f80, cell: 0x20ca6200,
    },
    NativeCase {
        name: "zero_axis",
        input: Input {
            axis: [0x00000000, 0x00000000, 0x00000000],
            aim: [0x00000000, 0x00000000, 0x00000000],
            position: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x3e4cccce,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0000, tags: 0xffff,
        st_hex: "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ff3f",
        mxcsr: 0x00001f80, cell: 0x20ca6200,
    },
    NativeCase {
        name: "fallback_x_positive",
        input: Input {
            axis: [0x00000000, 0x3f800000, 0x3f800000],
            aim: [0x7f7fffff, 0x00000000, 0x00000000],
            position: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00001f80, mode: 1,
        },
        matrix: [
            0x00000000, 0x3f800000, 0x00000000, 0x00000000,
            0x3f800000, 0x00000000, 0x3f800000, 0x3e4cccce,
            0x3f800000, 0x00000000, 0xbf800000, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x7801, tags: 0x3fff,
        st_hex: "00000000000000c0ff3f00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ff3f0000000000000080ffbf",
        mxcsr: 0x00001fa9, cell: 0xffc00000,
    },
    NativeCase {
        name: "fallback_y_positive",
        input: Input {
            axis: [0x3f800000, 0x00000000, 0x3f800000],
            aim: [0x00000000, 0x7f7fffff, 0x00000000],
            position: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00001f80, mode: 2,
        },
        matrix: [
            0x3f800000, 0x00000000, 0xbf800000, 0x00000000,
            0x00000000, 0x3f800000, 0x00000000, 0x3e4cccce,
            0x3f800000, 0x00000000, 0x3f800000, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3021, tags: 0x0fff,
        st_hex: "000000000000009000c000000000000000c0ff3f00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ff3f",
        mxcsr: 0x00001fa9, cell: 0xffc00000,
    },
    NativeCase {
        name: "fallback_perp_negative_z",
        input: Input {
            axis: [0x3f800000, 0xbf800000, 0xbf800000],
            aim: [0x7f7fffff, 0x7f7fffff, 0x00000000],
            position: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x3f800000, 0x3f350000, 0x3f350000, 0x00000000,
            0xbf800000, 0x3f350000, 0xbf350000, 0x3e4cccce,
            0xbf800000, 0x00000000, 0x3fb50000, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0129, tags: 0xffff,
        st_hex: "00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000b5febf00000000000000b5ff3f",
        mxcsr: 0x00001fa9, cell: 0xffc00000,
    },
    NativeCase {
        name: "floor_below",
        input: Input {
            axis: [0x3f800000, 0x00000000, 0x00000000],
            aim: [0x00000000, 0x00000000, 0x207fffff],
            position: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x3f800000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x3f21e7ff, 0x00000000, 0x3e4cccce,
            0x00000000, 0x00000000, 0x3f21e7ff, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0000, tags: 0xffff,
        st_hex: "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ff3f",
        mxcsr: 0x00001fa0, cell: 0x20ca6200,
    },
    NativeCase {
        name: "floor_above",
        input: Input {
            axis: [0x3f800000, 0x00000000, 0x00000000],
            aim: [0x00000000, 0x00000000, 0x21000000],
            position: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00001f80, mode: 1,
        },
        matrix: [
            0x3f800000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x3f7ff800, 0x00000000, 0x3e4cccce,
            0x00000000, 0x00000000, 0x3f7ff800, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3800, tags: 0x3fff,
        st_hex: "00000000000000c0ff3f0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ff3f",
        mxcsr: 0x00001f80, cell: 0x20fff800,
    },
    NativeCase {
        name: "denormal_ftz",
        input: Input {
            axis: [0x3f800000, 0x00000000, 0x00000000],
            aim: [0x00000000, 0x00000000, 0x00000001],
            position: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00009f80, mode: 2,
        },
        matrix: [
            0x3f800000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x13a1e800, 0x00000000, 0x3e4cccce,
            0x00000000, 0x00000000, 0x13a1e800, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3022, tags: 0x0fff,
        st_hex: "000000000000009000c000000000000000c0ff3f00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ff3f",
        mxcsr: 0x00009fb2, cell: 0x20ca6200,
    },
    NativeCase {
        name: "snan_axis",
        input: Input {
            axis: [0x7fa12345, 0x3f800000, 0x00000000],
            aim: [0x00000000, 0x00000000, 0x00000000],
            position: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x7fe12345, 0x00000000, 0x7fe12345, 0x00000000,
            0x3f800000, 0x7fe12345, 0x7fe12345, 0x3e4cccce,
            0x00000000, 0x7fe12345, 0x7fe12345, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0001, tags: 0xffff,
        st_hex: "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ff3f",
        mxcsr: 0x00001f81, cell: 0x20ca6200,
    },
    NativeCase {
        name: "nan_axis_y",
        input: Input {
            axis: [0x3f800000, 0x7fc54321, 0x3f800000],
            aim: [0x00000000, 0x00000000, 0x00000000],
            position: [0x00000000, 0x3e4cccce, 0x3f800000],
            mxcsr: 0x00001f80, mode: 1,
        },
        matrix: [
            0x3f800000, 0x7fc54321, 0x7fc54321, 0x00000000,
            0x7fc54321, 0x00000000, 0x7fc54321, 0x3e4cccce,
            0x3f800000, 0x7fc54321, 0x7fc54321, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3800, tags: 0x3fff,
        st_hex: "00000000000000c0ff3f0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000002143c5ff7f00000000002143c5ff7f0000000000000080ff3f",
        mxcsr: 0x00001f81, cell: 0x20ca6200,
    },
    NativeCase {
        name: "positive_length_snan_position",
        input: Input {
            axis: [0x3f800000, 0x00000000, 0x00000000],
            aim: [0x00000000, 0x00000000, 0x3f800000],
            position: [0x7fa12345, 0x80000000, 0xffc54321],
            mxcsr: 0x00001fa0, mode: 2,
        },
        matrix: [
            0x3f800000, 0x00000000, 0x00000000, 0x7fe12345,
            0x00000000, 0x3f7ff800, 0x00000000, 0x80000000,
            0x00000000, 0x00000000, 0x3f7ff800, 0xffc54321,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3021, tags: 0x0fff,
        st_hex: "000000000000009000c000000000000000c0ff3f000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000002143c5ffff",
        mxcsr: 0x00001fa0, cell: 0x3f7ff800,
    },
    NativeCase {
        name: "fallback_raw_snan_position",
        input: Input {
            axis: [0x3f800000, 0x3f800000, 0x3f800000],
            aim: [0x7f7fffff, 0x00000000, 0x00000000],
            position: [0x7fa12345, 0x80000000, 0xffc54321],
            mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x3f800000, 0xbf350000, 0xbf350000, 0x7fa12345,
            0x3f800000, 0x3f350000, 0xbf350000, 0x80000000,
            0x3f800000, 0x00000000, 0x3fb50000, 0xffc54321,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0001, tags: 0xffff,
        st_hex: "00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000b5febf00000000000000b5ff3f",
        mxcsr: 0x00001fa9, cell: 0xffc00000,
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
    let matrix = effect_basis_4070(
        &mut stack,
        input.axis,
        input.aim,
        input.position,
        &mut mxcsr,
        &mut cell,
    );
    (matrix, stack, mxcsr, cell)
}

#[test]
fn native_matrix_and_machine_state() {
    assert_eq!(NATIVE.len(), 20);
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

#[test]
fn resource_and_parallel_cross_witnesses() {
    let (resource, _, _, _) = evaluate(NATIVE[0].input);
    // The previous square-root path produced 0x3f800000 in these slots.
    assert_eq!([resource[5], resource[10]], [0x3f7f_f800; 2]);
    let (parallel, _, _, cell) = evaluate(NATIVE[1].input);
    assert_eq!([parallel[1], parallel[5], parallel[9]], [0; 3]);
    assert_eq!(cell, 0x20ca_6200);
    let (x_fallback, _, _, _) = evaluate(NATIVE[6].input);
    let (y_fallback, _, _, _) = evaluate(NATIVE[7].input);
    assert_eq!(
        [x_fallback[1], x_fallback[5], x_fallback[9]],
        [0x3f80_0000, 0, 0]
    );
    assert_eq!(
        [y_fallback[1], y_fallback[5], y_fallback[9]],
        [0, 0x3f80_0000, 0]
    );
    let (positive, _, _, _) = evaluate(NATIVE[18].input);
    let (raw, _, _, _) = evaluate(NATIVE[19].input);
    assert_eq!(positive[3], 0x7fe1_2345);
    assert_eq!(raw[3], 0x7fa1_2345);
}

const REQUEST: usize = 44;
const RESULT: usize = 160;

fn packet(input: Input) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(REQUEST + RESULT);
    for word in input
        .axis
        .into_iter()
        .chain(input.aim)
        .chain(input.position)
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
        axis: words[..3].try_into().unwrap(),
        aim: words[3..6].try_into().unwrap(),
        position: words[6..9].try_into().unwrap(),
        mxcsr: words[9],
        mode: words[10],
    };
    let (matrix, stack, mxcsr, cell) = evaluate(input);
    write_result(bytes, REQUEST, matrix, stack, mxcsr, cell);
    0
}

fn write_result(
    bytes: &mut [u8],
    request: usize,
    matrix: [u32; 16],
    stack: X87Stack,
    mxcsr: u32,
    cell: u32,
) {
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
    bytes[request..].copy_from_slice(&result);
}

fn run_cross_packet(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESULT);
    let words: [u32; 11] =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap()));
    let mut stack = initial_stack(words[10]);
    let cross = cross_4350(
        &mut stack,
        words[..3].try_into().unwrap(),
        words[3..6].try_into().unwrap(),
    );
    let mut output = std::array::from_fn(|i| 0xa51c_0004 + i as u32);
    output[..3].copy_from_slice(&cross);
    write_result(bytes, REQUEST, output, stack, words[9], 0);
    0
}

const MATRIX_REQUEST: usize = 72;

fn matrix_packet(words: [u32; 16], mxcsr: u32, mode: u32) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(MATRIX_REQUEST + RESULT);
    for word in words.into_iter().chain([mxcsr, mode]) {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.resize(MATRIX_REQUEST + RESULT, 0xa5);
    bytes
}

fn run_matrix_packet(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), MATRIX_REQUEST + RESULT);
    let words: [u32; 18] =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap()));
    let axis = [words[0], words[4], words[8]];
    let u = [words[1], words[5], words[9]];
    let cross = [words[2], words[6], words[10]];
    let position = [words[3], words[7], words[11]];
    let matrix = matrix_42d0(axis, u, cross, position, words[12..16].try_into().unwrap());
    write_result(
        bytes,
        MATRIX_REQUEST,
        matrix,
        initial_stack(words[17]),
        words[16],
        0,
    );
    0
}

fn original_packets(inputs: &[Vec<u8>], operation: &str, request: usize) -> Vec<(u32, Vec<u8>)> {
    use std::path::Path;
    use std::process::Command;

    let exe = std::env::var_os("FPARKAN_CONTROL_EFFECT_COMPANION_ORACLE").unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/control-effect-companion.exe")
            .into_os_string()
    });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root).arg(operation);
    crate::oracle::standalone_results(command, request, RESULT, inputs)
}

#[test]
#[ignore = "requires the 32-bit control-effect-companion.exe and GOG Control.dll/Ngi32.dll"]
fn branch_vectors_match_original() {
    let inputs: Vec<_> = NATIVE.iter().map(|case| packet(case.input)).collect();
    let results = original_packets(&inputs, "--stdio", REQUEST);
    for (case, (input, (_, expected))) in NATIVE.iter().zip(inputs.iter().zip(results)) {
        let mut actual = input.clone();
        run_packet(&mut actual);
        assert_eq!(actual, expected, "{} packet", case.name);
    }
}

#[test]
#[ignore = "requires the 32-bit control-effect-companion.exe and GOG Control.dll/Ngi32.dll"]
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
            2 => proptest::sample::select(NATIVE.iter().map(|c| c.input.axis).collect::<Vec<_>>()),
        ]
    };
    property::compare(
        "Control.dll RVA 0x4070",
        property::seed(0x4070),
        1024,
        (
            vector(),
            vector(),
            vector(),
            proptest::sample::select(vec![0x1f80, 0x1fa0, 0x9f80, 0x9fa0]),
            0_u32..3,
        ),
        |(axis, aim, position, mxcsr, mode)| {
            packet(Input {
                axis,
                aim,
                position,
                mxcsr,
                mode,
            })
        },
        |inputs| original_packets(inputs, "--stdio", REQUEST),
        run_packet,
    );
}

#[test]
#[ignore = "requires the 32-bit control-effect-companion.exe and GOG Control.dll/Ngi32.dll"]
fn cross_generated_matches_original() {
    use crate::property;
    use proptest::prelude::*;

    let word = || {
        prop_oneof![
            5 => any::<u32>(),
            4 => proptest::sample::select(vec![
                0, 0x8000_0000, 1, 0x8000_0001, 0x3f80_0000, 0xbf80_0000,
                0x7f80_0000, 0xff80_0000, 0x7fc1_2345, 0xffa5_4321,
            ]),
            3 => (any::<u32>(), 120_u32..=134).prop_map(|(bits, exponent)|
                (bits & 0x807f_ffff) | (exponent << 23)),
        ]
    };
    property::compare(
        "Control.dll RVA 0x4350",
        property::seed(0x4350),
        1024,
        (
            proptest::array::uniform3(word()),
            proptest::array::uniform3(word()),
            0_u32..3,
        ),
        |(axis, u, mode)| {
            packet(Input {
                axis,
                aim: u,
                position: [0; 3],
                mxcsr: 0x1f80,
                mode,
            })
        },
        |inputs| original_packets(inputs, "--cross", REQUEST),
        run_cross_packet,
    );
}

#[test]
#[ignore = "requires the 32-bit control-effect-companion.exe and GOG Control.dll/Ngi32.dll"]
fn matrix_generated_matches_original() {
    use crate::property;
    use proptest::prelude::*;

    property::compare(
        "Control.dll RVA 0x42d0",
        property::seed(0x42d0),
        1024,
        (proptest::array::uniform16(any::<u32>()), 0_u32..3),
        |(words, mode)| matrix_packet(words, 0x1f80, mode),
        |inputs| original_packets(inputs, "--matrix", MATRIX_REQUEST),
        run_matrix_packet,
    );
}
