use crate::{ai, behavior, control, effect, oracle::compare_abi, Real, X87Stack};

type Dispatch = fn(&mut [u8; 44], &mut X87Stack, u32) -> (u32, Option<(u32, u32)>);

// GOG module hashes are recorded in docs/reference/original-binaries.md.
const MODULES: [(&str, u32, Dispatch); 4] = [
    ("ai.dll", 0x31c07, ai::division::fdiv_dispatch),
    ("Behavior.dll", 0x55457, behavior::division::fdiv_dispatch),
    ("Control.dll", 0x37e27, control::division::fdiv_dispatch),
    ("Effect.dll", 0x19bc7, effect::division::fdiv_dispatch),
];

const PACKET_SIZE: usize = 144;
const FRAME_SIZE: usize = 44;
const ACCESS_VIOLATION: u32 = 0xc000_0005;

struct Input {
    eax_base: u32,
    status: u16,
    tags: u16,
    st: [u8; 8],
}

struct Capture {
    eax: u32,
    status: u16,
    tags: u16,
    frame_stores: [u8; 3],
    st: [u8; 8],
    exception_offset: u16,
    stored_control_words: bool,
}

const fn capture(
    eax: u32,
    status: u16,
    tags: u16,
    frame_stores: [u8; 3],
    st: [u8; 8],
    exception_offset: u16,
    stored_control_words: bool,
) -> Capture {
    Capture {
        eax,
        status,
        tags,
        frame_stores,
        st,
        exception_offset,
        stored_control_words,
    }
}

// Encodings shared by the input stacks, frame stores and saved output stacks.
// Entry 0 is the frame sentinel as a ten-byte value.
const REALS: [u128; 48] = [
    0xa5a5_a5a5_a5a5_a5a5_a5a5,
    0x4000_c000_0000_0000_0000,
    0x4000_8000_0000_0000_0000,
    0xc001_a000_0000_0000_0000,
    0x3fff_8f00_0000_0000_0000,
    0x3ffe_8000_0000_0000_0000,
    0xc002_e000_0000_0000_0000,
    0x0000_4780_0000_0000_0000,
    0x4001_c000_0000_0000_0000,
    0x0000_0000_0000_0000_0000,
    0x8000_0000_0000_0000_0000,
    0x7fff_8000_0000_0000_0000,
    0x7fff_c000_0000_0000_0123,
    0x7fff_8000_0000_0000_0001,
    0x0000_0000_0000_0000_0001,
    0x3fff_0000_0000_0000_0001,
    0x3fff_8000_0000_0000_0000,
    0x4000_a000_0000_0000_0000,
    0x4003_a000_0000_0000_0000,
    0x3ffe_ffff_ffff_ffff_ffff,
    0x3fff_c000_0000_0000_0000,
    0x3ffe_aaaa_ab00_0000_0000,
    0xbffe_9999_9a00_0000_0000,
    0xbfff_d555_5500_0000_0000,
    0x4000_abdc_3200_0000_0000,
    0x3ffd_beaa_ab00_0000_0000,
    0x3fff_8610_0000_0000_0000,
    0x3ffc_aaaa_ab00_0000_0000,
    0xbffc_db6d_b700_0000_0000,
    0xc001_9555_5500_0000_0000,
    0x003f_8f00_0000_0000_0000,
    0x0000_17d5_5500_0000_0000,
    0x0000_4308_0000_0000_0000,
    0xffff_c000_0000_0000_0000,
    0x7fff_c000_0000_0000_0001,
    0x0001_8000_0000_0000_0000,
    0x3fff_a000_0000_0000_0000,
    0x3ffe_cccc_cd00_0000_0000,
    0x0000_0bea_ab00_0000_0000,
    0xbffd_db6d_b700_0000_0000,
    0xc000_9555_5500_0000_0000,
    0x4002_c000_0000_0000_0000,
    0x3ffb_aaaa_ab00_0000_0000,
    0x4001_abdc_3200_0000_0000,
    0x3ffc_beaa_ab00_0000_0000,
    0xbfff_9999_9a00_0000_0000,
    0xbffe_d555_5500_0000_0000,
    0x3ffd_aaaa_ab00_0000_0000,
];

// Each input stack runs all 64 selectors. The high EAX bits differ by group.
#[rustfmt::skip]
const INPUTS: [Input; 4] = [
    // Full stack, TOP=0, with a subnormal operand.
    Input { eax_base: 0xabcde000, status: 0x0000, tags: 0x0000, st: [ 1,  2,  3,  4,  5,  6,  7,  8] },
    // Full stack with zeros, infinity, NaNs, a subnormal and an unsupported encoding.
    Input { eax_base: 0x00000000, status: 0x4004, tags: 0x0000, st: [ 9, 10, 11, 12, 13, 14, 15, 16] },
    // Only ST(0) and ST(1) are occupied, TOP=6, with the precision exception flag set.
    Input { eax_base: 0xf0000000, status: 0x3020, tags: 0x0fff, st: [17,  2, 16,  4,  8, 18, 19,  1] },
    // Full stack with the first group's registers reversed, TOP=1.
    Input { eax_base: 0x80000000, status: 0x0800, tags: 0x0000, st: [ 8,  7,  6,  5,  4,  3,  2,  1] },
];

