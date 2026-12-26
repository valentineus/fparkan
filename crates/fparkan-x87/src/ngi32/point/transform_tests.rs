use super::{transform_23fc0, transform_240a0};
use crate::X87Stack;

// Ngi32.dll SHA-256 BAB9840D94F4E4E74FFC26677724FA896CF4823845504D09A9E025F80016EDF5.
// Control.dll SHA-256 BCB86318089028548A178B03A21ACCDCE15DF0CC85DDD91674CF3C2F55012C6E.
// Native FNSAVE vectors from the 32-bit FastProc entries at 0x23fc0 and 0x240a0.
// Captured camera matrices are combined with synthetic point/direction inputs.
#[rustfmt::skip]
const MATRICES: [[u32; 16]; 7] = [
    [
        0x00000000, 0xbf7fff9b, 0x00000000, 0xb065f340, 0x3f714dc8, 0x00000000, 0xbeaac770,
        0x3e40d100, 0x3eaac7b3, 0x00000000, 0x3f714d69, 0x3f4c7e10, 0x00000000, 0x00000000,
        0x00000000, 0x3f800000,
    ],
    [
        0x3f1da4e3, 0xbf41d0e1, 0xbe5f23ed, 0x4396358e, 0x3f36b0cf, 0x3f273e7e, 0xbe814be6,
        0x440b122a, 0x3eaac7b3, 0x00000000, 0x3f714d69, 0x431beb6a, 0x00000000, 0x00000000,
        0x00000000, 0x3f800000,
    ],
    [
        0xb31dfa16, 0xbf800000, 0xb2cadf23, 0x44240fc6, 0x3f576aa4, 0xb33bbd2e, 0x3f0a5141,
        0x447d6d8f, 0xbf0a5141, 0x00000000, 0x3f576aa4, 0x43108be0, 0x00000000, 0x00000000,
        0x00000000, 0x3f800000,
    ],
    [
        0x3f800000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x3f800000, 0x00000000,
        0x00000000, 0x4c800000, 0x3f000000, 0xcc800000, 0x3e800000, 0x00000000, 0x00000000,
        0x00000000, 0x3f800000,
    ],
    [
        0x3f800000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x3f800000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x3f800000, 0x00000000, 0x00000000, 0x00000000,
        0x00000000, 0x3f800000,
    ],
    [
        0x7fc12345, 0xffa54321, 0x00000001, 0x7fa12345, 0x80000001, 0x007fffff, 0x7f7fffff,
        0xff800000, 0x7f800000, 0x80000000, 0xffc54321, 0x00000001, 0x7fa12345, 0x7fc12345,
        0xffffffff, 0x80000000,
    ],
    [
        0x3f800000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x3f800000, 0x00000000,
        0x00000000, 0x00000000, 0x00000000, 0x3f800000, 0x00000000, 0x7fa12345, 0x7fc12345,
        0xffffffff, 0x80000000,
    ],
];

#[rustfmt::skip]
const BEFORE: [(u16, u16, &str); 4] = [
    (0x0000, 0xffff, "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000"),
    (0x3800, 0x3fff, "00000000000000c0ff3f00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000"),
    (0x3000, 0x0fff, "00000000000000a000c000000000000000c0ff3f000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000"),
    (0x2800, 0x03ff, "00000000000000e0004000000000000000a000c000000000000000c0ff3f0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000"),
];

struct Case {
    name: &'static str,
    point: bool,
    matrix: usize,
    matrix_index: usize,
    vector_index: usize,
    depth: usize,
    input: [u32; 3],
    output: [u32; 3],
    status: u16,
    tags: u16,
    st80: &'static str,
}

