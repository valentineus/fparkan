use super::{length_squared_3650, scale_basis_3ea0, type4_matrix_2800};
use crate::X87Stack;

#[derive(Clone, Copy, Debug)]
struct Input {
    matrix: [u32; 16],
    scale: [u32; 3],
    operation: u32,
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
}

// The two resource axes come from r_b_07.cpt[22] and r_b_01.cpt[8].
// The remaining inputs exercise the native operand order and untouched words.
#[rustfmt::skip]
const NATIVE: &[NativeCase] = &[
    NativeCase {
        name: "cpt_rb07_22",
        input: Input {
            matrix: [
                0x00000000, 0x3f51f95a, 0xbf127297, 0x5a000000,
                0x5a000001, 0x5a000002, 0x5a000003, 0x5a000004,
                0x5a000005, 0x5a000006, 0x5a000007, 0x5a000008,
                0x5a000009, 0x5a00000a, 0x5a00000b, 0x5a00000c,
            ],
            scale: [0x00000000, 0x00000000, 0x00000000],
            operation: 0, mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x00000000, 0x3f51f95a, 0xbf127297, 0x5a000000,
            0x5a000001, 0x5a000002, 0x5a000003, 0x5a000004,
            0x5a000005, 0x5a000006, 0x5a000007, 0x5a000008,
            0x5a000009, 0x5a00000a, 0x5a00000b, 0x5a00000c,
        ],
        status: 0x3820, tags: 0x3fff,
        st_hex: "0000000000000080ff3f0000000000000000000000000000000000000000000000000000000000000000000000cf8da7fd3f0000000000000080ff3f0000000000000000000000000000005af9d1fe3f",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "cpt_rb01_08",
        input: Input {
            matrix: [
                0x3f5e452c, 0x00000000, 0xbefe05f4, 0x5a000000,
                0x5a000001, 0x5a000002, 0x5a000003, 0x5a000004,
                0x5a000005, 0x5a000006, 0x5a000007, 0x5a000008,
                0x5a000009, 0x5a00000a, 0x5a00000b, 0x5a00000c,
            ],
            scale: [0x00000000, 0x00000000, 0x00000000],
            operation: 0, mxcsr: 0x00001f80, mode: 1,
        },
        matrix: [
            0x3f5e452c, 0x00000000, 0xbefe05f4, 0x5a000000,
            0x5a000001, 0x5a000002, 0x5a000003, 0x5a000004,
            0x5a000005, 0x5a000006, 0x5a000007, 0x5a000008,
            0x5a000009, 0x5a00000a, 0x5a00000b, 0x5a00000c,
        ],
        status: 0x3020, tags: 0x0fff,
        st_hex: "0000000000fffffffe3f00000000000000c0ff3f00000000000000000000000000000000000000000000000000d00ffcfc3f0000000000fffffffe3f00000000002c45defe3f00000000000000000000",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "length_signed_zero",
        input: Input {
            matrix: [
                0x80000000, 0x00000000, 0x80000000, 0x5a000000,
                0x5a000001, 0x5a000002, 0x5a000003, 0x5a000004,
                0x5a000005, 0x5a000006, 0x5a000007, 0x5a000008,
                0x5a000009, 0x5a00000a, 0x5a00000b, 0x5a00000c,
            ],
            scale: [0x00000000, 0x00000000, 0x00000000],
            operation: 0, mxcsr: 0x00001fa0, mode: 2,
        },
        matrix: [
            0x80000000, 0x00000000, 0x80000000, 0x5a000000,
            0x5a000001, 0x5a000002, 0x5a000003, 0x5a000004,
            0x5a000005, 0x5a000006, 0x5a000007, 0x5a000008,
            0x5a000009, 0x5a00000a, 0x5a00000b, 0x5a00000c,
        ],
        status: 0x2820, tags: 0x07ff,
        st_hex: "00000000000000000000000000000000009000c000000000000000c0ff3f0000000000000000000000000000000000000000000000000000000000000000000000000000008000000000000000000000",
        mxcsr: 0x00001fa0,
    },
    NativeCase {
        name: "length_subnormal",
        input: Input {
            matrix: [
                0x00000001, 0x80000001, 0x007fffff, 0x5a000000,
                0x5a000001, 0x5a000002, 0x5a000003, 0x5a000004,
                0x5a000005, 0x5a000006, 0x5a000007, 0x5a000008,
                0x5a000009, 0x5a00000a, 0x5a00000b, 0x5a00000c,
            ],
            scale: [0x00000000, 0x00000000, 0x00000000],
            operation: 0, mxcsr: 0x00009f80, mode: 0,
        },
        matrix: [
            0x00000001, 0x80000001, 0x007fffff, 0x5a000000,
            0x5a000001, 0x5a000002, 0x5a000003, 0x5a000004,
            0x5a000005, 0x5a000006, 0x5a000007, 0x5a000008,
            0x5a000009, 0x5a00000a, 0x5a00000b, 0x5a00000c,
        ],
        status: 0x3822, tags: 0x3fff,
        st_hex: "0000000000fcffff023f0000000000000000000000000000000000000000000000000000000000000000000000fcffff023f0000000000fcffff023f00000000000000806a3f00000000000000806abf",
        mxcsr: 0x00009f80,
    },
    NativeCase {
        name: "length_large",
        input: Input {
            matrix: [
                0x7f7fffff, 0xff7fffff, 0x7f7fffff, 0x5a000000,
                0x5a000001, 0x5a000002, 0x5a000003, 0x5a000004,
                0x5a000005, 0x5a000006, 0x5a000007, 0x5a000008,
                0x5a000009, 0x5a00000a, 0x5a00000b, 0x5a00000c,
            ],
            scale: [0x00000000, 0x00000000, 0x00000000],
            operation: 0, mxcsr: 0x00001f80, mode: 1,
        },
        matrix: [
            0x7f7fffff, 0xff7fffff, 0x7f7fffff, 0x5a000000,
            0x5a000001, 0x5a000002, 0x5a000003, 0x5a000004,
            0x5a000005, 0x5a000006, 0x5a000007, 0x5a000008,
            0x5a000009, 0x5a00000a, 0x5a00000b, 0x5a00000c,
        ],
        status: 0x3020, tags: 0x0fff,
        st_hex: "0000000000feffbf004100000000000000c0ff3f00000000000000000000000000000000000000000000000000fefffffe400000000000feffbf00410000000000ffffff7e400000000000ffffff7ec0",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "length_inf",
        input: Input {
            matrix: [
                0x7f800000, 0x3f800000, 0xff800000, 0x5a000000,
                0x5a000001, 0x5a000002, 0x5a000003, 0x5a000004,
                0x5a000005, 0x5a000006, 0x5a000007, 0x5a000008,
                0x5a000009, 0x5a00000a, 0x5a00000b, 0x5a00000c,
            ],
            scale: [0x00000000, 0x00000000, 0x00000000],
            operation: 0, mxcsr: 0x00001f80, mode: 2,
        },
        matrix: [
            0x7f800000, 0x3f800000, 0xff800000, 0x5a000000,
            0x5a000001, 0x5a000002, 0x5a000003, 0x5a000004,
            0x5a000005, 0x5a000006, 0x5a000007, 0x5a000008,
            0x5a000009, 0x5a00000a, 0x5a00000b, 0x5a00000c,
        ],
        status: 0x2820, tags: 0x0bff,
        st_hex: "0000000000000080ff7f000000000000009000c000000000000000c0ff3f000000000000000000000000000000000080ff7f0000000000000080ff7f0000000000000080ff7f0000000000000080ff3f",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "length_qnan",
        input: Input {
            matrix: [
                0x7fc12345, 0xffc54321, 0x3f800000, 0x5a000000,
                0x5a000001, 0x5a000002, 0x5a000003, 0x5a000004,
                0x5a000005, 0x5a000006, 0x5a000007, 0x5a000008,
                0x5a000009, 0x5a00000a, 0x5a00000b, 0x5a00000c,
            ],
            scale: [0x00000000, 0x00000000, 0x00000000],
            operation: 0, mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x7fc12345, 0xffc54321, 0x3f800000, 0x5a000000,
            0x5a000001, 0x5a000002, 0x5a000003, 0x5a000004,
            0x5a000005, 0x5a000006, 0x5a000007, 0x5a000008,
            0x5a000009, 0x5a00000a, 0x5a00000b, 0x5a00000c,
        ],
        status: 0x3800, tags: 0xbfff,
        st_hex: "00000000002143c5ffff0000000000000000000000000000000000000000000000000000000000000000000000000080ff3f00000000002143c5ffff00000000004523c1ff7f00000000002143c5ffff",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "length_snan",
        input: Input {
            matrix: [
                0x7fa12345, 0xffa54321, 0x7fc00001, 0x5a000000,
                0x5a000001, 0x5a000002, 0x5a000003, 0x5a000004,
                0x5a000005, 0x5a000006, 0x5a000007, 0x5a000008,
                0x5a000009, 0x5a00000a, 0x5a00000b, 0x5a00000c,
            ],
            scale: [0x00000000, 0x00000000, 0x00000000],
            operation: 0, mxcsr: 0x00001f80, mode: 2,
        },
        matrix: [
            0x7fa12345, 0xffa54321, 0x7fc00001, 0x5a000000,
            0x5a000001, 0x5a000002, 0x5a000003, 0x5a000004,
            0x5a000005, 0x5a000006, 0x5a000007, 0x5a000008,
            0x5a000009, 0x5a00000a, 0x5a00000b, 0x5a00000c,
        ],
        status: 0x2821, tags: 0x0bff,
        st_hex: "00000000002143e5ffff000000000000009000c000000000000000c0ff3f0000000000000000000000000000000100c0ff7f00000000002143e5ffff00000000004523e1ff7f00000000002143e5ffff",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "scale_nonuniform",
        input: Input {
            matrix: [
                0x3f800000, 0x40000000, 0x40400000, 0x7fa12345,
                0x40800000, 0x40a00000, 0x40c00000, 0x80000000,
                0x40e00000, 0x41000000, 0x41100000, 0xffc54321,
                0x7fa12345, 0x80000000, 0x7fc12345, 0x3f800000,
            ],
            scale: [0x40000000, 0xc0400000, 0x3f000000],
            operation: 1, mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x40000000, 0xc0c00000, 0x3fc00000, 0x7fa12345,
            0x41000000, 0xc1700000, 0x40400000, 0x80000000,
            0x41600000, 0xc1c00000, 0x40900000, 0xffc54321,
            0x7fa12345, 0x80000000, 0x7fc12345, 0x3f800000,
        ],
        status: 0x0000, tags: 0xffff,
        st_hex: "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000900140",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "scale_cpt_rb01_length",
        input: Input {
            matrix: [
                0x3f800000, 0x00000000, 0x00000000, 0x400d4ff4,
                0x00000000, 0x3f800000, 0x00000000, 0xbdcb2ab1,
                0x00000000, 0x00000000, 0x3f800000, 0x3f997962,
                0x00000000, 0x00000000, 0x00000000, 0x3f800000,
            ],
            scale: [0x3f7fffff, 0x3f7fffff, 0x3f7fffff],
            operation: 1, mxcsr: 0x00001f80, mode: 1,
        },
        matrix: [
            0x3f7fffff, 0x00000000, 0x00000000, 0x400d4ff4,
            0x00000000, 0x3f7fffff, 0x00000000, 0xbdcb2ab1,
            0x00000000, 0x00000000, 0x3f7fffff, 0x3f997962,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3800, tags: 0x3fff,
        st_hex: "00000000000000c0ff3f0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000fffffffe3f",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "scale_signed_zero",
        input: Input {
            matrix: [
                0x80000000, 0x00000000, 0x80000000, 0x7fa12345,
                0x00000000, 0x80000000, 0x00000000, 0x80000000,
                0x80000000, 0x00000000, 0x80000000, 0xffc54321,
                0x00000000, 0x80000000, 0x7fa12345, 0x3f800000,
            ],
            scale: [0xbf800000, 0x80000000, 0x3f800000],
            operation: 1, mxcsr: 0x00001f80, mode: 2,
        },
        matrix: [
            0x00000000, 0x80000000, 0x80000000, 0x7fa12345,
            0x80000000, 0x00000000, 0x00000000, 0x80000000,
            0x00000000, 0x80000000, 0x80000000, 0xffc54321,
            0x00000000, 0x80000000, 0x7fa12345, 0x3f800000,
        ],
        status: 0x3020, tags: 0x0fff,
        st_hex: "000000000000009000c000000000000000c0ff3f000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "scale_infinities",
        input: Input {
            matrix: [
                0x3f800000, 0x40000000, 0x40400000, 0x7fa12345,
                0x40800000, 0x40a00000, 0x40c00000, 0x80000000,
                0x40e00000, 0x41000000, 0x41100000, 0xffc54321,
                0x7fa12345, 0x80000000, 0x7fc12345, 0x3f800000,
            ],
            scale: [0x7f800000, 0xff800000, 0x00000000],
            operation: 1, mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x7f800000, 0xff800000, 0x00000000, 0x7fa12345,
            0x7f800000, 0xff800000, 0x00000000, 0x80000000,
            0x7f800000, 0xff800000, 0x00000000, 0xffc54321,
            0x7fa12345, 0x80000000, 0x7fc12345, 0x3f800000,
        ],
        status: 0x0000, tags: 0xffff,
        st_hex: "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "scale_nan_col0",
        input: Input {
            matrix: [
                0x7fa12345, 0x00000000, 0x00000000, 0x00000000,
                0x7fc12345, 0x00000000, 0x00000000, 0x00000000,
                0xffa54321, 0x00000000, 0x00000000, 0x00000000,
                0x00000000, 0x00000000, 0x00000000, 0x3f800000,
            ],
            scale: [0xffc54321, 0x00000000, 0x00000000],
            operation: 1, mxcsr: 0x00001f80, mode: 1,
        },
        matrix: [
            0x7fe12345, 0x00000000, 0x00000000, 0x00000000,
            0xffc54321, 0x00000000, 0x00000000, 0x00000000,
            0xffe54321, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3801, tags: 0x3fff,
        st_hex: "00000000000000c0ff3f00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "scale_nan_col1",
        input: Input {
            matrix: [
                0x00000000, 0x7fc12345, 0x00000000, 0x00000000,
                0x00000000, 0xffc54321, 0x00000000, 0x00000000,
                0x00000000, 0x7fa00001, 0x00000000, 0x00000000,
                0x00000000, 0x00000000, 0x00000000, 0x3f800000,
            ],
            scale: [0x00000000, 0x7fa12345, 0x00000000],
            operation: 1, mxcsr: 0x00001f80, mode: 2,
        },
        matrix: [
            0x00000000, 0x7fe12345, 0x00000000, 0x00000000,
            0x00000000, 0x7fe12345, 0x00000000, 0x00000000,
            0x00000000, 0x7fe12345, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3021, tags: 0x0fff,
        st_hex: "000000000000009000c000000000000000c0ff3f000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "scale_nan_col2_row0",
        input: Input {
            matrix: [
                0x3fd1d78f, 0x7f800000, 0x7fa12345, 0x1684adff,
                0xbccf4f43, 0x43539a4c, 0x3fff9aa5, 0xff800000,
                0x00800000, 0xc0c00c67, 0x00800000, 0x80000000,
                0xffc54321, 0x430623af, 0xff800000, 0xc3729550,
            ],
            scale: [0xbfa7d762, 0x80000000, 0xffc54321],
            operation: 1, mxcsr: 0x00001f80, mode: 1,
        },
        matrix: [
            0xc009942b, 0xffc00000, 0xffc54321, 0x1684adff,
            0x3d07eb20, 0x80000000, 0xffc54321, 0xff800000,
            0x80a7d762, 0x00000000, 0xffc54321, 0x80000000,
            0xffc54321, 0x430623af, 0xff800000, 0xc3729550,
        ],
        status: 0x3821, tags: 0x3fff,
        st_hex: "00000000000000c0ff3f00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000002143c5ffff",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "scale_nan_col2_row1",
        input: Input {
            matrix: [
                0x00000000, 0x00000000, 0x00000000, 0x00000000,
                0x00000000, 0x00000000, 0x7fa12345, 0x00000000,
                0x00000000, 0x00000000, 0x7fc12345, 0x00000000,
                0x00000000, 0x00000000, 0x00000000, 0x3f800000,
            ],
            scale: [0x00000000, 0x00000000, 0xffc54321],
            operation: 1, mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x00000000, 0x00000000, 0xffc54321, 0x00000000,
            0x00000000, 0x00000000, 0x7fe12345, 0x00000000,
            0x00000000, 0x00000000, 0xffc54321, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0001, tags: 0xffff,
        st_hex: "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000002143c5ffff",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "scale_underflow",
        input: Input {
            matrix: [
                0x00000001, 0x80000001, 0x007fffff, 0x00000000,
                0x00800000, 0x00000001, 0x80000001, 0x00000000,
                0x007fffff, 0x00800000, 0x00000001, 0x00000000,
                0x00000000, 0x00000000, 0x00000000, 0x3f800000,
            ],
            scale: [0x3f000000, 0x00000001, 0x00800000],
            operation: 1, mxcsr: 0x00009f80, mode: 1,
        },
        matrix: [
            0x00000000, 0x80000000, 0x00000000, 0x00000000,
            0x00400000, 0x00000000, 0x80000000, 0x00000000,
            0x00400000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3832, tags: 0x3fff,
        st_hex: "00000000000000c0ff3f0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ec3e",
        mxcsr: 0x00009f80,
    },
    NativeCase {
        name: "scale_overflow",
        input: Input {
            matrix: [
                0x3f800000, 0x40000000, 0x40400000, 0x7fa12345,
                0x40800000, 0x40a00000, 0x40c00000, 0x80000000,
                0x40e00000, 0x41000000, 0x41100000, 0xffc54321,
                0x7fa12345, 0x80000000, 0x7fc12345, 0x3f800000,
            ],
            scale: [0x7f7fffff, 0xff7fffff, 0x7f7fffff],
            operation: 1, mxcsr: 0x00001f80, mode: 2,
        },
        matrix: [
            0x7f7fffff, 0xff800000, 0x7f800000, 0x7fa12345,
            0x7f800000, 0xff800000, 0x7f800000, 0x80000000,
            0x7f800000, 0xff800000, 0x7f800000, 0xffc54321,
            0x7fa12345, 0x80000000, 0x7fc12345, 0x3f800000,
        ],
        status: 0x3228, tags: 0x0fff,
        st_hex: "000000000000009000c000000000000000c0ff3f00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000ffff8f8240",
        mxcsr: 0x00001f80,
    },
    NativeCase {
        name: "scale_untouched_payloads",
        input: Input {
            matrix: [
                0x3f800000, 0x00000000, 0x00000000, 0x400d4ff4,
                0x00000000, 0x3f800000, 0x00000000, 0xbdcb2ab1,
                0x00000000, 0x00000000, 0x3f800000, 0x3f997962,
                0x00000000, 0x00000000, 0x00000000, 0x3f800000,
            ],
            scale: [0x3f800000, 0x40000000, 0x40400000],
            operation: 1, mxcsr: 0x00001fa0, mode: 0,
        },
        matrix: [
            0x3f800000, 0x00000000, 0x00000000, 0x400d4ff4,
            0x00000000, 0x40000000, 0x00000000, 0xbdcb2ab1,
            0x00000000, 0x00000000, 0x40400000, 0x3f997962,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0000, tags: 0xffff,
        st_hex: "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000c00040",
        mxcsr: 0x00001fa0,
    },
    NativeCase {
        name: "length_cancellation_free",
        input: Input {
            matrix: [
                0x3f7fffff, 0x3f800001, 0x33800000, 0x5a000000,
                0x5a000001, 0x5a000002, 0x5a000003, 0x5a000004,
                0x5a000005, 0x5a000006, 0x5a000007, 0x5a000008,
                0x5a000009, 0x5a00000a, 0x5a00000b, 0x5a00000c,
            ],
            scale: [0x00000000, 0x00000000, 0x00000000],
            operation: 0, mxcsr: 0x00001f80, mode: 2,
        },
        matrix: [
            0x3f7fffff, 0x3f800001, 0x33800000, 0x5a000000,
            0x5a000001, 0x5a000002, 0x5a000003, 0x5a000004,
            0x5a000005, 0x5a000006, 0x5a000007, 0x5a000008,
            0x5a000009, 0x5a00000a, 0x5a00000b, 0x5a00000c,
        ],
        status: 0x2820, tags: 0x03ff,
        st_hex: "00000000000000800040000000000000009000c000000000000000c0ff3f000000000000000000000000000000000080cf3f000000000000008000400000000000fffffffe3f0000000000010080ff3f",
        mxcsr: 0x00001f80,
    },
];

fn evaluate(input: Input) -> ([u32; 16], X87Stack, u32) {
    let mut stack = X87Stack::EMPTY;
    if input.mode >= 1 {
        stack.fld_m32(0x3fc0_0000);
    }
    if input.mode >= 2 {
        stack.fld_m32(0xc010_0000);
        stack.status |= 0x0020;
    }
    let mut matrix = input.matrix;
    match input.operation {
        0 => length_squared_3650(&mut stack, matrix[..3].try_into().unwrap()),
        1 => scale_basis_3ea0(&mut stack, &mut matrix, input.scale),
        op => panic!("unknown placement operation {op}"),
    }
    (matrix, stack, input.mxcsr)
}

#[test]
fn native_matrix_and_machine_state() {
    assert_eq!(NATIVE.len(), 20);
    for case in NATIVE {
        let (matrix, stack, mxcsr) = evaluate(case.input);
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
    }
}

#[test]
fn resource_lengths_and_division_match_native() {
    for (axis, expected_length, expected_axis) in [
        (
            [0, 0x3f51_f95a, 0xbf12_7297],
            0x3f80_0000,
            [0, 0x3f51_f95a, 0xbf12_7297],
        ),
        (
            [0x3f5e_452c, 0, 0xbefe_05f4],
            0x3f7f_ffff,
            [0x3f5e_452d, 0, 0xbefe_05f5],
        ),
    ] {
        let mut stack = X87Stack::EMPTY;
        length_squared_3650(&mut stack, axis);
        stack.fsqrt();
        let length = stack.fstp_m32();
        assert_eq!(length, expected_length);
        let normalized = axis.map(|word| {
            stack.fld_m32(word);
            stack.fdiv_m32(length);
            stack.fstp_m32()
        });
        assert_eq!(normalized, expected_axis);
    }
}

const REQUEST: usize = 88;
const RESULT: usize = 156;

fn packet(input: Input) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(REQUEST + RESULT);
    for word in input.matrix.into_iter().chain(input.scale).chain([
        input.operation,
        input.mxcsr,
        input.mode,
    ]) {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.resize(REQUEST + RESULT, 0xa5);
    bytes
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESULT);
    let words: [u32; 22] =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap()));
    let input = Input {
        matrix: words[..16].try_into().unwrap(),
        scale: words[16..19].try_into().unwrap(),
        operation: words[19],
        mxcsr: words[20],
        mode: words[21],
    };
    let (matrix, stack, mxcsr) = evaluate(input);
    let mut result = Vec::with_capacity(RESULT);
    for word in matrix
        .into_iter()
        .chain([u32::from(stack.status), u32::from(stack.tags)])
    {
        result.extend_from_slice(&word.to_le_bytes());
    }
    result.extend_from_slice(&stack.st.concat());
    result.extend_from_slice(&mxcsr.to_le_bytes());
    bytes[REQUEST..].copy_from_slice(&result);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    use std::path::Path;
    use std::process::Command;

    let exe = std::env::var_os("FPARKAN_CONTROL_EFFECT_PLACEMENT_ORACLE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-effect-placement.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root).arg("--stdio");
    crate::oracle::standalone_results(command, REQUEST, RESULT, inputs)
}

#[test]
#[ignore = "requires the 32-bit control-effect-placement.exe and GOG DLLs"]
fn fixed_vectors_match_original() {
    let inputs: Vec<_> = NATIVE.iter().map(|case| packet(case.input)).collect();
    let results = original(&inputs);
    for (case, (input, (_, expected))) in NATIVE.iter().zip(inputs.iter().zip(results)) {
        let mut actual = input.clone();
        run_packet(&mut actual);
        assert_eq!(actual, expected, "{} packet", case.name);
    }
}

fn word() -> impl proptest::strategy::Strategy<Value = u32> {
    use proptest::prelude::*;
    prop_oneof![
        3 => any::<u32>(),
        4 => proptest::sample::select(vec![
            0, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff, 0x0080_0000,
            0x3f80_0000, 0xbf80_0000, 0x7f7f_ffff, 0xff7f_ffff,
            0x7f80_0000, 0xff80_0000, 0x7fc1_2345, 0xffc5_4321,
            0x7fa1_2345, 0xffa5_4321,
        ]),
        3 => (any::<u32>(), 120_u32..=134).prop_map(|(bits, exponent)|
            (bits & 0x807f_ffff) | (exponent << 23)),
    ]
}

#[test]
#[ignore = "requires the 32-bit control-effect-placement.exe and GOG DLLs"]
fn length_generated_matches_original() {
    use crate::property;
    use proptest::prelude::*;
    property::compare(
        "Control.dll RVA 0x3650",
        property::seed(0x3650),
        1024,
        (proptest::array::uniform3(word()), any::<u32>(), 0_u32..3),
        |(axis, salt, mode)| {
            let mut matrix = std::array::from_fn(|i| salt.wrapping_add(i as u32));
            matrix[..3].copy_from_slice(&axis);
            packet(Input {
                matrix,
                scale: [0; 3],
                operation: 0,
                mxcsr: 0x1f80,
                mode,
            })
        },
        original,
        run_packet,
    );
}

#[test]
#[ignore = "requires the 32-bit control-effect-placement.exe and GOG DLLs"]
fn scale_generated_matches_original() {
    use crate::property;
    property::compare(
        "Control.dll RVA 0x3ea0",
        property::seed(0x3ea0),
        1024,
        (
            proptest::array::uniform16(word()),
            proptest::array::uniform3(word()),
            proptest::sample::select(vec![0x1f80, 0x1fa0, 0x9f80, 0x9fa0]),
            0_u32..3,
        ),
        |(matrix, scale, mxcsr, mode)| {
            packet(Input {
                matrix,
                scale,
                operation: 1,
                mxcsr,
                mode,
            })
        },
        original,
        run_packet,
    );
}

#[derive(Clone, Copy, Debug)]
struct Type4Input {
    indices: [u32; 3],
    selector: u32,
    points: [[u32; 9]; 3],
    scale: [u32; 3],
    mxcsr: u32,
    mode: u32,
}

struct Type4Case {
    name: &'static str,
    input: Type4Input,
    matrix: [u32; 16],
    status: u16,
    tags: u16,
    st_hex: &'static str,
    mxcsr: u32,
    cell: u32,
}

// The first four cases use resource CPTs and the original type-4 row fields.
#[rustfmt::skip]
const TYPE4_NATIVE: &[Type4Case] = &[
    Type4Case {
        name: "stock_ray",
        input: Type4Input {
            indices: [0x00000016, 0x00000016, 0x00000016], selector: 65,
            points: [
                [0x00000000, 0x00000003, 0x00000003, 0x3f8e3e66, 0x4078e89f, 0xbff43ef2, 0x00000000, 0x3f51f95a, 0xbf127297],
                [0x00000000, 0x00000003, 0x00000003, 0x3f8e3e66, 0x4078e89f, 0xbff43ef2, 0x00000000, 0x3f51f95a, 0xbf127297],
                [0x00000000, 0x00000003, 0x00000003, 0x3f8e3e66, 0x4078e89f, 0xbff43ef2, 0x00000000, 0x3f51f95a, 0xbf127297],
            ],
            scale: [0x3f800000, 0x3f800000, 0x3f800000], mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x00000000, 0x3f800000, 0x00000000, 0x3f8e3e66,
            0x3f51f95a, 0x00000000, 0xbf127297, 0x4078e89f,
            0xbf127297, 0x00000000, 0xbf51f95a, 0xbff43ef3,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x4020, tags: 0xffff,
        st_hex: "0000000000000000000000000000000000000000000000000000000000000000000000cf8da7fd3f0000000000000080ff3f00000000005af9d1fe3f0000000000000080ff3f00000000005af9d1febf",
        mxcsr: 0x00001f80, cell: 0x00000000,
    },
    Type4Case {
        name: "stock_light",
        input: Type4Input {
            indices: [0x00000008, 0x00000008, 0x00000008], selector: 15,
            points: [
                [0x00000000, 0x00000000, 0x00000000, 0x400d4ff4, 0xbdcb2ab1, 0x3f997962, 0x3f5e452c, 0x00000000, 0xbefe05f4],
                [0x00000000, 0x00000000, 0x00000000, 0x400d4ff4, 0xbdcb2ab1, 0x3f997962, 0x3f5e452c, 0x00000000, 0xbefe05f4],
                [0x00000000, 0x00000000, 0x00000000, 0x400d4ff4, 0xbdcb2ab1, 0x3f997962, 0x3f5e452c, 0x00000000, 0xbefe05f4],
            ],
            scale: [0x3f800000, 0x3f800000, 0x3f800000], mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x3f5e452c, 0x00000000, 0x3efe05f4, 0x400d4ff4,
            0x00000000, 0x3f7fffff, 0x80000000, 0xbdcb2ab2,
            0xbefe05f4, 0x00000000, 0x3f5e452c, 0x3f997962,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0020, tags: 0xffff,
        st_hex: "0000000000000000000000000000000000000000000000000000000000000000000000d00ffcfc3f0000000000fffffffe3f000000000000000000000000000000000000000000000000002c45defe3f",
        mxcsr: 0x00001f80, cell: 0x00000000,
    },
    Type4Case {
        name: "firing_range_target",
        input: Type4Input {
            indices: [0x00000007, 0x00000008, 0x00000009], selector: 3,
            points: [
                [0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x3e4ccccd, 0x3f800000, 0x3f800000, 0x00000000, 0x00000000],
                [0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x3e4ccccd, 0x3f800000, 0x00000000, 0x00000000, 0x3f800000],
                [0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x3e4ccccd, 0x3f800000, 0x3f800000, 0x00000000, 0x00000000],
            ],
            scale: [0x3f800000, 0x3f800000, 0x3f800000], mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x3f800000, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x3f7ff800, 0x00000000, 0x3e4cccce,
            0x00000000, 0x00000000, 0x3f7ff800, 0x3f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0020, tags: 0xffff,
        st_hex: "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ff3f",
        mxcsr: 0x00001f80, cell: 0x3f7ff800,
    },
    Type4Case {
        name: "firing_range_tree",
        input: Type4Input {
            indices: [0x00000002, 0x00000001, 0x00000003], selector: 1,
            points: [
                [0x00000000, 0x00000000, 0x00000000, 0xbf434080, 0xbe1f9186, 0x41127a36, 0x3f800000, 0x00000000, 0x00000000],
                [0x00000000, 0x00000000, 0x00000000, 0xbf434080, 0xbe1f9186, 0x41127a36, 0x00000000, 0x3f800000, 0x00000000],
                [0x00000000, 0x00000000, 0x00000000, 0xbf434080, 0xbe1f9186, 0x41127a36, 0x00000000, 0x00000000, 0x3f800000],
            ],
            scale: [0x40400000, 0x40400000, 0x40400000], mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x40400000, 0x00000000, 0x00000000, 0xc0127060,
            0x00000000, 0x40400000, 0x00000000, 0xbeef5a4a,
            0x00000000, 0x00000000, 0x40400000, 0x41dbb752,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0020, tags: 0xffff,
        st_hex: "00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000007dc9a4054000000000000000c00040",
        mxcsr: 0x00001f80, cell: 0x00000000,
    },
    Type4Case {
        name: "eq01_x_diff",
        input: Type4Input {
            indices: [0x00000002, 0x00000001, 0x00000003], selector: 1,
            points: [
                [0x00000000, 0x00000000, 0x00000000, 0xbf434080, 0xbe1f9186, 0x41127a36, 0x3f800000, 0x00000000, 0x00000000],
                [0x00000000, 0x00000000, 0x00000000, 0xbf434080, 0xbe1f9186, 0x41127a36, 0x3f800000, 0x00000000, 0x00000000],
                [0x00000000, 0x00000000, 0x00000000, 0xbf434080, 0xbe1f9186, 0x41127a36, 0x00000000, 0x00000000, 0x3f800000],
            ],
            scale: [0x3f800000, 0x3f800000, 0x3f800000], mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x3f800000, 0x00000000, 0x00000000, 0xbf434080,
            0x00000000, 0x3f7ff800, 0x00000000, 0xbe1f9186,
            0x00000000, 0x00000000, 0x3f7ff800, 0x41127a36,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0020, tags: 0xffff,
        st_hex: "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000367a920240",
        mxcsr: 0x00001f80, cell: 0x3f7ff800,
    },
    Type4Case {
        name: "eq01_y_diff",
        input: Type4Input {
            indices: [0x00000002, 0x00000001, 0x00000003], selector: 1,
            points: [
                [0x00000000, 0x00000000, 0x00000000, 0xbf434080, 0xbe1f9186, 0x41127a36, 0x3f800000, 0x00000000, 0x00000000],
                [0x00000000, 0x00000000, 0x00000000, 0xbf434080, 0xbe1f9186, 0x41127a36, 0x3f800000, 0x00000000, 0x00000000],
                [0x00000000, 0x00000000, 0x00000000, 0xbf434080, 0xbe1f9186, 0x41127a36, 0x3f800000, 0x3f800000, 0x00000000],
            ],
            scale: [0x3f800000, 0x3f800000, 0x3f800000], mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x3f800000, 0x00000000, 0x80000000, 0xbf434080,
            0x00000000, 0x00000000, 0x3f7ff800, 0xbe1f9186,
            0x00000000, 0xbf7ff800, 0x00000000, 0x41127a36,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0020, tags: 0xffff,
        st_hex: "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000367a920240",
        mxcsr: 0x00001f80, cell: 0x3f7ff800,
    },
    Type4Case {
        name: "eq01_z_diff",
        input: Type4Input {
            indices: [0x00000002, 0x00000001, 0x00000003], selector: 1,
            points: [
                [0x00000000, 0x00000000, 0x00000000, 0xbf434080, 0xbe1f9186, 0x41127a36, 0x3f800000, 0x00000000, 0x00000000],
                [0x00000000, 0x00000000, 0x00000000, 0xbf434080, 0xbe1f9186, 0x41127a36, 0x3f800000, 0x00000000, 0x00000000],
                [0x00000000, 0x00000000, 0x00000000, 0xbf434080, 0xbe1f9186, 0x41127a36, 0x3f800000, 0x00000000, 0x3f800000],
            ],
            scale: [0x3f800000, 0x3f800000, 0x3f800000], mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x3f800000, 0x00000000, 0x00000000, 0xbf434080,
            0x00000000, 0x3f7ff800, 0x00000000, 0xbe1f9186,
            0x00000000, 0x00000000, 0x3f7ff800, 0x41127a36,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0020, tags: 0xffff,
        st_hex: "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000367a920240",
        mxcsr: 0x00001f80, cell: 0x3f7ff800,
    },
    Type4Case {
        name: "eq12",
        input: Type4Input {
            indices: [0x00000002, 0x00000001, 0x00000003], selector: 1,
            points: [
                [0x00000000, 0x00000000, 0x00000000, 0xbf434080, 0xbe1f9186, 0x41127a36, 0x3f800000, 0x00000000, 0x00000000],
                [0x00000000, 0x00000000, 0x00000000, 0xbf434080, 0xbe1f9186, 0x41127a36, 0x00000000, 0x00000000, 0x3f800000],
                [0x00000000, 0x00000000, 0x00000000, 0xbf434080, 0xbe1f9186, 0x41127a36, 0x00000000, 0x00000000, 0x3f800000],
            ],
            scale: [0x3f800000, 0x3f800000, 0x3f800000], mxcsr: 0x00001f80, mode: 1,
        },
        matrix: [
            0x3f800000, 0x00000000, 0x00000000, 0xbf434080,
            0x00000000, 0x3f7ff800, 0x00000000, 0xbe1f9186,
            0x00000000, 0x00000000, 0x3f7ff800, 0x41127a36,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3820, tags: 0x3fff,
        st_hex: "00000000000000c0ff3f0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000367a920240",
        mxcsr: 0x00001f80, cell: 0x3f7ff800,
    },
    Type4Case {
        name: "c3_unordered",
        input: Type4Input {
            indices: [0x00000002, 0x00000001, 0x00000003], selector: 1,
            points: [
                [0x00000000, 0x00000000, 0x00000000, 0xbf434080, 0xbe1f9186, 0x41127a36, 0x7fa12345, 0x3f800000, 0x3f800000],
                [0x00000000, 0x00000000, 0x00000000, 0xbf434080, 0xbe1f9186, 0x41127a36, 0xffc12345, 0x3f800000, 0x3f800000],
                [0x00000000, 0x00000000, 0x00000000, 0xbf434080, 0xbe1f9186, 0x41127a36, 0x00000000, 0x3f800000, 0x3f800000],
            ],
            scale: [0x3f800000, 0x3f800000, 0x3f800000], mxcsr: 0x00001f80, mode: 2,
        },
        matrix: [
            0x7fe12345, 0x7fe12345, 0x7fe12345, 0xbf434080,
            0x7fe12345, 0x7fe12345, 0x7fe12345, 0xbe1f9186,
            0x7fe12345, 0x7fe12345, 0x7fe12345, 0x41127a36,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x7521, tags: 0x0fff,
        st_hex: "000000000000009000c000000000000000c0ff3f000000000000000000000000000000000080ff3f00000000004523e1ff7f00000000004523e1ff7f0000000000000080ff3f00000000004523e1ff7f",
        mxcsr: 0x00001f80, cell: 0x00000000,
    },
    Type4Case {
        name: "all_zero_mixed_sign",
        input: Type4Input {
            indices: [0x00000002, 0x00000001, 0x00000003], selector: 1,
            points: [
                [0x00000000, 0x00000000, 0x00000000, 0xbf434080, 0xbe1f9186, 0x41127a36, 0x80000000, 0x00000000, 0x80000000],
                [0x00000000, 0x00000000, 0x00000000, 0xbf434080, 0xbe1f9186, 0x41127a36, 0x00000000, 0x80000000, 0x00000000],
                [0x00000000, 0x00000000, 0x00000000, 0xbf434080, 0xbe1f9186, 0x41127a36, 0x80000000, 0x00000000, 0x00000000],
            ],
            scale: [0x3f800000, 0x3f800000, 0x3f800000], mxcsr: 0x00001f80, mode: 1,
        },
        matrix: [
            0xffc00000, 0x00000000, 0xffc00000, 0xbf434080,
            0xffc00000, 0x00000000, 0xffc00000, 0xbe1f9186,
            0xffc00000, 0x00000000, 0xffc00000, 0x41127a36,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x7d21, tags: 0x3fff,
        st_hex: "00000000000000c0ff3f0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000c0ffff0000000000000080ff3f00000000000000c0ffff",
        mxcsr: 0x00001f80, cell: 0x00000000,
    },
    Type4Case {
        name: "extended_centroid_x",
        input: Type4Input {
            indices: [0x00000002, 0x00000001, 0x00000003], selector: 1,
            points: [
                [0x00000000, 0x00000000, 0x00000000, 0x7f7fffff, 0x7f7fffff, 0x7f7fffff, 0x3f800000, 0x00000000, 0x00000000],
                [0x00000000, 0x00000000, 0x00000000, 0x7f7fffff, 0x7f7fffff, 0x7f7fffff, 0x00000000, 0x3f800000, 0x00000000],
                [0x00000000, 0x00000000, 0x00000000, 0xff7fffff, 0xff7fffff, 0xff7fffff, 0x00000000, 0x00000000, 0x3f800000],
            ],
            scale: [0x3f800000, 0x3f800000, 0x3f800000], mxcsr: 0x00001f80, mode: 0,
        },
        matrix: [
            0x3f800000, 0x00000000, 0x00000000, 0x7eaaaaaa,
            0x00000000, 0x3f800000, 0x00000000, 0x7f800000,
            0x00000000, 0x00000000, 0x3f800000, 0x7f800000,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x0028, tags: 0xffff,
        st_hex: "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000080ff7f0000000000000080ff3f",
        mxcsr: 0x00001f80, cell: 0x00000000,
    },
    Type4Case {
        name: "centroid_nan_payload",
        input: Type4Input {
            indices: [0x00000002, 0x00000001, 0x00000003], selector: 1,
            points: [
                [0x00000000, 0x00000000, 0x00000000, 0x7fa12345, 0xffc12345, 0x00000000, 0x3f800000, 0x00000000, 0x00000000],
                [0x00000000, 0x00000000, 0x00000000, 0xffc12345, 0x3f800000, 0x3f800000, 0x00000000, 0x3f800000, 0x00000000],
                [0x00000000, 0x00000000, 0x00000000, 0x3f800000, 0x3f800000, 0x3f800000, 0x00000000, 0x00000000, 0x3f800000],
            ],
            scale: [0x3f800000, 0x3f800000, 0x3f800000], mxcsr: 0x00001f80, mode: 2,
        },
        matrix: [
            0x3f800000, 0x00000000, 0x00000000, 0x7fe12345,
            0x00000000, 0x3f800000, 0x00000000, 0xffc12345,
            0x00000000, 0x00000000, 0x3f800000, 0x3f2aaaab,
            0x00000000, 0x00000000, 0x00000000, 0x3f800000,
        ],
        status: 0x3021, tags: 0x0fff,
        st_hex: "000000000000009000c000000000000000c0ff3f00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000008000400000000000000080ff3f",
        mxcsr: 0x00001f80, cell: 0x00000000,
    },
];

fn evaluate_type4(input: Type4Input, cell: &mut u32) -> ([u32; 16], X87Stack, u32) {
    use crate::control::camera::points::CameraPoint;
    let mut stack = X87Stack::EMPTY;
    if input.mode >= 1 {
        stack.fld_m32(0x3fc0_0000);
    }
    if input.mode >= 2 {
        stack.fld_m32(0xc010_0000);
        stack.status |= 0x0020;
    }
    let mut mxcsr = input.mxcsr;
    let points = input.points.map(|raw| CameraPoint {
        node: raw[2],
        position: raw[3..6].try_into().unwrap(),
        direction: raw[6..9].try_into().unwrap(),
    });
    let matrix = type4_matrix_2800(&mut stack, points, input.scale, &mut mxcsr, cell);
    (matrix, stack, mxcsr)
}

#[test]
fn type4_native_resource_and_branch_words() {
    assert_eq!(TYPE4_NATIVE.len(), 12);
    for case in TYPE4_NATIVE {
        let mut cell = 0;
        let (matrix, stack, mxcsr) = evaluate_type4(case.input, &mut cell);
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
        assert_eq!(cell, case.cell, "{} cell", case.name);
    }
    // These words also distinguish the former square-root/reciprocal path.
    let (ray, _, _) = evaluate_type4(TYPE4_NATIVE[0].input, &mut 0);
    let (light, _, _) = evaluate_type4(TYPE4_NATIVE[1].input, &mut 0);
    let (target, _, _) = evaluate_type4(TYPE4_NATIVE[2].input, &mut 0);
    assert_eq!(
        [ray[1], light[0], target[5]],
        [0x3f80_0000, 0x3f5e_452c, 0x3f7f_f800]
    );
    assert_ne!(
        [ray[1], light[0], target[5]],
        [0x3f7f_ffff, 0x3f5e_452d, 0x3f80_0000]
    );
}

const TYPE4_REQUEST: usize = 228;
const TYPE4_RESULT: usize = 176;

fn type4_packet(input: Type4Input) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(TYPE4_REQUEST + TYPE4_RESULT);
    for word in [0, 0, 0, 4]
        .into_iter()
        .chain(input.indices)
        .chain([input.selector, 0])
    {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    // The native callback checks these two fixed-width names.
    for name in [b"effects.rlb".as_slice(), b"fixture".as_slice()] {
        let mut field = [0; 32];
        field[..name.len()].copy_from_slice(name);
        bytes.extend_from_slice(&field);
    }
    for word in input
        .points
        .into_iter()
        .flatten()
        .chain(input.scale)
        .chain([input.mxcsr, input.mode])
    {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.resize(TYPE4_REQUEST + TYPE4_RESULT, 0xa5);
    bytes
}

fn run_type4_packet(bytes: &mut [u8], cell: &mut u32) -> u32 {
    assert_eq!(bytes.len(), TYPE4_REQUEST + TYPE4_RESULT);
    let words: [u32; 57] =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap()));
    let input = Type4Input {
        indices: words[4..7].try_into().unwrap(),
        selector: words[7],
        points: std::array::from_fn(|i| words[25 + 9 * i..34 + 9 * i].try_into().unwrap()),
        scale: words[52..55].try_into().unwrap(),
        mxcsr: words[55],
        mode: words[56],
    };
    let (matrix, stack, mxcsr) = evaluate_type4(input, cell);
    let mut result = Vec::with_capacity(TYPE4_RESULT);
    for word in matrix
        .into_iter()
        .chain([u32::from(stack.status), u32::from(stack.tags)])
    {
        result.extend_from_slice(&word.to_le_bytes());
    }
    result.extend_from_slice(&stack.st.concat());
    for word in [mxcsr, *cell, 0x10, 0x24, 0x14, 0x28] {
        result.extend_from_slice(&word.to_le_bytes());
    }
    bytes[TYPE4_REQUEST..].copy_from_slice(&result);
    0
}

fn original_type4(inputs: &[Vec<u8>], operation: &str) -> Vec<(u32, Vec<u8>)> {
    use std::path::Path;
    use std::process::Command;
    let exe = std::env::var_os("FPARKAN_CONTROL_EFFECT_PLACEMENT_ORACLE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-effect-placement.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root).arg(operation);
    crate::oracle::standalone_results(command, TYPE4_REQUEST, TYPE4_RESULT, inputs)
}

#[test]
#[ignore = "requires the 32-bit control-effect-placement.exe and GOG DLLs"]
fn type4_fixed_match_original() {
    let inputs: Vec<_> = TYPE4_NATIVE
        .iter()
        .map(|case| type4_packet(case.input))
        .collect();
    let results = original_type4(&inputs, "--type4");
    for ((case, mut actual), (_, expected)) in TYPE4_NATIVE.iter().zip(inputs).zip(results) {
        run_type4_packet(&mut actual, &mut 0);
        assert_eq!(actual, expected, "{} packet", case.name);
    }
}

#[test]
#[ignore = "requires the 32-bit control-effect-placement.exe and GOG DLLs"]
fn type4_sequence_preserves_cell() {
    let inputs = [
        type4_packet(TYPE4_NATIVE[2].input),
        type4_packet(TYPE4_NATIVE[3].input),
    ];
    let original = original_type4(&inputs, "--type4-sequence");
    let mut cell = 0;
    let mut previous = None;
    for (input, (_, expected)) in inputs.into_iter().zip(original) {
        let mut actual = input;
        run_type4_packet(&mut actual, &mut cell);
        assert_eq!(actual, expected);
        assert_eq!(cell, 0x3f7f_f800);
        let matrix = &actual[TYPE4_REQUEST..TYPE4_REQUEST + 64];
        if let Some(old) = previous {
            assert_ne!(old, matrix);
        }
        previous = Some(matrix.to_vec());
    }
}

#[test]
#[ignore = "requires the 32-bit control-effect-placement.exe and GOG DLLs"]
fn type4_partial_generated_matches_original() {
    use crate::property;
    property::compare(
        "Control.dll RVA 0x2800 type 4 repeated direction",
        property::seed(0x2800),
        1024,
        (
            proptest::array::uniform3(proptest::array::uniform3(word())),
            proptest::array::uniform4(word()),
            0_u32..3,
        ),
        |(positions, extra, mode)| {
            let d0 = [0x3f80_0000, extra[0], extra[1]];
            let d1 = [0, extra[2], extra[3]];
            let dirs = [d0, d1, d0];
            let points = std::array::from_fn(|i| {
                [
                    0,
                    0,
                    i as u32,
                    positions[i][0],
                    positions[i][1],
                    positions[i][2],
                    dirs[i][0],
                    dirs[i][1],
                    dirs[i][2],
                ]
            });
            type4_packet(Type4Input {
                indices: [0, 1, 2],
                selector: 1,
                points,
                scale: [0x3f80_0000; 3],
                mxcsr: 0x1f80,
                mode,
            })
        },
        |inputs| original_type4(inputs, "--type4"),
        |bytes| run_type4_packet(bytes, &mut 0),
    );
}