// All four DLLs yielded the same 256 records. Each group is in selector order.
// Values in brackets index REALS. Frame stores are at byte offsets 0, 12 and 32.
// The exception offset is zero for a normal return. The two control-word stores
// are 0x007f at byte 24 and 0x0000037f at byte 28 when the final flag is true.
#[rustfmt::skip]
const CAPTURES: [[Capture; 64]; 4] = [
    [
        // Full stack, TOP=0, with a subnormal operand.
        capture(0x00000000, 0x0000, 0x2000, [ 0,  0,  0], [16,  2,  3,  4,  5,  6,  7,  8], 0x000, false), // 0
        capture(0x00000001, 0x0000, 0x2000, [ 0,  0,  0], [ 1,  2,  3,  4,  5,  6,  7,  8], 0x016, false), // 1
        capture(0x00000002, 0x0000, 0x2000, [ 0,  0,  0], [16,  2,  3,  4,  5,  6,  7,  8], 0x000, false), // 2
        capture(0x00000003, 0x0000, 0x2000, [ 0,  0,  0], [ 1,  2,  3,  4,  5,  6,  7,  8], 0x021, false), // 3
        capture(0x00000004, 0x0000, 0x2000, [ 0,  0,  0], [16,  2,  3,  4,  5,  6,  7,  8], 0x000, false), // 4
        capture(0x00000005, 0x0800, 0x2003, [ 0,  0,  0], [ 2,  3,  4,  5,  6,  7,  8, 16], 0x000, false), // 5
        capture(0x00000006, 0x0000, 0x2000, [ 0,  0,  0], [16,  2,  3,  4,  5,  6,  7,  8], 0x000, false), // 6
        capture(0x00000007, 0x0800, 0x2003, [ 0,  0,  0], [ 2,  3,  4,  5,  6,  7,  8, 16], 0x000, false), // 7
        capture(0x0e000000, 0x0000, 0x2000, [ 2,  1,  2], [20,  2,  3,  4,  5,  6,  7,  8], 0x000, false), // 8
        capture(0x00000009, 0x0000, 0x2000, [ 0,  0,  0], [ 1,  2,  3,  4,  5,  6,  7,  8], 0x05a, false), // 9
        capture(0x8e000000, 0x0020, 0x2000, [ 1,  2,  0], [21,  2,  3,  4,  5,  6,  7,  8], 0x000, false), // 10
        capture(0x0000000b, 0x0000, 0x2000, [ 0,  0,  0], [ 1,  2,  3,  4,  5,  6,  7,  8], 0x075, false), // 11
        capture(0x8e000000, 0x0020, 0x2000, [ 1,  2,  1], [ 1, 21,  3,  4,  5,  6,  7,  8], 0x000, false), // 12
        capture(0x8e000000, 0x0a20, 0x2003, [ 1,  2,  0], [21,  3,  4,  5,  6,  7,  8,  1], 0x000, false), // 13
        capture(0x0e000000, 0x0000, 0x2000, [ 2,  1,  0], [ 1, 20,  3,  4,  5,  6,  7,  8], 0x000, false), // 14
        capture(0x0e000000, 0x0800, 0x2003, [ 2,  1,  0], [20,  3,  4,  5,  6,  7,  8,  2], 0x000, false), // 15
        capture(0x4e000000, 0x0020, 0x2000, [ 3,  1,  3], [22,  2,  3,  4,  5,  6,  7,  8], 0x000, false), // 16
        capture(0x00000011, 0x0000, 0x2000, [ 0,  0,  0], [ 1,  2,  3,  4,  5,  6,  7,  8], 0x0ea, false), // 17
        capture(0x8e000000, 0x0020, 0x2000, [ 1,  3,  0], [23,  2,  3,  4,  5,  6,  7,  8], 0x000, false), // 18
        capture(0x00000013, 0x0000, 0x2000, [ 0,  0,  0], [ 1,  2,  3,  4,  5,  6,  7,  8], 0x109, false), // 19
        capture(0x8e000000, 0x0020, 0x2000, [ 1,  3,  1], [ 1,  2, 23,  4,  5,  6,  7,  8], 0x000, false), // 20
        capture(0x8e000000, 0x0820, 0x2003, [ 1,  3,  0], [ 2, 23,  4,  5,  6,  7,  8,  1], 0x000, false), // 21
        capture(0x4e000000, 0x0020, 0x2000, [ 3,  1,  0], [ 1,  2, 22,  4,  5,  6,  7,  8], 0x000, false), // 22
        capture(0x4e000000, 0x0820, 0x2003, [ 3,  1,  0], [ 2, 22,  4,  5,  6,  7,  8,  3], 0x000, false), // 23
        capture(0x00004000, 0x0020, 0x2000, [ 4,  1,  4], [24,  2,  3,  4,  5,  6,  7,  8], 0x000, true), // 24
        capture(0x00000019, 0x0000, 0x2000, [ 0,  0,  0], [ 1,  2,  3,  4,  5,  6,  7,  8], 0x18e, false), // 25
        capture(0x8e000000, 0x0020, 0x2000, [ 1,  4,  0], [25,  2,  3,  4,  5,  6,  7,  8], 0x000, false), // 26
        capture(0x0000001b, 0x0000, 0x2000, [ 0,  0,  0], [ 1,  2,  3,  4,  5,  6,  7,  8], 0x1ad, false), // 27
        capture(0x8e000000, 0x0020, 0x2000, [ 1,  4,  1], [ 1,  2,  3, 25,  5,  6,  7,  8], 0x000, false), // 28
        capture(0x8e000000, 0x0820, 0x2003, [ 1,  4,  0], [ 2,  3, 25,  5,  6,  7,  8,  1], 0x000, false), // 29
        capture(0x00004000, 0x0020, 0x2000, [ 4,  1,  0], [ 1,  2,  3, 24,  5,  6,  7,  8], 0x000, true), // 30
        capture(0x00004000, 0x0820, 0x2003, [ 4,  1,  0], [ 2,  3, 24,  5,  6,  7,  8, 26], 0x000, true), // 31
        capture(0x0e000000, 0x0000, 0x2000, [ 5,  1,  5], [ 8,  2,  3,  4,  5,  6,  7,  8], 0x000, false), // 32
        capture(0x00000021, 0x0000, 0x2000, [ 0,  0,  0], [ 1,  2,  3,  4,  5,  6,  7,  8], 0x232, false), // 33
        capture(0x8e000000, 0x0020, 0x2000, [ 1,  5,  0], [27,  2,  3,  4,  5,  6,  7,  8], 0x000, false), // 34
        capture(0x00000023, 0x0000, 0x2000, [ 0,  0,  0], [ 1,  2,  3,  4,  5,  6,  7,  8], 0x251, false), // 35
        capture(0x8e000000, 0x0020, 0x2000, [ 1,  5,  1], [ 1,  2,  3,  4, 27,  6,  7,  8], 0x000, false), // 36
        capture(0x8e000000, 0x0820, 0x2003, [ 1,  5,  0], [ 2,  3,  4, 27,  6,  7,  8,  1], 0x000, false), // 37
        capture(0x0e000000, 0x0000, 0x2000, [ 5,  1,  0], [ 1,  2,  3,  4,  8,  6,  7,  8], 0x000, false), // 38
        capture(0x0e000000, 0x0800, 0x2003, [ 5,  1,  0], [ 2,  3,  4,  8,  6,  7,  8,  5], 0x000, false), // 39
        capture(0xce000000, 0x0020, 0x2000, [ 6,  1,  6], [28,  2,  3,  4,  5,  6,  7,  8], 0x000, false), // 40
        capture(0x00000029, 0x0000, 0x2000, [ 0,  0,  0], [ 1,  2,  3,  4,  5,  6,  7,  8], 0x2d6, false), // 41
        capture(0x8e000000, 0x0020, 0x2000, [ 1,  6,  0], [29,  2,  3,  4,  5,  6,  7,  8], 0x000, false), // 42
        capture(0x0000002b, 0x0000, 0x2000, [ 0,  0,  0], [ 1,  2,  3,  4,  5,  6,  7,  8], 0x2f5, false), // 43
        capture(0x8e000000, 0x0020, 0x2000, [ 1,  6,  1], [ 1,  2,  3,  4,  5, 29,  7,  8], 0x000, false), // 44
        capture(0x8e000000, 0x0820, 0x2003, [ 1,  6,  0], [ 2,  3,  4,  5, 29,  7,  8,  1], 0x000, false), // 45
        capture(0xce000000, 0x0020, 0x2000, [ 6,  1,  0], [ 1,  2,  3,  4,  5, 28,  7,  8], 0x000, false), // 46
        capture(0xce000000, 0x0820, 0x2003, [ 6,  1,  0], [ 2,  3,  4,  5, 28,  7,  8,  6], 0x000, false), // 47
        capture(0x00004000, 0x002a, 0x2002, [30,  1,  7], [11,  2,  3,  4,  5,  6,  7,  8], 0x000, true), // 48
        capture(0x00000031, 0x0000, 0x2000, [ 0,  0,  0], [ 1,  2,  3,  4,  5,  6,  7,  8], 0x37a, false), // 49
        capture(0x8e000000, 0x0032, 0x2002, [ 1,  7,  0], [31,  2,  3,  4,  5,  6,  7,  8], 0x000, false), // 50
        capture(0x00000033, 0x0000, 0x2000, [ 0,  0,  0], [ 1,  2,  3,  4,  5,  6,  7,  8], 0x399, false), // 51
        capture(0x8e000000, 0x0032, 0x2000, [ 1,  7,  1], [ 1,  2,  3,  4,  5,  6, 31,  8], 0x000, false), // 52
        capture(0x8e000000, 0x0832, 0x2003, [ 1,  7,  0], [ 2,  3,  4,  5,  6, 31,  8,  1], 0x000, false), // 53
        capture(0x00004000, 0x002a, 0x2000, [30,  1,  0], [ 1,  2,  3,  4,  5,  6, 11,  8], 0x000, true), // 54
        capture(0x00004000, 0x082a, 0x2003, [30,  1,  0], [ 2,  3,  4,  5,  6, 11,  8, 32], 0x000, true), // 55
        capture(0x8e000000, 0x0000, 0x2000, [ 8,  1,  8], [ 5,  2,  3,  4,  5,  6,  7,  8], 0x000, false), // 56
        capture(0x00000039, 0x0000, 0x2000, [ 0,  0,  0], [ 1,  2,  3,  4,  5,  6,  7,  8], 0x41e, false), // 57
        capture(0x8e000000, 0x0000, 0x2000, [ 1,  8,  0], [ 2,  2,  3,  4,  5,  6,  7,  8], 0x000, false), // 58
        capture(0x0000003b, 0x0000, 0x2000, [ 0,  0,  0], [ 1,  2,  3,  4,  5,  6,  7,  8], 0x43d, false), // 59
        capture(0x8e000000, 0x0000, 0x2000, [ 1,  8,  1], [ 1,  2,  3,  4,  5,  6,  7,  2], 0x000, false), // 60
        capture(0x8e000000, 0x0800, 0x2003, [ 1,  8,  0], [ 2,  3,  4,  5,  6,  7,  2,  1], 0x000, false), // 61
        capture(0x8e000000, 0x0000, 0x2000, [ 8,  1,  0], [ 1,  2,  3,  4,  5,  6,  7,  5], 0x000, false), // 62
        capture(0x8e000000, 0x0800, 0x2003, [ 8,  1,  0], [ 2,  3,  4,  5,  6,  7,  5,  8], 0x000, false), // 63
    ],
    [
        // Full stack with zeros, infinity, NaNs, a subnormal and an unsupported encoding.
        capture(0x00000000, 0x4005, 0x2aa6, [ 0,  0,  0], [33, 10, 11, 12, 13, 14, 15, 16], 0x000, false), // 0
        capture(0x00000001, 0x4004, 0x2aa5, [ 0,  0,  0], [ 9, 10, 11, 12, 13, 14, 15, 16], 0x016, false), // 1
        capture(0x00000002, 0x4005, 0x2aa6, [ 0,  0,  0], [33, 10, 11, 12, 13, 14, 15, 16], 0x000, false), // 2
        capture(0x00000003, 0x4004, 0x2aa5, [ 0,  0,  0], [ 9, 10, 11, 12, 13, 14, 15, 16], 0x021, false), // 3
        capture(0x00000004, 0x4005, 0x2aa6, [ 0,  0,  0], [33, 10, 11, 12, 13, 14, 15, 16], 0x000, false), // 4
        capture(0x00000005, 0x4805, 0x2aa7, [ 0,  0,  0], [10, 11, 12, 13, 14, 15, 16, 33], 0x000, false), // 5
        capture(0x00000006, 0x4005, 0x2aa6, [ 0,  0,  0], [33, 10, 11, 12, 13, 14, 15, 16], 0x000, false), // 6
        capture(0x00000007, 0x4805, 0x2aa7, [ 0,  0,  0], [10, 11, 12, 13, 14, 15, 16, 33], 0x000, false), // 7
        capture(0x00000000, 0x4005, 0x2aa6, [10,  9, 10], [33, 10, 11, 12, 13, 14, 15, 16], 0x000, false), // 8
        capture(0x00000009, 0x4004, 0x2aa5, [ 0,  0,  0], [ 9, 10, 11, 12, 13, 14, 15, 16], 0x05a, false), // 9
        capture(0x00000000, 0x4005, 0x2aa6, [ 9, 10,  0], [33, 10, 11, 12, 13, 14, 15, 16], 0x000, false), // 10
        capture(0x0000000b, 0x4004, 0x2aa5, [ 0,  0,  0], [ 9, 10, 11, 12, 13, 14, 15, 16], 0x075, false), // 11
        capture(0x00000000, 0x4005, 0x2aa9, [ 9, 10,  9], [ 9, 33, 11, 12, 13, 14, 15, 16], 0x000, false), // 12
        capture(0x00000000, 0x4805, 0x2aab, [ 9, 10,  0], [33, 11, 12, 13, 14, 15, 16,  9], 0x000, false), // 13
        capture(0x00000000, 0x4005, 0x2aa9, [10,  9,  0], [ 9, 33, 11, 12, 13, 14, 15, 16], 0x000, false), // 14
        capture(0x00000000, 0x4805, 0x2aab, [10,  9,  0], [33, 11, 12, 13, 14, 15, 16, 10], 0x000, false), // 15
        capture(0x0e000000, 0x4004, 0x2aa5, [11,  9, 11], [ 9, 10, 11, 12, 13, 14, 15, 16], 0x000, false), // 16
        capture(0x00000011, 0x4004, 0x2aa5, [ 0,  0,  0], [ 9, 10, 11, 12, 13, 14, 15, 16], 0x0ea, false), // 17
        capture(0x00000000, 0x4004, 0x2aa6, [ 9, 11,  0], [11, 10, 11, 12, 13, 14, 15, 16], 0x000, false), // 18
        capture(0x00000013, 0x4004, 0x2aa5, [ 0,  0,  0], [ 9, 10, 11, 12, 13, 14, 15, 16], 0x109, false), // 19
        capture(0x00000000, 0x4004, 0x2aa5, [ 9, 11,  9], [ 9, 10, 11, 12, 13, 14, 15, 16], 0x000, false), // 20
        capture(0x00000000, 0x4804, 0x2aa7, [ 9, 11,  0], [10, 11, 12, 13, 14, 15, 16,  9], 0x000, false), // 21
        capture(0x0e000000, 0x4004, 0x2a95, [11,  9,  0], [ 9, 10,  9, 12, 13, 14, 15, 16], 0x000, false), // 22
        capture(0x0e000000, 0x4804, 0x2a97, [11,  9,  0], [10,  9, 12, 13, 14, 15, 16, 11], 0x000, false), // 23
        capture(0x8e000000, 0x4004, 0x2aa6, [12,  9, 12], [12, 10, 11, 12, 13, 14, 15, 16], 0x000, false), // 24
        capture(0x00000019, 0x4004, 0x2aa5, [ 0,  0,  0], [ 9, 10, 11, 12, 13, 14, 15, 16], 0x18e, false), // 25
        capture(0x00000000, 0x4004, 0x2aa6, [ 9, 12,  0], [12, 10, 11, 12, 13, 14, 15, 16], 0x000, false), // 26
        capture(0x0000001b, 0x4004, 0x2aa5, [ 0,  0,  0], [ 9, 10, 11, 12, 13, 14, 15, 16], 0x1ad, false), // 27
        capture(0x00000000, 0x4004, 0x2aa5, [ 9, 12,  9], [ 9, 10, 11, 12, 13, 14, 15, 16], 0x000, false), // 28
        capture(0x00000000, 0x4804, 0x2aa7, [ 9, 12,  0], [10, 11, 12, 13, 14, 15, 16,  9], 0x000, false), // 29
        capture(0x8e000000, 0x4004, 0x2aa5, [12,  9,  0], [ 9, 10, 11, 12, 13, 14, 15, 16], 0x000, false), // 30
        capture(0x8e000000, 0x4804, 0x2aa7, [12,  9,  0], [10, 11, 12, 13, 14, 15, 16, 12], 0x000, false), // 31
        capture(0x0e000000, 0x4005, 0x2aa6, [13,  9, 13], [34, 10, 11, 12, 13, 14, 15, 16], 0x000, false), // 32
        capture(0x00000021, 0x4004, 0x2aa5, [ 0,  0,  0], [ 9, 10, 11, 12, 13, 14, 15, 16], 0x232, false), // 33
        capture(0x00000000, 0x4005, 0x2aa6, [ 9, 13,  0], [34, 10, 11, 12, 13, 14, 15, 16], 0x000, false), // 34
        capture(0x00000023, 0x4004, 0x2aa5, [ 0,  0,  0], [ 9, 10, 11, 12, 13, 14, 15, 16], 0x251, false), // 35
        capture(0x00000000, 0x4005, 0x2aa5, [ 9, 13,  9], [ 9, 10, 11, 12, 34, 14, 15, 16], 0x000, false), // 36
        capture(0x00000000, 0x4805, 0x2aa7, [ 9, 13,  0], [10, 11, 12, 34, 14, 15, 16,  9], 0x000, false), // 37
        capture(0x0e000000, 0x4005, 0x2aa5, [13,  9,  0], [ 9, 10, 11, 12, 34, 14, 15, 16], 0x000, false), // 38
        capture(0x0e000000, 0x4805, 0x2aa7, [13,  9,  0], [10, 11, 12, 34, 14, 15, 16, 13], 0x000, false), // 39
        capture(0x0e000000, 0x4006, 0x2aa5, [35,  9, 14], [ 9, 10, 11, 12, 13, 14, 15, 16], 0x000, true), // 40
        capture(0x00000029, 0x4004, 0x2aa5, [ 0,  0,  0], [ 9, 10, 11, 12, 13, 14, 15, 16], 0x2d6, false), // 41
        capture(0x00000000, 0x4004, 0x2aa6, [ 9, 14,  0], [11, 10, 11, 12, 13, 14, 15, 16], 0x000, false), // 42
        capture(0x0000002b, 0x4004, 0x2aa5, [ 0,  0,  0], [ 9, 10, 11, 12, 13, 14, 15, 16], 0x2f5, false), // 43
        capture(0x00000000, 0x4004, 0x2aa5, [ 9, 14,  9], [ 9, 10, 11, 12, 13, 11, 15, 16], 0x000, false), // 44
        capture(0x00000000, 0x4804, 0x2aa7, [ 9, 14,  0], [10, 11, 12, 13, 11, 15, 16,  9], 0x000, false), // 45
        capture(0x0e000000, 0x4006, 0x26a5, [35,  9,  0], [ 9, 10, 11, 12, 13,  9, 15, 16], 0x000, true), // 46
        capture(0x0e000000, 0x4806, 0x26a7, [35,  9,  0], [10, 11, 12, 13,  9, 15, 16, 14], 0x000, true), // 47
        capture(0x00003fff, 0x4005, 0x2aa6, [15,  9, 15], [33, 10, 11, 12, 13, 14, 15, 16], 0x000, false), // 48
        capture(0x00000031, 0x4004, 0x2aa5, [ 0,  0,  0], [ 9, 10, 11, 12, 13, 14, 15, 16], 0x37a, false), // 49
        capture(0x00000000, 0x4005, 0x2aa6, [ 9, 15,  0], [33, 10, 11, 12, 13, 14, 15, 16], 0x000, false), // 50
        capture(0x00000033, 0x4004, 0x2aa5, [ 0,  0,  0], [ 9, 10, 11, 12, 13, 14, 15, 16], 0x399, false), // 51
        capture(0x00000000, 0x4005, 0x2aa5, [ 9, 15,  9], [ 9, 10, 11, 12, 13, 14, 33, 16], 0x000, false), // 52
        capture(0x00000000, 0x4805, 0x2aa7, [ 9, 15,  0], [10, 11, 12, 13, 14, 33, 16,  9], 0x000, false), // 53
        capture(0x00003fff, 0x4005, 0x2aa5, [15,  9,  0], [ 9, 10, 11, 12, 13, 14, 33, 16], 0x000, false), // 54
        capture(0x00003fff, 0x4805, 0x2aa7, [15,  9,  0], [10, 11, 12, 13, 14, 33, 16, 15], 0x000, false), // 55
        capture(0x0e000000, 0x4004, 0x2aa5, [16,  9, 16], [ 9, 10, 11, 12, 13, 14, 15, 16], 0x000, false), // 56
        capture(0x00000039, 0x4004, 0x2aa5, [ 0,  0,  0], [ 9, 10, 11, 12, 13, 14, 15, 16], 0x41e, false), // 57
        capture(0x00000000, 0x4004, 0x2aa6, [ 9, 16,  0], [11, 10, 11, 12, 13, 14, 15, 16], 0x000, false), // 58
        capture(0x0000003b, 0x4004, 0x2aa5, [ 0,  0,  0], [ 9, 10, 11, 12, 13, 14, 15, 16], 0x43d, false), // 59
        capture(0x00000000, 0x4004, 0xaaa5, [ 9, 16,  9], [ 9, 10, 11, 12, 13, 14, 15, 11], 0x000, false), // 60
        capture(0x00000000, 0x4804, 0xaaa7, [ 9, 16,  0], [10, 11, 12, 13, 14, 15, 11,  9], 0x000, false), // 61
        capture(0x0e000000, 0x4004, 0x6aa5, [16,  9,  0], [ 9, 10, 11, 12, 13, 14, 15,  9], 0x000, false), // 62
        capture(0x0e000000, 0x4804, 0x6aa7, [16,  9,  0], [10, 11, 12, 13, 14, 15,  9, 16], 0x000, false), // 63
    ],
    [
        // Only ST(0) and ST(1) are occupied, TOP=6, with the precision exception flag set.
        capture(0x00000000, 0x3020, 0x0fff, [ 0,  0,  0], [16,  2, 16,  4,  8, 18, 19,  1], 0x000, false), // 0
        capture(0x00000001, 0x3020, 0x0fff, [ 0,  0,  0], [17,  2, 16,  4,  8, 18, 19,  1], 0x016, false), // 1
        capture(0x00000002, 0x3020, 0x0fff, [ 0,  0,  0], [16,  2, 16,  4,  8, 18, 19,  1], 0x000, false), // 2
        capture(0x00000003, 0x3020, 0x0fff, [ 0,  0,  0], [17,  2, 16,  4,  8, 18, 19,  1], 0x021, false), // 3
        capture(0x00000004, 0x3020, 0x0fff, [ 0,  0,  0], [16,  2, 16,  4,  8, 18, 19,  1], 0x000, false), // 4
        capture(0x00000005, 0x3820, 0x3fff, [ 0,  0,  0], [ 2, 16,  4,  8, 18, 19,  1, 16], 0x000, false), // 5
        capture(0x00000006, 0x3020, 0x0fff, [ 0,  0,  0], [16,  2, 16,  4,  8, 18, 19,  1], 0x000, false), // 6
        capture(0x00000007, 0x3820, 0x3fff, [ 0,  0,  0], [ 2, 16,  4,  8, 18, 19,  1, 16], 0x000, false), // 7
        capture(0x0e000000, 0x3020, 0x0fff, [ 2, 17,  2], [36,  2, 16,  4,  8, 18, 19,  1], 0x000, false), // 8
        capture(0x00000009, 0x3020, 0x0fff, [ 0,  0,  0], [17,  2, 16,  4,  8, 18, 19,  1], 0x05a, false), // 9
        capture(0x4e000000, 0x3020, 0x0fff, [17,  2,  0], [37,  2, 16,  4,  8, 18, 19,  1], 0x000, false), // 10
        capture(0x0000000b, 0x3020, 0x0fff, [ 0,  0,  0], [17,  2, 16,  4,  8, 18, 19,  1], 0x075, false), // 11
        capture(0x4e000000, 0x3020, 0x0fff, [17,  2, 17], [17, 37, 16,  4,  8, 18, 19,  1], 0x000, false), // 12
        capture(0x4e000000, 0x3a20, 0x3fff, [17,  2,  0], [37, 16,  4,  8, 18, 19,  1, 17], 0x000, false), // 13
        capture(0x0e000000, 0x3020, 0x0fff, [ 2, 17,  0], [17, 36, 16,  4,  8, 18, 19,  1], 0x000, false), // 14
        capture(0x0e000000, 0x3820, 0x3fff, [ 2, 17,  0], [36, 16,  4,  8, 18, 19,  1,  2], 0x000, false), // 15
        capture(0x8e000000, 0x3061, 0x2ffe, [33, 17, 33], [33,  2, 33,  4,  8, 18, 19,  1], 0x000, false), // 16
        capture(0x00000011, 0x3020, 0x0fff, [ 0,  0,  0], [17,  2, 16,  4,  8, 18, 19,  1], 0x0ea, false), // 17
        capture(0x4e000000, 0x3061, 0x2ffe, [17, 33,  0], [33,  2, 33,  4,  8, 18, 19,  1], 0x000, false), // 18
        capture(0x00000013, 0x3020, 0x0fff, [ 0,  0,  0], [17,  2, 16,  4,  8, 18, 19,  1], 0x109, false), // 19
        capture(0x4e000000, 0x3061, 0x0ffe, [17, 33, 17], [17,  2, 33,  4,  8, 18, 19,  1], 0x000, false), // 20
        capture(0x4e000000, 0x3861, 0x3ffe, [17, 33,  0], [ 2, 33,  4,  8, 18, 19,  1, 17], 0x000, false), // 21
        capture(0x8e000000, 0x3061, 0x0ffe, [33, 17,  0], [17,  2, 33,  4,  8, 18, 19,  1], 0x000, false), // 22
        capture(0x8e000000, 0x3861, 0x3ffe, [33, 17,  0], [ 2, 33,  4,  8, 18, 19,  1, 33], 0x000, false), // 23
        capture(0x8e000000, 0x3061, 0x2ffb, [33, 17, 33], [33,  2, 16, 33,  8, 18, 19,  1], 0x000, false), // 24
        capture(0x00000019, 0x3020, 0x0fff, [ 0,  0,  0], [17,  2, 16,  4,  8, 18, 19,  1], 0x18e, false), // 25
        capture(0x4e000000, 0x3061, 0x2ffb, [17, 33,  0], [33,  2, 16, 33,  8, 18, 19,  1], 0x000, false), // 26
        capture(0x0000001b, 0x3020, 0x0fff, [ 0,  0,  0], [17,  2, 16,  4,  8, 18, 19,  1], 0x1ad, false), // 27
        capture(0x4e000000, 0x3061, 0x0ffb, [17, 33, 17], [17,  2, 16, 33,  8, 18, 19,  1], 0x000, false), // 28
        capture(0x4e000000, 0x3861, 0x3ffb, [17, 33,  0], [ 2, 16, 33,  8, 18, 19,  1, 17], 0x000, false), // 29
        capture(0x8e000000, 0x3061, 0x0ffb, [33, 17,  0], [17,  2, 16, 33,  8, 18, 19,  1], 0x000, false), // 30
        capture(0x8e000000, 0x3861, 0x3ffb, [33, 17,  0], [ 2, 16, 33,  8, 18, 19,  1, 33], 0x000, false), // 31
        capture(0x8e000000, 0x3061, 0x2fef, [33, 17, 33], [33,  2, 16,  4, 33, 18, 19,  1], 0x000, false), // 32
        capture(0x00000021, 0x3020, 0x0fff, [ 0,  0,  0], [17,  2, 16,  4,  8, 18, 19,  1], 0x232, false), // 33
        capture(0x4e000000, 0x3061, 0x2fef, [17, 33,  0], [33,  2, 16,  4, 33, 18, 19,  1], 0x000, false), // 34
        capture(0x00000023, 0x3020, 0x0fff, [ 0,  0,  0], [17,  2, 16,  4,  8, 18, 19,  1], 0x251, false), // 35
        capture(0x4e000000, 0x3061, 0x0fef, [17, 33, 17], [17,  2, 16,  4, 33, 18, 19,  1], 0x000, false), // 36
        capture(0x4e000000, 0x3861, 0x3fef, [17, 33,  0], [ 2, 16,  4, 33, 18, 19,  1, 17], 0x000, false), // 37
        capture(0x8e000000, 0x3061, 0x0fef, [33, 17,  0], [17,  2, 16,  4, 33, 18, 19,  1], 0x000, false), // 38
        capture(0x8e000000, 0x3861, 0x3fef, [33, 17,  0], [ 2, 16,  4, 33, 18, 19,  1, 33], 0x000, false), // 39
        capture(0x8e000000, 0x3061, 0x2fbf, [33, 17, 33], [33,  2, 16,  4,  8, 33, 19,  1], 0x000, false), // 40
        capture(0x00000029, 0x3020, 0x0fff, [ 0,  0,  0], [17,  2, 16,  4,  8, 18, 19,  1], 0x2d6, false), // 41
        capture(0x4e000000, 0x3061, 0x2fbf, [17, 33,  0], [33,  2, 16,  4,  8, 33, 19,  1], 0x000, false), // 42
        capture(0x0000002b, 0x3020, 0x0fff, [ 0,  0,  0], [17,  2, 16,  4,  8, 18, 19,  1], 0x2f5, false), // 43
        capture(0x4e000000, 0x3061, 0x0fbf, [17, 33, 17], [17,  2, 16,  4,  8, 33, 19,  1], 0x000, false), // 44
        capture(0x4e000000, 0x3861, 0x3fbf, [17, 33,  0], [ 2, 16,  4,  8, 33, 19,  1, 17], 0x000, false), // 45
        capture(0x8e000000, 0x3061, 0x0fbf, [33, 17,  0], [17,  2, 16,  4,  8, 33, 19,  1], 0x000, false), // 46
        capture(0x8e000000, 0x3861, 0x3fbf, [33, 17,  0], [ 2, 16,  4,  8, 33, 19,  1, 33], 0x000, false), // 47
        capture(0x8e000000, 0x3061, 0x2eff, [33, 17, 33], [33,  2, 16,  4,  8, 18, 33,  1], 0x000, false), // 48
        capture(0x00000031, 0x3020, 0x0fff, [ 0,  0,  0], [17,  2, 16,  4,  8, 18, 19,  1], 0x37a, false), // 49
        capture(0x4e000000, 0x3061, 0x2eff, [17, 33,  0], [33,  2, 16,  4,  8, 18, 33,  1], 0x000, false), // 50
        capture(0x00000033, 0x3020, 0x0fff, [ 0,  0,  0], [17,  2, 16,  4,  8, 18, 19,  1], 0x399, false), // 51
        capture(0x4e000000, 0x3061, 0x0eff, [17, 33, 17], [17,  2, 16,  4,  8, 18, 33,  1], 0x000, false), // 52
        capture(0x4e000000, 0x3861, 0x3eff, [17, 33,  0], [ 2, 16,  4,  8, 18, 33,  1, 17], 0x000, false), // 53
        capture(0x8e000000, 0x3061, 0x0eff, [33, 17,  0], [17,  2, 16,  4,  8, 18, 33,  1], 0x000, false), // 54
        capture(0x8e000000, 0x3861, 0x3eff, [33, 17,  0], [ 2, 16,  4,  8, 18, 33,  1, 33], 0x000, false), // 55
        capture(0x8e000000, 0x3061, 0x2bff, [33, 17, 33], [33,  2, 16,  4,  8, 18, 19, 33], 0x000, false), // 56
        capture(0x00000039, 0x3020, 0x0fff, [ 0,  0,  0], [17,  2, 16,  4,  8, 18, 19,  1], 0x41e, false), // 57
        capture(0x4e000000, 0x3061, 0x2bff, [17, 33,  0], [33,  2, 16,  4,  8, 18, 19, 33], 0x000, false), // 58
        capture(0x0000003b, 0x3020, 0x0fff, [ 0,  0,  0], [17,  2, 16,  4,  8, 18, 19,  1], 0x43d, false), // 59
        capture(0x4e000000, 0x3061, 0x0bff, [17, 33, 17], [17,  2, 16,  4,  8, 18, 19, 33], 0x000, false), // 60
        capture(0x4e000000, 0x3861, 0x3bff, [17, 33,  0], [ 2, 16,  4,  8, 18, 19, 33, 17], 0x000, false), // 61
        capture(0x8e000000, 0x3061, 0x0bff, [33, 17,  0], [17,  2, 16,  4,  8, 18, 19, 33], 0x000, false), // 62
        capture(0x8e000000, 0x3861, 0x3bff, [33, 17,  0], [ 2, 16,  4,  8, 18, 19, 33, 33], 0x000, false), // 63
    ],
    [
        // Full stack with the first group's registers reversed, TOP=1.
        capture(0x00000000, 0x0800, 0x0020, [ 0,  0,  0], [16,  7,  6,  5,  4,  3,  2,  1], 0x000, false), // 0
        capture(0x00000001, 0x0800, 0x0020, [ 0,  0,  0], [ 8,  7,  6,  5,  4,  3,  2,  1], 0x016, false), // 1
        capture(0x00000002, 0x0800, 0x0020, [ 0,  0,  0], [16,  7,  6,  5,  4,  3,  2,  1], 0x000, false), // 2
        capture(0x00000003, 0x0800, 0x0020, [ 0,  0,  0], [ 8,  7,  6,  5,  4,  3,  2,  1], 0x021, false), // 3
        capture(0x00000004, 0x0800, 0x0020, [ 0,  0,  0], [16,  7,  6,  5,  4,  3,  2,  1], 0x000, false), // 4
        capture(0x00000005, 0x1000, 0x002c, [ 0,  0,  0], [ 7,  6,  5,  4,  3,  2,  1, 16], 0x000, false), // 5
        capture(0x00000006, 0x0800, 0x0020, [ 0,  0,  0], [16,  7,  6,  5,  4,  3,  2,  1], 0x000, false), // 6
        capture(0x00000007, 0x1000, 0x002c, [ 0,  0,  0], [ 7,  6,  5,  4,  3,  2,  1, 16], 0x000, false), // 7
        capture(0x00004001, 0x082a, 0x0028, [30,  8,  7], [11,  7,  6,  5,  4,  3,  2,  1], 0x000, true), // 8
        capture(0x00000009, 0x0800, 0x0020, [ 0,  0,  0], [ 8,  7,  6,  5,  4,  3,  2,  1], 0x05a, false), // 9
        capture(0x8e000000, 0x0832, 0x0028, [ 8,  7,  0], [38,  7,  6,  5,  4,  3,  2,  1], 0x000, false), // 10
        capture(0x0000000b, 0x0800, 0x0020, [ 0,  0,  0], [ 8,  7,  6,  5,  4,  3,  2,  1], 0x075, false), // 11
        capture(0x8e000000, 0x0832, 0x0020, [ 8,  7,  8], [ 8, 38,  6,  5,  4,  3,  2,  1], 0x000, false), // 12
        capture(0x8e000000, 0x1232, 0x002c, [ 8,  7,  0], [38,  6,  5,  4,  3,  2,  1,  8], 0x000, false), // 13
        capture(0x00004001, 0x082a, 0x0020, [30,  8,  0], [ 8, 11,  6,  5,  4,  3,  2,  1], 0x000, true), // 14
        capture(0x00004001, 0x122a, 0x002c, [30,  8,  0], [11,  6,  5,  4,  3,  2,  1, 32], 0x000, true), // 15
        capture(0xce000000, 0x0820, 0x0020, [ 6,  8,  6], [39,  7,  6,  5,  4,  3,  2,  1], 0x000, false), // 16
        capture(0x00000011, 0x0800, 0x0020, [ 0,  0,  0], [ 8,  7,  6,  5,  4,  3,  2,  1], 0x0ea, false), // 17
        capture(0x8e000000, 0x0820, 0x0020, [ 8,  6,  0], [40,  7,  6,  5,  4,  3,  2,  1], 0x000, false), // 18
        capture(0x00000013, 0x0800, 0x0020, [ 0,  0,  0], [ 8,  7,  6,  5,  4,  3,  2,  1], 0x109, false), // 19
        capture(0x8e000000, 0x0820, 0x0020, [ 8,  6,  8], [ 8,  7, 40,  5,  4,  3,  2,  1], 0x000, false), // 20
        capture(0x8e000000, 0x1020, 0x002c, [ 8,  6,  0], [ 7, 40,  5,  4,  3,  2,  1,  8], 0x000, false), // 21
        capture(0xce000000, 0x0820, 0x0020, [ 6,  8,  0], [ 8,  7, 39,  5,  4,  3,  2,  1], 0x000, false), // 22
        capture(0xce000000, 0x1020, 0x002c, [ 6,  8,  0], [ 7, 39,  5,  4,  3,  2,  1,  6], 0x000, false), // 23
        capture(0x0e000000, 0x0800, 0x0020, [ 5,  8,  5], [41,  7,  6,  5,  4,  3,  2,  1], 0x000, false), // 24
        capture(0x00000019, 0x0800, 0x0020, [ 0,  0,  0], [ 8,  7,  6,  5,  4,  3,  2,  1], 0x18e, false), // 25
        capture(0x8e000000, 0x0820, 0x0020, [ 8,  5,  0], [42,  7,  6,  5,  4,  3,  2,  1], 0x000, false), // 26
        capture(0x0000001b, 0x0800, 0x0020, [ 0,  0,  0], [ 8,  7,  6,  5,  4,  3,  2,  1], 0x1ad, false), // 27
        capture(0x8e000000, 0x0820, 0x0020, [ 8,  5,  8], [ 8,  7,  6, 42,  4,  3,  2,  1], 0x000, false), // 28
        capture(0x8e000000, 0x1020, 0x002c, [ 8,  5,  0], [ 7,  6, 42,  4,  3,  2,  1,  8], 0x000, false), // 29
        capture(0x0e000000, 0x0800, 0x0020, [ 5,  8,  0], [ 8,  7,  6, 41,  4,  3,  2,  1], 0x000, false), // 30
        capture(0x0e000000, 0x1000, 0x002c, [ 5,  8,  0], [ 7,  6, 41,  4,  3,  2,  1,  5], 0x000, false), // 31
        capture(0x00004001, 0x0820, 0x0020, [ 4,  8,  4], [43,  7,  6,  5,  4,  3,  2,  1], 0x000, true), // 32
        capture(0x00000021, 0x0800, 0x0020, [ 0,  0,  0], [ 8,  7,  6,  5,  4,  3,  2,  1], 0x232, false), // 33
        capture(0x8e000000, 0x0820, 0x0020, [ 8,  4,  0], [44,  7,  6,  5,  4,  3,  2,  1], 0x000, false), // 34
        capture(0x00000023, 0x0800, 0x0020, [ 0,  0,  0], [ 8,  7,  6,  5,  4,  3,  2,  1], 0x251, false), // 35
        capture(0x8e000000, 0x0820, 0x0020, [ 8,  4,  8], [ 8,  7,  6,  5, 44,  3,  2,  1], 0x000, false), // 36
        capture(0x8e000000, 0x1020, 0x002c, [ 8,  4,  0], [ 7,  6,  5, 44,  3,  2,  1,  8], 0x000, false), // 37
        capture(0x00004001, 0x0820, 0x0020, [ 4,  8,  0], [ 8,  7,  6,  5, 43,  3,  2,  1], 0x000, true), // 38
        capture(0x00004001, 0x1020, 0x002c, [ 4,  8,  0], [ 7,  6,  5, 43,  3,  2,  1, 26], 0x000, true), // 39
        capture(0x4e000000, 0x0820, 0x0020, [ 3,  8,  3], [45,  7,  6,  5,  4,  3,  2,  1], 0x000, false), // 40
        capture(0x00000029, 0x0800, 0x0020, [ 0,  0,  0], [ 8,  7,  6,  5,  4,  3,  2,  1], 0x2d6, false), // 41
        capture(0x8e000000, 0x0820, 0x0020, [ 8,  3,  0], [46,  7,  6,  5,  4,  3,  2,  1], 0x000, false), // 42
        capture(0x0000002b, 0x0800, 0x0020, [ 0,  0,  0], [ 8,  7,  6,  5,  4,  3,  2,  1], 0x2f5, false), // 43
        capture(0x8e000000, 0x0820, 0x0020, [ 8,  3,  8], [ 8,  7,  6,  5,  4, 46,  2,  1], 0x000, false), // 44
        capture(0x8e000000, 0x1020, 0x002c, [ 8,  3,  0], [ 7,  6,  5,  4, 46,  2,  1,  8], 0x000, false), // 45
        capture(0x4e000000, 0x0820, 0x0020, [ 3,  8,  0], [ 8,  7,  6,  5,  4, 45,  2,  1], 0x000, false), // 46
        capture(0x4e000000, 0x1020, 0x002c, [ 3,  8,  0], [ 7,  6,  5,  4, 45,  2,  1,  3], 0x000, false), // 47
        capture(0x0e000000, 0x0800, 0x0020, [ 2,  8,  2], [ 1,  7,  6,  5,  4,  3,  2,  1], 0x000, false), // 48
        capture(0x00000031, 0x0800, 0x0020, [ 0,  0,  0], [ 8,  7,  6,  5,  4,  3,  2,  1], 0x37a, false), // 49
        capture(0x8e000000, 0x0820, 0x0020, [ 8,  2,  0], [47,  7,  6,  5,  4,  3,  2,  1], 0x000, false), // 50
        capture(0x00000033, 0x0800, 0x0020, [ 0,  0,  0], [ 8,  7,  6,  5,  4,  3,  2,  1], 0x399, false), // 51
        capture(0x8e000000, 0x0820, 0x0020, [ 8,  2,  8], [ 8,  7,  6,  5,  4,  3, 47,  1], 0x000, false), // 52
        capture(0x8e000000, 0x1020, 0x002c, [ 8,  2,  0], [ 7,  6,  5,  4,  3, 47,  1,  8], 0x000, false), // 53
        capture(0x0e000000, 0x0800, 0x0020, [ 2,  8,  0], [ 8,  7,  6,  5,  4,  3,  1,  1], 0x000, false), // 54
        capture(0x0e000000, 0x1000, 0x002c, [ 2,  8,  0], [ 7,  6,  5,  4,  3,  1,  1,  2], 0x000, false), // 55
        capture(0x8e000000, 0x0800, 0x0020, [ 1,  8,  1], [ 2,  7,  6,  5,  4,  3,  2,  1], 0x000, false), // 56
        capture(0x00000039, 0x0800, 0x0020, [ 0,  0,  0], [ 8,  7,  6,  5,  4,  3,  2,  1], 0x41e, false), // 57
        capture(0x8e000000, 0x0800, 0x0020, [ 8,  1,  0], [ 5,  7,  6,  5,  4,  3,  2,  1], 0x000, false), // 58
        capture(0x0000003b, 0x0800, 0x0020, [ 0,  0,  0], [ 8,  7,  6,  5,  4,  3,  2,  1], 0x43d, false), // 59
        capture(0x8e000000, 0x0800, 0x0020, [ 8,  1,  8], [ 8,  7,  6,  5,  4,  3,  2,  5], 0x000, false), // 60
        capture(0x8e000000, 0x1000, 0x002c, [ 8,  1,  0], [ 7,  6,  5,  4,  3,  2,  5,  8], 0x000, false), // 61
        capture(0x8e000000, 0x0800, 0x0020, [ 1,  8,  0], [ 8,  7,  6,  5,  4,  3,  2,  2], 0x000, false), // 62
        capture(0x8e000000, 0x1000, 0x002c, [ 1,  8,  0], [ 7,  6,  5,  4,  3,  2,  2,  1], 0x000, false), // 63
    ],
];