#[rustfmt::skip]
const CASES: &[Case] = &[
    Case {
        name: "cockpit_local_cpt_b_half_y/point/alias=-1/depth=0", point: true, matrix: 0,
        matrix_index: 4, vector_index: 24, depth: 0,
        input: [0x00000000, 0x3f000000, 0x00000000], output: [0xbeffff9b, 0x3e40d100, 0x3f4c7e10],
        status: 0x0020, tags: 0xffff,
        st80: "000000000000000000000000000000000000000000000000009bfffffdbf0000000000000000000000000000000000000000000000000000d1c0fc3f0000000000107eccfe3f0000000000107eccfe3f",
    },
    Case {
        name: "cockpit_local/point/alias=-3/depth=0", point: true, matrix: 0,
        matrix_index: 4, vector_index: 3, depth: 0,
        input: [0x5a000003, 0x00000000, 0xbf7fff9b], output: [0xb065f340, 0x59f14dce, 0x592ac7b7],
        status: 0x0020, tags: 0xffff,
        st80: "000000000000000000000000000000ce4df13340000000000040f3e5e0bf0000000000ce4df133400000000000b7c7aa32400000000000ce4df133400000000000107eccfe3f0000000000b7c7aa3240",
    },
    Case {
        name: "cockpit_local/point/alias=-2/depth=0", point: true, matrix: 0,
        matrix_index: 4, vector_index: 25, depth: 0,
        input: [0x80000000, 0x00000000, 0x00000000], output: [0xb065f340, 0x3e40d100, 0x3f4c7e10],
        status: 0x0000, tags: 0xffff,
        st80: "0000000000000000000000000000000000000080000000000040f3e5e0bf0000000000000000000000000000000000000080000000000000d1c0fc3f0000000000107eccfe3f0000000000107eccfe3f",
    },
    Case {
        name: "cockpit_local/point/alias=0/depth=0", point: true, matrix: 0,
        matrix_index: 4, vector_index: 4, depth: 0,
        input: [0x00000000, 0xbf7fff9b, 0x00000000], output: [0x3f7fff36, 0x3e40d100, 0x3f4c7e10],
        status: 0x0020, tags: 0xffff,
        st80: "0000000000000000000000000000000000000000000000000036fffffe3f0000000000000000000000000000000000000000000000000000d1c0fc3f0000000000107eccfe3f0000000000107eccfe3f",
    },
    Case {
        name: "cockpit_local/point/alias=1/depth=0", point: true, matrix: 0,
        matrix_index: 4, vector_index: 5, depth: 0,
        input: [0xbf7fff9b, 0x00000000, 0xb065f340], output: [0xb065f340, 0xbf411929, 0x3eee34b0],
        status: 0x0020, tags: 0xffff,
        st80: "000000000000000000000000000000694df1febf000000000040f3e5e0bf0000000000694df1febf000000000070c7aafdbf00000000002919c1febf0000000000107eccfe3f0000000000b034eefd3f",
    },
    Case {
        name: "cockpit_local/point/alias=3/depth=1", point: true, matrix: 0,
        matrix_index: 4, vector_index: 7, depth: 1,
        input: [0xb065f340, 0x3f714dc8, 0x00000000], output: [0xbf714d69, 0x3e40d100, 0x3f4c7e10],
        status: 0x3820, tags: 0x3fff,
        st80: "00000000000000c0ff3f0000000000ddbfd8e0bf0000000000694df1febf0000000000ddbfd8e0bf0000000000e96699dfbf000000000000d1c0fc3f0000000000107eccfe3f0000000000107eccfe3f",
    },
    Case {
        name: "cockpit_local/point/alias=4/depth=0", point: true, matrix: 0,
        matrix_index: 4, vector_index: 8, depth: 0,
        input: [0x3f714dc8, 0x00000000, 0xbeaac770], output: [0xb065f340, 0x3f981194, 0x3f4c7e50],
        status: 0x0020, tags: 0xffff,
        st80: "0000000000000000000000000000008a73e3fe3f000000000040f3e5e0bf00000000008a73e3fe3f0000000000e3f9a0fd3f0000000000941198ff3f0000000000107eccfe3f0000000000507eccfe3f",
    },
    Case {
        name: "cockpit_local/point/alias=8/depth=0", point: true, matrix: 0,
        matrix_index: 4, vector_index: 12, depth: 0,
        input: [0x3eaac7b3, 0x00000000, 0x3f714d69], output: [0xb065f340, 0x3e40d1fe, 0x3fd7f874],
        status: 0x0020, tags: 0xffff,
        st80: "000000000000000000000000000000e3f9a0fd3f000000000040f3e5e0bf0000000000e3f9a0fd3f0000000000e96699dfbf0000000000fed1c0fc3f0000000000107eccfe3f000000000074f8d7ff3f",
    },
    Case {
        name: "cockpit_local/point/alias=11/depth=0", point: true, matrix: 0,
        matrix_index: 4, vector_index: 15, depth: 0,
        input: [0x3f4c7e10, 0x00000000, 0x00000000], output: [0xb065f340, 0x3f70f50f, 0x3e886b3c],
        status: 0x0020, tags: 0xffff,
        st80: "000000000000000000000000000000cfc0c0fe3f000000000040f3e5e0bf0000000000cfc0c0fe3f00000000003c6b88fd3f00000000000ff5f0fe3f000000000040f3e5e0bf00000000003c6b88fd3f",
    },
    Case {
        name: "cockpit_local/point/alias=14/depth=0", point: true, matrix: 0,
        matrix_index: 4, vector_index: 18, depth: 0,
        input: [0x00000000, 0x3f800000, 0x5a000014], output: [0xbf7fff9b, 0xd92ac78b, 0x59f14d8f],
        status: 0x0020, tags: 0xffff,
        st80: "000000000000000000000000000000000000000000000000009bfffffebf000000000000000000000000000000000000000000000000008bc7aa32c00000000000107eccfe3f00000000008f4df13340",
    },
    Case {
        name: "cockpit_world_cpt_a_signed_zero_z/point/alias=-1/depth=1", point: true, matrix: 1,
        matrix_index: 5, vector_index: 24, depth: 1,
        input: [0x80000000, 0x00000000, 0x00000000], output: [0x4396358e, 0x440b122a, 0x431beb6a],
        status: 0x3800, tags: 0x3fff,
        st80: "00000000000000c0ff3f0000000000000000008000000000008e35960740000000000000000000000000000000000000008000000000002a128b084000000000006aeb9b064000000000006aeb9b0640",
    },
    Case {
        name: "bunker_local_cpt_b_half_y/point/alias=-1/depth=2", point: true, matrix: 2,
        matrix_index: 4, vector_index: 24, depth: 2,
        input: [0x00000000, 0x3f000000, 0x00000000], output: [0x4423efc6, 0xffc00000, 0x43108be0],
        status: 0x3041, tags: 0xcfff,
        st80: "00000000000000a000c0000000000000000000000000000000c6efa3084000000000002ebdbbe5bf0000000000000000008000000000000000c0ffff0000000000e08b9006400000000000e08b900640",
    },
    Case {
        name: "bunker_world_cpt_a_signed_zero_z/point/alias=-1/depth=3", point: true, matrix: 2,
        matrix_index: 5, vector_index: 24, depth: 3,
        input: [0x80000000, 0x00000000, 0x00000000], output: [0x44240fc6, 0xffc00000, 0x43108be0],
        status: 0x2841, tags: 0xf3ff,
        st80: "00000000000000e0004000000000000000c0ffff0000000000c60fa4084000000000000000c0ffff0000000000000000000000000000000000c0ffff0000000000e08b9006400000000000e08b900640",
    },
    Case {
        name: "cockpit_local_cpt_b_half_y/direction/alias=-1/depth=0", point: false, matrix: 0,
        matrix_index: 4, vector_index: 24, depth: 0,
        input: [0x00000000, 0x3f800000, 0x00000000], output: [0xbf7fff9b, 0x00000000, 0x00000000],
        status: 0x0000, tags: 0xffff,
        st80: "0000000000000000000000000000009bfffffebf000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    },
    Case {
        name: "cockpit_local/direction/alias=-3/depth=0", point: false, matrix: 0,
        matrix_index: 4, vector_index: 3, depth: 0,
        input: [0x5a000003, 0x00000000, 0xbf7fff9b], output: [0x00000000, 0x59f14dce, 0x592ac7b7],
        status: 0x0020, tags: 0xffff,
        st80: "0000000000000000000000000000000000000000000000000000000000000000000000ce4df1334000000000000a4df1febf0000000000ce4df13340000000000000000000000000000000b7c7aa3240",
    },
    Case {
        name: "cockpit_local/direction/alias=-2/depth=0", point: false, matrix: 0,
        matrix_index: 4, vector_index: 25, depth: 0,
        input: [0x80000000, 0x00000000, 0x00000000], output: [0x00000000, 0x00000000, 0x00000000],
        status: 0x0000, tags: 0xffff,
        st80: "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    },
    Case {
        name: "cockpit_local/direction/alias=0/depth=0", point: false, matrix: 0,
        matrix_index: 4, vector_index: 4, depth: 0,
        input: [0x00000000, 0xbf7fff9b, 0x00000000], output: [0x3f7fff36, 0x00000000, 0x00000000],
        status: 0x0020, tags: 0xffff,
        st80: "00000000000000000000000000000036fffffe3f000000000000000000800000000000000000000000000000000000000000000000000000000000000000000000000000008000000000000000000000",
    },
    Case {
        name: "cockpit_local/direction/alias=1/depth=0", point: false, matrix: 0,
        matrix_index: 4, vector_index: 5, depth: 0,
        input: [0xbf7fff9b, 0x00000000, 0xb065f340], output: [0x80000000, 0xbf714d69, 0xbeaac770],
        status: 0x0020, tags: 0xffff,
        st80: "0000000000000000000000000000000000000080000000000000000000000000000000694df1febf000000000088bfd8e0bf0000000000694df1febf00000000000000000000000000000070c7aafdbf",
    },
    Case {
        name: "cockpit_local/direction/alias=3/depth=1", point: false, matrix: 0,
        matrix_index: 4, vector_index: 7, depth: 1,
        input: [0xb065f340, 0x3f714dc8, 0x00000000], output: [0xbf714d69, 0xb058bfdd, 0xaf9966e9],
        status: 0x3820, tags: 0x3fff,
        st80: "00000000000000c0ff3f0000000000694df1febf000000000000000000000000000000ddbfd8e0bf000000000000000000000000000000ddbfd8e0bf000000000000000000000000000000e96699dfbf",
    },
    Case {
        name: "cockpit_local/direction/alias=4/depth=0", point: false, matrix: 0,
        matrix_index: 4, vector_index: 8, depth: 0,
        input: [0x3f714dc8, 0x00000000, 0xbeaac770], output: [0x00000000, 0x3f7feee9, 0x367e0000],
        status: 0x0020, tags: 0xffff,
        st80: "00000000000000000000000000000000000000000000000000000000000000000000008a73e3fe3f000000000064f9a0fdbf0000000000e9eefffe3f0000000000000000000000000000000000feec3f",
    },
    Case {
        name: "cockpit_local/direction/alias=8/depth=0", point: false, matrix: 0,
        matrix_index: 4, vector_index: 12, depth: 0,
        input: [0x3eaac7b3, 0x00000000, 0x3f714d69], output: [0x00000000, 0x367e0000, 0x3f6372d7],
        status: 0x0020, tags: 0xffff,
        st80: "0000000000000000000000000000000000000000000000000000000000000000000000e3f9a0fd3f0000000000d772e3fe3f00000000000000feec3f000000000000000000000000000000d772e3fe3f",
    },
    Case {
        name: "cockpit_local/direction/alias=11/depth=0", point: false, matrix: 0,
        matrix_index: 4, vector_index: 15, depth: 0,
        input: [0x3f4c7e10, 0x00000000, 0x00000000], output: [0x00000000, 0x3f40c0cf, 0x3e886b3c],
        status: 0x0020, tags: 0xffff,
        st80: "0000000000000000000000000000000000000000000000000000000000000000000000cfc0c0fe3f000000000000000000000000000000cfc0c0fe3f0000000000000000000000000000003c6b88fd3f",
    },
    Case {
        name: "cockpit_local/direction/alias=14/depth=0", point: false, matrix: 0,
        matrix_index: 4, vector_index: 18, depth: 0,
        input: [0x00000000, 0x3f800000, 0x5a000014], output: [0xbf7fff9b, 0xd92ac78b, 0x59f14d8f],
        status: 0x0020, tags: 0xffff,
        st80: "0000000000000000000000000000009bfffffebf000000000000000000000000000000000000000000000000008f4df1334000000000008bc7aa32c00000000000000000000000000000008f4df13340",
    },
    Case {
        name: "cockpit_world_cpt_a_signed_zero_z/direction/alias=-1/depth=1", point: false, matrix: 1,
        matrix_index: 5, vector_index: 24, depth: 1,
        input: [0x00000000, 0x00000000, 0x3f800000], output: [0xbe5f23ed, 0xbe814be6, 0x3f714d69],
        status: 0x3800, tags: 0x3fff,
        st80: "00000000000000c0ff3f0000000000ed23dffcbf00000000000000000000000000000000000000000000000000694df1fe3f0000000000e64b81fdbf000000000000000000000000000000694df1fe3f",
    },
    Case {
        name: "bunker_local_cpt_b_half_y/direction/alias=-1/depth=2", point: false, matrix: 2,
        matrix_index: 4, vector_index: 24, depth: 2,
        input: [0x00000000, 0x3f800000, 0x00000000], output: [0xbf800000, 0xffc00000, 0x00000000],
        status: 0x3041, tags: 0xcfff,
        st80: "00000000000000a000c00000000000000080ffbf00000000000000c0ffff00000000000000c0ffff0000000000000000000000000000000000c0ffff0000000000000000000000000000000000000000",
    },
    Case {
        name: "bunker_world_cpt_a_signed_zero_z/direction/alias=-1/depth=3", point: false, matrix: 2,
        matrix_index: 5, vector_index: 24, depth: 3,
        input: [0x00000000, 0x00000000, 0x3f800000], output: [0xb2cadf23, 0xffc00000, 0x3f576aa4],
        status: 0x2841, tags: 0xf3ff,
        st80: "00000000000000e00040000000000023dfcae5bf00000000000000c0ffff00000000000000c0ffff0000000000a46ad7fe3f00000000000000c0ffff000000000000000000000000000000a46ad7fe3f",
    },
    Case {
        name: "cancellation/point/alias=-1/depth=0", point: true, matrix: 3,
        matrix_index: 4, vector_index: 24, depth: 0,
        input: [0x3f800000, 0x3f800000, 0x3f800000], output: [0x3f800000, 0x3f800000, 0x3f400000],
        status: 0x0000, tags: 0xffff,
        st80: "00000000000000000000000000000000000000000000000000000080ff3f0000000000000080ff3f000000000000008019400000000000000080ff3f00000000000000c0fe3f00000000000000c0fe3f",
    },
    Case {
        name: "cancellation/point/alias=-1/depth=1", point: true, matrix: 3,
        matrix_index: 4, vector_index: 24, depth: 1,
        input: [0x3f800000, 0x3f800000, 0x3f800000], output: [0x3f800000, 0x3f800000, 0x3f400000],
        status: 0x3800, tags: 0x3fff,
        st80: "00000000000000c0ff3f000000000000000000000000000000000080ff3f0000000000000080ff3f000000000000008019400000000000000080ff3f00000000000000c0fe3f00000000000000c0fe3f",
    },
    Case {
        name: "cancellation/point/alias=-1/depth=3", point: true, matrix: 3,
        matrix_index: 4, vector_index: 24, depth: 3,
        input: [0x3f800000, 0x3f800000, 0x3f800000], output: [0x3f800000, 0xffc00000, 0x3f400000],
        status: 0x2841, tags: 0xf3ff,
        st80: "00000000000000e0004000000000000000c0ffff0000000000000080ff3f00000000000000c0ffff0000000000000080194000000000000000c0ffff00000000000000c0fe3f00000000000000c0fe3f",
    },
    Case {
        name: "special_identity/point/alias=-1/depth=0", point: true, matrix: 4,
        matrix_index: 4, vector_index: 24, depth: 0,
        input: [0x00000000, 0x80000000, 0x80000000], output: [0x00000000, 0x00000000, 0x00000000],
        status: 0x0000, tags: 0xffff,
        st80: "0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
    },
    Case {
        name: "special_identity/point/alias=-1/depth=0", point: true, matrix: 4,
        matrix_index: 4, vector_index: 24, depth: 0,
        input: [0x00000001, 0x80000001, 0x007fffff], output: [0x00000001, 0x80000001, 0x007fffff],
        status: 0x0002, tags: 0xffff,
        st80: "000000000000000000000000000000000000000000000000000000806a3f00000000000000806abf0000000000000000000000000000000000806abf000000000000000000000000000000feffff803f",
    },
    Case {
        name: "special_identity/point/alias=-1/depth=0", point: true, matrix: 4,
        matrix_index: 4, vector_index: 24, depth: 0,
        input: [0x7f7fffff, 0xff7fffff, 0x40000000], output: [0x7f7fffff, 0xff7fffff, 0x40000000],
        status: 0x0000, tags: 0xffff,
        st80: "00000000000000000000000000000000000000000000000000ffffff7e400000000000ffffff7ec0000000000000000000000000000000ffffff7ec00000000000000000000000000000000000800040",
    },
    Case {
        name: "special_identity/point/alias=-1/depth=3", point: true, matrix: 4,
        matrix_index: 4, vector_index: 24, depth: 3,
        input: [0x7f7fffff, 0xff7fffff, 0x40000000], output: [0x7f7fffff, 0xffc00000, 0x40000000],
        status: 0x2841, tags: 0xf3ff,
        st80: "00000000000000e0004000000000000000c0ffff0000000000ffffff7e4000000000000000c0ffff0000000000000000000000000000000000c0ffff0000000000000000000000000000000000800040",
    },
    Case {
        name: "special_identity/point/alias=-1/depth=0", point: true, matrix: 4,
        matrix_index: 4, vector_index: 24, depth: 0,
        input: [0x7fc12345, 0xffc54321, 0x3f800000], output: [0xffc54321, 0xffc54321, 0xffc54321],
        status: 0x0000, tags: 0xffff,
        st80: "0000000000000000000000000000004523c1ff7f00000000002143c5ffff00000000002143c5ffff00000000004523c1ff7f00000000002143c5ffff00000000002143c5ffff00000000002143c5ffff",
    },
    Case {
        name: "special_identity/point/alias=-1/depth=0", point: true, matrix: 4,
        matrix_index: 4, vector_index: 24, depth: 0,
        input: [0x7fa12345, 0xffa54321, 0x80000000], output: [0xffe54321, 0xffe54321, 0xffe54321],
        status: 0x0001, tags: 0xffff,
        st80: "0000000000000000000000000000004523e1ff7f00000000002143e5ffff00000000002143e5ffff00000000004523e1ff7f00000000002143e5ffff00000000002143e5ffff00000000002143e5ffff",
    },
    Case {
        name: "special_identity/point/alias=-1/depth=3", point: true, matrix: 4,
        matrix_index: 4, vector_index: 24, depth: 3,
        input: [0x7fa12345, 0xffa54321, 0x80000000], output: [0xffe54321, 0xffe54321, 0xffe54321],
        status: 0x2841, tags: 0xf3ff,
        st80: "00000000000000e0004000000000000000c0ffff00000000002143e5ffff00000000002143e5ffff00000000004523e1ff7f00000000002143e5ffff00000000002143e5ffff00000000002143e5ffff",
    },
    Case {
        name: "special_identity/point/alias=-1/depth=0", point: true, matrix: 4,
        matrix_index: 4, vector_index: 24, depth: 0,
        input: [0x7f800000, 0xff800000, 0x00000000], output: [0xffc00000, 0xffc00000, 0xffc00000],
        status: 0x0001, tags: 0xffff,
        st80: "0000000000000000000000000000000000c0ffff00000000000000c0ffff00000000000000c0ffff00000000000000c0ffff00000000000000c0ffff00000000000000c0ffff00000000000000c0ffff",
    },
    Case {
        name: "cancellation/direction/alias=-1/depth=0", point: false, matrix: 3,
        matrix_index: 4, vector_index: 24, depth: 0,
        input: [0x3f800000, 0x3f800000, 0x3f800000], output: [0x3f800000, 0x3f800000, 0x3f000000],
        status: 0x0000, tags: 0xffff,
        st80: "000000000000000000000000000000000080ff3f0000000000000080ff3f0000000000000080ff3f000000000000008019c00000000000000080ff3f0000000000000080fe3f0000000000000080fe3f",
    },
    Case {
        name: "cancellation/direction/alias=-1/depth=1", point: false, matrix: 3,
        matrix_index: 4, vector_index: 24, depth: 1,
        input: [0x3f800000, 0x3f800000, 0x3f800000], output: [0x3f800000, 0x3f800000, 0x3f000000],
        status: 0x3800, tags: 0x3fff,
        st80: "00000000000000c0ff3f0000000000000080ff3f0000000000000080ff3f0000000000000080ff3f000000000000008019c00000000000000080ff3f0000000000000080fe3f0000000000000080fe3f",
    },
    Case {
        name: "cancellation/direction/alias=-1/depth=3", point: false, matrix: 3,
        matrix_index: 4, vector_index: 24, depth: 3,
        input: [0x3f800000, 0x3f800000, 0x3f800000], output: [0x3f800000, 0xffc00000, 0x3f000000],
        status: 0x2841, tags: 0xf3ff,
        st80: "00000000000000e000400000000000000080ff3f00000000000000c0ffff00000000000000c0ffff000000000000008019c000000000000000c0ffff0000000000000080fe3f0000000000000080fe3f",
    },
    Case {
        name: "special_identity/direction/alias=-1/depth=0", point: false, matrix: 4,
        matrix_index: 4, vector_index: 24, depth: 0,
        input: [0x00000000, 0x80000000, 0x80000000], output: [0x00000000, 0x00000000, 0x00000000],
        status: 0x0000, tags: 0xffff,
        st80: "0000000000000000000000000000000000000000000000000000000000800000000000000000000000000000000000000080000000000000000000000000000000000000008000000000000000000000",
    },
    Case {
        name: "special_identity/direction/alias=-1/depth=0", point: false, matrix: 4,
        matrix_index: 4, vector_index: 24, depth: 0,
        input: [0x00000001, 0x80000001, 0x007fffff], output: [0x00000001, 0x80000001, 0x007fffff],
        status: 0x0002, tags: 0xffff,
        st80: "0000000000000000000000000000000000806a3f00000000000000806abf00000000000000806abf0000000000feffff803f00000000000000806abf000000000000000000800000000000feffff803f",
    },
    Case {
        name: "special_identity/direction/alias=-1/depth=0", point: false, matrix: 4,
        matrix_index: 4, vector_index: 24, depth: 0,
        input: [0x7f7fffff, 0xff7fffff, 0x40000000], output: [0x7f7fffff, 0xff7fffff, 0x40000000],
        status: 0x0000, tags: 0xffff,
        st80: "000000000000000000000000000000ffffff7e400000000000ffffff7ec00000000000ffffff7ec0000000000000008000400000000000ffffff7ec00000000000000000008000000000000000800040",
    },
    Case {
        name: "special_identity/direction/alias=-1/depth=3", point: false, matrix: 4,
        matrix_index: 4, vector_index: 24, depth: 3,
        input: [0x7f7fffff, 0xff7fffff, 0x40000000], output: [0x7f7fffff, 0xffc00000, 0x40000000],
        status: 0x2841, tags: 0xf3ff,
        st80: "00000000000000e000400000000000ffffff7e4000000000000000c0ffff00000000000000c0ffff0000000000000080004000000000000000c0ffff0000000000000000008000000000000000800040",
    },
    Case {
        name: "special_identity/direction/alias=-1/depth=0", point: false, matrix: 4,
        matrix_index: 4, vector_index: 24, depth: 0,
        input: [0x7fc12345, 0xffc54321, 0x3f800000], output: [0xffc54321, 0xffc54321, 0xffc54321],
        status: 0x0000, tags: 0xffff,
        st80: "0000000000000000000000000000002143c5ffff00000000002143c5ffff00000000002143c5ffff0000000000000080ff3f00000000002143c5ffff00000000002143c5ffff00000000002143c5ffff",
    },
    Case {
        name: "special_identity/direction/alias=-1/depth=0", point: false, matrix: 4,
        matrix_index: 4, vector_index: 24, depth: 0,
        input: [0x7fa12345, 0xffa54321, 0x80000000], output: [0xffe54321, 0xffe54321, 0xffe54321],
        status: 0x0001, tags: 0xffff,
        st80: "0000000000000000000000000000002143e5ffff00000000002143e5ffff00000000002143e5ffff0000000000000000008000000000002143e5ffff00000000002143e5ffff00000000002143e5ffff",
    },
    Case {
        name: "special_identity/direction/alias=-1/depth=3", point: false, matrix: 4,
        matrix_index: 4, vector_index: 24, depth: 3,
        input: [0x7fa12345, 0xffa54321, 0x80000000], output: [0xffe54321, 0xffc00000, 0xffe54321],
        status: 0x2841, tags: 0xf3ff,
        st80: "00000000000000e0004000000000002143e5ffff00000000000000c0ffff00000000000000c0ffff0000000000000000008000000000000000c0ffff00000000002143e5ffff00000000002143e5ffff",
    },
    Case {
        name: "special_identity/direction/alias=-1/depth=0", point: false, matrix: 4,
        matrix_index: 4, vector_index: 24, depth: 0,
        input: [0x7f800000, 0xff800000, 0x00000000], output: [0xffc00000, 0xffc00000, 0xffc00000],
        status: 0x0001, tags: 0xffff,
        st80: "0000000000000000000000000000000000c0ffff0000000000000080ffff00000000000000c0ffff0000000000000000000000000000000000c0ffff00000000000000c0ffff00000000000000c0ffff",
    },
    Case {
        name: "special_matrix/point/alias=-2/depth=0", point: true, matrix: 5,
        matrix_index: 5, vector_index: 25, depth: 0,
        input: [0x3f800000, 0x3f800000, 0x3f800000], output: [0xffe54321, 0xff800000, 0xffc54321],
        status: 0x0023, tags: 0xffff,
        st80: "0000000000000000000000000000000000806abf00000000002143e5ffff0000000000fcffff803f0000000000000080ff7f0000000000000080ffff00000000000000806a3f00000000002143c5ffff",
    },
    Case {
        name: "special_matrix/point/alias=-2/depth=3", point: true, matrix: 5,
        matrix_index: 5, vector_index: 25, depth: 3,
        input: [0x3f800000, 0x3f800000, 0x3f800000], output: [0xffe54321, 0xffc00000, 0xffc54321],
        status: 0x2843, tags: 0xf3ff,
        st80: "00000000000000e0004000000000000000c0ffff00000000002143e5ffff00000000000000c0ffff0000000000000080ff7f00000000000000c0ffff00000000000000806a3f00000000002143c5ffff",
    },
    Case {
        name: "special_matrix/point/alias=-2/depth=0", point: true, matrix: 5,
        matrix_index: 5, vector_index: 25, depth: 0,
        input: [0x7f7fffff, 0xff7fffff, 0x40000000], output: [0xffe54321, 0xff800000, 0xffc54321],
        status: 0x0023, tags: 0xffff,
        st80: "000000000000000000000000000000ffffffe9bf00000000002143e5ffff0000000000ffffff00c00000000000000080ff7f0000000000000080ffff00000000000000806a3f00000000002143c5ffff",
    },
    Case {
        name: "special_matrix/point/alias=-2/depth=3", point: true, matrix: 5,
        matrix_index: 5, vector_index: 25, depth: 3,
        input: [0x7f7fffff, 0xff7fffff, 0x40000000], output: [0xffe54321, 0xffc00000, 0xffc54321],
        status: 0x2863, tags: 0xf3ff,
        st80: "00000000000000e0004000000000000000c0ffff00000000002143e5ffff00000000000000c0ffff0000000000000080ff7f00000000000000c0ffff00000000000000806a3f00000000002143c5ffff",
    },
    Case {
        name: "special_matrix/point/alias=-2/depth=0", point: true, matrix: 5,
        matrix_index: 5, vector_index: 25, depth: 0,
        input: [0x7fa12345, 0xffa54321, 0x80000000], output: [0xffe54321, 0xffe54321, 0xffe54321],
        status: 0x0003, tags: 0xffff,
        st80: "0000000000000000000000000000004523e1ff7f00000000002143e5ffff00000000002143e5ffff00000000004523e1ff7f00000000002143e5ffff00000000002143e5ffff00000000002143e5ffff",
    },
    Case {
        name: "special_matrix/point/alias=-2/depth=3", point: true, matrix: 5,
        matrix_index: 5, vector_index: 25, depth: 3,
        input: [0x7fa12345, 0xffa54321, 0x80000000], output: [0xffe54321, 0xffe54321, 0xffe54321],
        status: 0x2843, tags: 0xf3ff,
        st80: "00000000000000e0004000000000000000c0ffff00000000002143e5ffff00000000002143e5ffff00000000004523e1ff7f00000000002143e5ffff00000000002143e5ffff00000000002143e5ffff",
    },
    Case {
        name: "special_matrix/point/alias=-2/depth=0", point: true, matrix: 6,
        matrix_index: 5, vector_index: 25, depth: 0,
        input: [0x3f800000, 0x3f800000, 0x3f800000], output: [0x3f800000, 0x3f800000, 0x3f800000],
        status: 0x0000, tags: 0xffff,
        st80: "00000000000000000000000000000000000000000000000000000080ff3f0000000000000080ff3f000000000000000000000000000000000080ff3f000000000000000000000000000000000080ff3f",
    },
    Case {
        name: "special_matrix/point/alias=-2/depth=3", point: true, matrix: 6,
        matrix_index: 5, vector_index: 25, depth: 3,
        input: [0x3f800000, 0x3f800000, 0x3f800000], output: [0x3f800000, 0xffc00000, 0x3f800000],
        status: 0x2841, tags: 0xf3ff,
        st80: "00000000000000e0004000000000000000c0ffff0000000000000080ff3f00000000000000c0ffff0000000000000000000000000000000000c0ffff000000000000000000000000000000000080ff3f",
    },
    Case {
        name: "special_matrix/point/alias=-2/depth=0", point: true, matrix: 6,
        matrix_index: 5, vector_index: 25, depth: 0,
        input: [0x7f7fffff, 0xff7fffff, 0x40000000], output: [0x7f7fffff, 0xff7fffff, 0x40000000],
        status: 0x0000, tags: 0xffff,
        st80: "00000000000000000000000000000000000000000000000000ffffff7e400000000000ffffff7ec0000000000000000000000000000000ffffff7ec00000000000000000000000000000000000800040",
    },
    Case {
        name: "special_matrix/point/alias=-2/depth=3", point: true, matrix: 6,
        matrix_index: 5, vector_index: 25, depth: 3,
        input: [0x7f7fffff, 0xff7fffff, 0x40000000], output: [0x7f7fffff, 0xffc00000, 0x40000000],
        status: 0x2841, tags: 0xf3ff,
        st80: "00000000000000e0004000000000000000c0ffff0000000000ffffff7e4000000000000000c0ffff0000000000000000000000000000000000c0ffff0000000000000000000000000000000000800040",
    },
    Case {
        name: "special_matrix/point/alias=-2/depth=0", point: true, matrix: 6,
        matrix_index: 5, vector_index: 25, depth: 0,
        input: [0x7fa12345, 0xffa54321, 0x80000000], output: [0xffe54321, 0xffe54321, 0xffe54321],
        status: 0x0001, tags: 0xffff,
        st80: "0000000000000000000000000000004523e1ff7f00000000002143e5ffff00000000002143e5ffff00000000004523e1ff7f00000000002143e5ffff00000000002143e5ffff00000000002143e5ffff",
    },
    Case {
        name: "special_matrix/point/alias=-2/depth=3", point: true, matrix: 6,
        matrix_index: 5, vector_index: 25, depth: 3,
        input: [0x7fa12345, 0xffa54321, 0x80000000], output: [0xffe54321, 0xffe54321, 0xffe54321],
        status: 0x2841, tags: 0xf3ff,
        st80: "00000000000000e0004000000000000000c0ffff00000000002143e5ffff00000000002143e5ffff00000000004523e1ff7f00000000002143e5ffff00000000002143e5ffff00000000002143e5ffff",
    },
    Case {
        name: "special_matrix/direction/alias=-2/depth=0", point: false, matrix: 5,
        matrix_index: 5, vector_index: 25, depth: 0,
        input: [0x3f800000, 0x3f800000, 0x3f800000], output: [0xffe54321, 0x7f7fffff, 0xffc54321],
        status: 0x0023, tags: 0xffff,
        st80: "0000000000000000000000000000002143e5ffff0000000000feffff803f0000000000fcffff803f00000000002143c5ffff0000000000ffffff7e400000000000000000008000000000002143c5ffff",
    },
    Case {
        name: "special_matrix/direction/alias=-2/depth=3", point: false, matrix: 5,
        matrix_index: 5, vector_index: 25, depth: 3,
        input: [0x3f800000, 0x3f800000, 0x3f800000], output: [0xffe54321, 0xffc00000, 0xffc54321],
        status: 0x2843, tags: 0xf3ff,
        st80: "00000000000000e0004000000000002143e5ffff00000000000000c0ffff00000000000000c0ffff00000000002143c5ffff00000000000000c0ffff0000000000000000008000000000002143c5ffff",
    },
    Case {
        name: "special_matrix/direction/alias=-2/depth=0", point: false, matrix: 5,
        matrix_index: 5, vector_index: 25, depth: 0,
        input: [0x7f7fffff, 0xff7fffff, 0x40000000], output: [0xffe54321, 0x7f800000, 0xffc54321],
        status: 0x002b, tags: 0xffff,
        st80: "0000000000000000000000000000002143e5ffff0000000000fdffff00c00000000000ffffff00c000000000002143c5ffff0000000000ffffff7f400000000000000000000000000000002143c5ffff",
    },
    Case {
        name: "special_matrix/direction/alias=-2/depth=3", point: false, matrix: 5,
        matrix_index: 5, vector_index: 25, depth: 3,
        input: [0x7f7fffff, 0xff7fffff, 0x40000000], output: [0xffe54321, 0xffc00000, 0xffc54321],
        status: 0x2843, tags: 0xf3ff,
        st80: "00000000000000e0004000000000002143e5ffff00000000000000c0ffff00000000000000c0ffff00000000002143c5ffff00000000000000c0ffff0000000000000000000000000000002143c5ffff",
    },
    Case {
        name: "special_matrix/direction/alias=-2/depth=0", point: false, matrix: 5,
        matrix_index: 5, vector_index: 25, depth: 0,
        input: [0x7fa12345, 0xffa54321, 0x80000000], output: [0xffe54321, 0xffe54321, 0xffe54321],
        status: 0x0003, tags: 0xffff,
        st80: "0000000000000000000000000000002143e5ffff00000000002143e5ffff00000000002143e5ffff00000000002143c5ffff00000000002143e5ffff00000000002143e5ffff00000000002143e5ffff",
    },
    Case {
        name: "special_matrix/direction/alias=-2/depth=3", point: false, matrix: 5,
        matrix_index: 5, vector_index: 25, depth: 3,
        input: [0x7fa12345, 0xffa54321, 0x80000000], output: [0xffe54321, 0xffc00000, 0xffe54321],
        status: 0x2843, tags: 0xf3ff,
        st80: "00000000000000e0004000000000002143e5ffff00000000000000c0ffff00000000000000c0ffff00000000002143c5ffff00000000000000c0ffff00000000002143e5ffff00000000002143e5ffff",
    },
    Case {
        name: "special_matrix/direction/alias=-2/depth=0", point: false, matrix: 6,
        matrix_index: 5, vector_index: 25, depth: 0,
        input: [0x3f800000, 0x3f800000, 0x3f800000], output: [0x3f800000, 0x3f800000, 0x3f800000],
        status: 0x0000, tags: 0xffff,
        st80: "000000000000000000000000000000000080ff3f0000000000000080ff3f0000000000000080ff3f0000000000000080ff3f0000000000000080ff3f000000000000000000000000000000000080ff3f",
    },
    Case {
        name: "special_matrix/direction/alias=-2/depth=3", point: false, matrix: 6,
        matrix_index: 5, vector_index: 25, depth: 3,
        input: [0x3f800000, 0x3f800000, 0x3f800000], output: [0x3f800000, 0xffc00000, 0x3f800000],
        status: 0x2841, tags: 0xf3ff,
        st80: "00000000000000e000400000000000000080ff3f00000000000000c0ffff00000000000000c0ffff0000000000000080ff3f00000000000000c0ffff000000000000000000000000000000000080ff3f",
    },
    Case {
        name: "special_matrix/direction/alias=-2/depth=0", point: false, matrix: 6,
        matrix_index: 5, vector_index: 25, depth: 0,
        input: [0x7f7fffff, 0xff7fffff, 0x40000000], output: [0x7f7fffff, 0xff7fffff, 0x40000000],
        status: 0x0000, tags: 0xffff,
        st80: "000000000000000000000000000000ffffff7e400000000000ffffff7ec00000000000ffffff7ec0000000000000008000400000000000ffffff7ec00000000000000000008000000000000000800040",
    },
    Case {
        name: "special_matrix/direction/alias=-2/depth=3", point: false, matrix: 6,
        matrix_index: 5, vector_index: 25, depth: 3,
        input: [0x7f7fffff, 0xff7fffff, 0x40000000], output: [0x7f7fffff, 0xffc00000, 0x40000000],
        status: 0x2841, tags: 0xf3ff,
        st80: "00000000000000e000400000000000ffffff7e4000000000000000c0ffff00000000000000c0ffff0000000000000080004000000000000000c0ffff0000000000000000008000000000000000800040",
    },
    Case {
        name: "special_matrix/direction/alias=-2/depth=0", point: false, matrix: 6,
        matrix_index: 5, vector_index: 25, depth: 0,
        input: [0x7fa12345, 0xffa54321, 0x80000000], output: [0xffe54321, 0xffe54321, 0xffe54321],
        status: 0x0001, tags: 0xffff,
        st80: "0000000000000000000000000000002143e5ffff00000000002143e5ffff00000000002143e5ffff0000000000000000008000000000002143e5ffff00000000002143e5ffff00000000002143e5ffff",
    },
    Case {
        name: "special_matrix/direction/alias=-2/depth=3", point: false, matrix: 6,
        matrix_index: 5, vector_index: 25, depth: 3,
        input: [0x7fa12345, 0xffa54321, 0x80000000], output: [0xffe54321, 0xffc00000, 0xffe54321],
        status: 0x2841, tags: 0xf3ff,
        st80: "00000000000000e0004000000000002143e5ffff00000000000000c0ffff00000000000000c0ffff0000000000000000008000000000000000c0ffff00000000002143e5ffff00000000002143e5ffff",
    },
];

fn decode_st80(text: &str) -> [[u8; 10]; 8] {
    assert_eq!(text.len(), 160);
    std::array::from_fn(|slot| {
        std::array::from_fn(|byte| {
            let offset = (slot * 10 + byte) * 2;
            u8::from_str_radix(&text[offset..offset + 2], 16).unwrap()
        })
    })
}

fn store_words(memory: &mut [u8], word_index: usize, words: &[u32]) {
    for (i, word) in words.iter().enumerate() {
        let offset = (word_index + i) * 4;
        memory[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
    }
}

#[test]
fn native_transforms_match_memory_and_full_x87_state() {
    const SEEDS: [[u8; 10]; 3] = [
        [0, 0, 0, 0, 0, 0, 0, 0xc0, 0xff, 0x3f],
        [0, 0, 0, 0, 0, 0, 0, 0xa0, 0x00, 0xc0],
        [0, 0, 0, 0, 0, 0, 0, 0xe0, 0x00, 0x40],
    ];
    for case in CASES {
        let mut memory = [0_u8; 40 * 4];
        for i in 0..40 {
            store_words(&mut memory, i, &[0x5a000000 + i as u32]);
        }
        store_words(&mut memory, case.matrix_index, &MATRICES[case.matrix]);
        store_words(&mut memory, case.vector_index, &case.input);
        let mut expected = memory;
        store_words(&mut expected, case.vector_index, &case.output);
        let mut stack = X87Stack::EMPTY;
        for seed in &SEEDS[..case.depth] {
            stack.fld_m80(*seed);
        }
        let (status, tags, st80) = BEFORE[case.depth];
        assert_eq!(stack.status, status, "{} before SW", case.name);
        assert_eq!(stack.tags, tags, "{} before TW", case.name);
        assert_eq!(stack.st, decode_st80(st80), "{} before ST", case.name);
        // Separate operands apply only where the input did not alias the matrix.
        if case.vector_index + 3 <= case.matrix_index || case.matrix_index + 12 <= case.vector_index
        {
            let matrix = MATRICES[case.matrix][..12].try_into().unwrap();
            let mut vector = case.input;
            let mut typed = stack;
            if case.point {
                super::transform_point_23fc0(matrix, &mut vector, &mut typed);
            } else {
                super::transform_direction_240a0(matrix, &mut vector, &mut typed);
            }
            assert_eq!(vector, case.output, "{} typed vector", case.name);
            assert_eq!(typed.status, case.status, "{} typed SW", case.name);
            assert_eq!(typed.tags, case.tags, "{} typed TW", case.name);
            assert_eq!(typed.st, decode_st80(case.st80), "{} typed ST", case.name);
        }
        let matrix = (case.matrix_index * 4) as u32;
        let vector = (case.vector_index * 4) as u32;
        if case.point {
            transform_23fc0(&mut memory, matrix, vector, &mut stack);
        } else {
            transform_240a0(&mut memory, matrix, vector, &mut stack);
        }
        assert_eq!(memory, expected, "{} memory", case.name);
        assert_eq!(stack.status, case.status, "{} after SW", case.name);
        assert_eq!(stack.tags, case.tags, "{} after TW", case.name);
        assert_eq!(stack.st, decode_st80(case.st80), "{} after ST", case.name);
    }
}

#[test]
fn invalid_ranges_fail_before_x87_or_memory_changes() {
    for (matrix, vector) in [(17, 0), (0, 53), (u32::MAX, 0), (0, u32::MAX)] {
        for point in [false, true] {
            let mut memory = [0x5a_u8; 64];
            let before = memory;
            let mut stack = X87Stack::EMPTY;
            stack.fld_m32(0x3fc00000);
            let old_stack = stack;
            let error = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if point {
                    transform_23fc0(&mut memory, matrix, vector, &mut stack);
                } else {
                    transform_240a0(&mut memory, matrix, vector, &mut stack);
                }
            }));
            assert!(error.is_err());
            assert_eq!(memory, before);
            assert_eq!(stack, old_stack);
        }
    }
}