fn real(index: u8) -> Real {
    REALS[usize::from(index)].to_le_bytes()[..10]
        .try_into()
        .unwrap()
}

fn write_stack(packet: &mut [u8], stack: &X87Stack) {
    packet[48..50].copy_from_slice(&stack.status.to_le_bytes());
    packet[50..52].copy_from_slice(&stack.tags.to_le_bytes());
    for (bytes, real) in packet[52..132].chunks_exact_mut(10).zip(&stack.st) {
        bytes.copy_from_slice(real);
    }
}

fn write_exception(packet: &mut [u8], exception: Option<(u32, u32)>) {
    let (code, offset) = exception.unwrap_or_default();
    packet[132..136].copy_from_slice(&code.to_le_bytes());
    packet[136..140].copy_from_slice(&offset.to_le_bytes());
}

impl Input {
    fn packet(&self, selector: u32) -> [u8; PACKET_SIZE] {
        let mut packet = [0xa5; PACKET_SIZE];
        packet[44..48].copy_from_slice(&(self.eax_base | selector).to_le_bytes());
        write_stack(
            &mut packet,
            &X87Stack {
                status: self.status,
                tags: self.tags,
                st: self.st.map(real),
            },
        );
        packet
    }
}

impl Capture {
    fn packet(&self, mut packet: [u8; PACKET_SIZE]) -> [u8; PACKET_SIZE] {
        for (offset, index) in [0, 12, 32].into_iter().zip(self.frame_stores) {
            packet[offset..offset + 10].copy_from_slice(&real(index));
        }
        if self.stored_control_words {
            packet[24..26].copy_from_slice(&0x007f_u16.to_le_bytes());
            packet[28..32].copy_from_slice(&0x037f_u32.to_le_bytes());
        }
        write_stack(
            &mut packet,
            &X87Stack {
                status: self.status,
                tags: self.tags,
                st: self.st.map(real),
            },
        );
        write_exception(
            &mut packet,
            (self.exception_offset != 0)
                .then_some((ACCESS_VIOLATION, u32::from(self.exception_offset))),
        );
        packet
    }
}

fn run_packet(dispatch: Dispatch, packet: &mut [u8]) -> u32 {
    let eax = u32::from_le_bytes(packet[44..48].try_into().unwrap());
    let mut stack = X87Stack {
        status: u16::from_le_bytes(packet[48..50].try_into().unwrap()),
        tags: u16::from_le_bytes(packet[50..52].try_into().unwrap()),
        st: core::array::from_fn(|index| {
            let offset = 52 + index * 10;
            packet[offset..offset + 10].try_into().unwrap()
        }),
    };

    let frame = (&mut packet[..FRAME_SIZE]).try_into().unwrap();
    let (eax, exception) = dispatch(frame, &mut stack, eax);
    write_stack(packet, &stack);
    write_exception(packet, exception);
    eax
}

#[test]
fn fdiv_dispatch_matches_captured_packets() {
    for (module, rva, dispatch) in MODULES {
        for (group, (input, captures)) in INPUTS.iter().zip(&CAPTURES).enumerate() {
            for (selector, captured) in captures.iter().enumerate() {
                let mut packet = input.packet(selector as u32);
                let expected = captured.packet(packet);
                let eax = run_packet(dispatch, &mut packet);
                assert_eq!(
                    (eax, packet),
                    (captured.eax, expected),
                    "{module} RVA {rva:#x}, group {group}, selector {selector}",
                );
            }
        }
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn fdiv_dispatch_matches_original() {
    let inputs: Vec<_> = INPUTS
        .iter()
        .flat_map(|input| (0..64).map(|selector| input.packet(selector).to_vec()))
        .collect();
    for (module, rva, dispatch) in MODULES {
        compare_abi(module, rva, 0, "divswitch", &inputs, |packet| {
            run_packet(dispatch, packet)
        });
    }
}
