use crate::{ai, behavior, control, effect, oracle::compare_abi, Real, X87Stack};

type MemoryDivide = fn(&mut [u8; 44], &mut [u8; 12], &mut X87Stack, u32, &[u8; 8]) -> (u32, u32);

const BEHAVIOR_FDIV_M32: (u32, MemoryDivide) = (0x5591c, behavior::division::fdiv_m32);

// GOG module hashes are recorded in docs/reference/original-binaries.md.
const MODULES: [(&str, [(u32, MemoryDivide); 8]); 4] = [
    (
        "ai.dll",
        [
            (0x320cc, ai::division::fdiv_m32),
            (0x32118, ai::division::fdiv_m64),
            (0x32164, ai::division::fidiv_m16),
            (0x32198, ai::division::fidiv_m32),
            (0x321cc, ai::division::fdivr_m32),
            (0x32218, ai::division::fdivr_m64),
            (0x32264, ai::division::fidivr_m16),
            (0x32298, ai::division::fidivr_m32),
        ],
    ),
    (
        "Behavior.dll",
        [
            BEHAVIOR_FDIV_M32,
            (0x55968, behavior::division::fdiv_m64),
            (0x559b4, behavior::division::fidiv_m16),
            (0x559e8, behavior::division::fidiv_m32),
            (0x55a1c, behavior::division::fdivr_m32),
            (0x55a68, behavior::division::fdivr_m64),
            (0x55ab4, behavior::division::fidivr_m16),
            (0x55ae8, behavior::division::fidivr_m32),
        ],
    ),
    (
        "Control.dll",
        [
            (0x382ec, control::division::fdiv_m32),
            (0x38338, control::division::fdiv_m64),
            (0x38384, control::division::fidiv_m16),
            (0x383b8, control::division::fidiv_m32),
            (0x383ec, control::division::fdivr_m32),
            (0x38438, control::division::fdivr_m64),
            (0x38484, control::division::fidivr_m16),
            (0x384b8, control::division::fidivr_m32),
        ],
    ),
    (
        "Effect.dll",
        [
            (0x1a08c, effect::division::fdiv_m32),
            (0x1a0d8, effect::division::fdiv_m64),
            (0x1a124, effect::division::fidiv_m16),
            (0x1a158, effect::division::fidiv_m32),
            (0x1a18c, effect::division::fdivr_m32),
            (0x1a1d8, effect::division::fdivr_m64),
            (0x1a224, effect::division::fidivr_m16),
            (0x1a258, effect::division::fidivr_m32),
        ],
    ),
];

const PACKET_SIZE: usize = 160;

struct Input {
    eax: u32,
    status: u16,
    tags: u16,
    st: [u8; 8],
    operand: u64,
}

struct Capture {
    status: u16,
    tags: u16,
    stores: [u8; 3],
    st: [u8; 8],
    stored_control_words: bool,
}

const fn capture(
    status: u16,
    tags: u16,
    stores: [u8; 3],
    st: [u8; 8],
    stored_control_words: bool,
) -> Capture {
    Capture {
        status,
        tags,
        stores,
        st,
        stored_control_words,
    }
}

// Entry 0 is the untouched frame and spill sentinel.
const REALS: [u128; 105] = [
    0xa5a5_a5a5_a5a5_a5a5_a5a5,
    0x4000_c000_0000_0000_0000,
    0xc001_a000_0000_0000_0000,
    0x3fff_8000_0000_0000_0000,
    0x4001_c000_0000_0000_0000,
    0x3ffe_8000_0000_0000_0000,
    0xc002_e000_0000_0000_0000,
    0x0000_4780_0000_0000_0000,
    0x4000_8000_0000_0000_0000,
    0x0001_8000_0000_0000_0000,
    0x4000_8000_0300_0000_0000,
    0x3fff_bfff_fc00_0000_0000,
    0xc000_80ff_ff00_0000_0000,
    0xbfff_be82_fc00_0000_0000,
    0x0000_0000_0000_0000_0000,
    0x7fff_8000_0000_0000_0000,
    0x8000_0000_0000_0000_0000,
    0xffff_8000_0000_0000_0000,
    0xffff_c000_0000_0000_0000,
    0x3fff_8f00_0000_0000_0000,
    0x4000_abdc_3200_0000_0000,
    0x3fff_8610_0000_0000_0000,
    0x3f6a_8000_0000_0000_0000,
    0x4095_c000_0000_0000_0000,
    0xbf6a_8000_0000_0000_0000,
    0xc095_c000_0000_0000_0000,
    0x3fff_c000_0000_0000_0000,
    0x7fff_c012_3400_0000_0000,
    0x7fff_c000_0100_0000_0000,
    0x3f81_8000_0000_0000_0000,
    0x407e_c000_0000_0000_0000,
    0x3fff_8000_0100_0000_0000,
    0x0000_7fff_ff00_0000_0000,
    0x4000_8000_0200_0000_1800,
    0x3fff_bfff_fd00_0000_0000,
    0xc000_8000_0600_07ff_f800,
    0xbfff_bfff_f700_0000_0000,
    0xbbec_8000_0000_0000_0000,
    0xc413_c000_0000_0000_0000,
    0x3fff_8f00_01fc_7800_0000,
    0x4000_abdc_3000_0000_0000,
    0x3fff_8610_01dc_b080_0000,
    0x3bcd_8000_0000_0000_0000,
    0x4432_c000_0000_0000_0000,
    0xbbec_8000_0001_0000_0000,
    0x4000_8000_0200_0000_0000,
    0x7fff_c000_0bfc_0000_0000,
    0x7fff_c000_0ffc_0000_0000,
    0x7fff_c000_03fe_0091_a000,
    0xffff_c000_0bfc_0000_0800,
    0x3c01_8000_0004_0000_0000,
    0x43fe_c000_0000_0000_0000,
    0x3fff_8000_01fc_0000_0800,
    0x0000_7fff_fe00_0000_0000,
    0xbfff_8000_0000_0000_0000,
    0xc000_c000_0000_0000_0000,
    0x400b_91a0_0000_0000_0000,
    0x3ff4_a8c3_2200_0000_0000,
    0x401d_8000_0006_0000_0000,
    0x3fe2_c000_0000_0000_0000,
    0xc01c_fffc_0004_0000_0000,
    0xbfe2_c003_0000_0000_0000,
    0xc01e_8000_0000_0000_0000,
    0xbfe1_c000_0000_0000_0000,
    0x401c_fe3c_0000_0000_0000,
    0x3fe2_c155_5b00_0000_0000,
    0xc01d_ffff_fffe_0000_0000,
    0x401d_8000_0000_0000_0000,
    0x401d_ff00_0000_0000_0000,
    0x3fe1_c0c0_c100_0000_0000,
    0xc016_8000_0000_0000_0000,
    0xbfe9_c000_0000_0000_0000,
    0x401d_ff80_2468_0000_0000,
    0x3fe1_c060_1500_0000_0000,
    0x401d_ff00_0002_0000_0000,
    0x4016_8000_0000_0000_0000,
    0x3fe9_c000_0000_0000_0000,
    0x401c_fe00_0004_0000_0000,
    0x3ffe_aaaa_af00_0000_0000,
    0xbffe_abff_ff00_0000_0000,
    0x3ffd_beaa_ab00_0000_0000,
    0x3f68_aaaa_ab00_0000_0000,
    0xbf68_aaaa_ab00_0000_0000,
    0x3ffe_aaaa_ab00_0000_0000,
    0x3f7f_aaaa_ab00_0000_0000,
    0x7ffd_8000_0100_0000_0000,
    0x3ffe_aaaa_ad00_0000_0000,
    0xbffe_aaaa_b300_0000_0000,
    0xbbea_aaaa_ab00_0000_0000,
    0x3ffd_beaa_ad00_0000_0000,
    0x3bcb_aaaa_ab00_0000_0000,
    0x3bff_aaaa_ab00_0000_0000,
    0x7ffd_8000_0200_0000_0000,
    0xbffd_aaaa_ab00_0000_0000,
    0x3ffd_aaaa_ab00_0000_0000,
    0x4009_c22a_ab00_0000_0000,
    0x7ffd_8000_0000_0000_0000,
    0x401b_aaaa_ab00_0000_0000,
    0xc01b_aaa8_0000_0000_0000,
    0xc01c_aaaa_ab00_0000_0000,
    0x401b_a97d_5500_0000_0000,
    0x401c_aa00_0000_0000_0000,
    0xc014_aaaa_ab00_0000_0000,
    0x401c_aa55_6e00_0000_0000,
    0x4014_aaaa_ab00_0000_0000,
];

#[rustfmt::skip]
const INPUTS: [Input; 20] = [
    Input { eax: 0xd1b1_0000, status: 0x0000, tags: 0x0000, st: [ 1,  2,  3,  4,  5,  6,  7,  8], operand: 0x4000_0000_4000_0003 },
    Input { eax: 0xd1b1_0001, status: 0x3800, tags: 0x3fff, st: [ 1,  2,  3,  4,  5,  6,  7,  8], operand: 0xc000_0000_c000_ffff },
    Input { eax: 0xd1b1_0002, status: 0x3020, tags: 0x0fff, st: [ 1,  2,  3,  4,  5,  6,  7,  8], operand: 0x0000_0000_0000_0000 },
    Input { eax: 0xd1b1_0003, status: 0x4004, tags: 0xfff0, st: [ 1,  2,  3,  4,  5,  6,  7,  8], operand: 0x8000_0000_8000_0000 },
    Input { eax: 0xd1b1_0004, status: 0x0800, tags: 0x0000, st: [ 1,  2,  3,  4,  5,  6,  7,  8], operand: 0x4004_0000_4020_8000 },
    Input { eax: 0xd1b1_0005, status: 0x2800, tags: 0xc3ff, st: [ 1,  2,  3,  4,  5,  6,  7,  8], operand: 0x3ff1_e000_3f8f_0000 },
    Input { eax: 0xd1b1_0006, status: 0x0000, tags: 0x0000, st: [ 1,  2,  3,  4,  5,  6,  7,  8], operand: 0x3ff1_e000_3f8f_0000 },
    Input { eax: 0xd1b1_0007, status: 0x1020, tags: 0xf00f, st: [ 1,  2,  3,  4,  5,  6,  7,  8], operand: 0x0000_0000_0000_0001 },
    Input { eax: 0xd1b1_0008, status: 0x0000, tags: 0x0000, st: [ 1,  2,  3,  4,  5,  6,  7,  8], operand: 0x8000_0000_8000_0001 },
    Input { eax: 0xd1b1_0009, status: 0x0000, tags: 0xffff, st: [ 1,  2,  3,  4,  5,  6,  7,  8], operand: 0x4000_0000_4000_0000 },
    Input { eax: 0xd1b1_000a, status: 0x0000, tags: 0xfffc, st: [ 1,  2,  3,  4,  5,  6,  7,  8], operand: 0x4000_0000_4000_0000 },
    Input { eax: 0xd1b1_000b, status: 0x3800, tags: 0x3fff, st: [ 1,  2,  3,  4,  5,  6,  7,  8], operand: 0x7ff0_0000_0000_0000 },
    Input { eax: 0xd1b1_000c, status: 0x0000, tags: 0x0000, st: [ 1,  2,  3,  4,  5,  6,  7,  8], operand: 0xfff0_0000_0000_0000 },
    Input { eax: 0xd1b1_000d, status: 0x0000, tags: 0x0000, st: [ 1,  2,  3,  4,  5,  6,  7,  8], operand: 0x7ff0_0001_7f80_0000 },
    Input { eax: 0xd1b1_000e, status: 0x3000, tags: 0x0fff, st: [ 1,  2,  3,  4,  5,  6,  7,  8], operand: 0x7ff8_0001_ff80_0000 },
    Input { eax: 0xd1b1_000f, status: 0x0000, tags: 0x0000, st: [ 1,  2,  3,  4,  5,  6,  7,  8], operand: 0x7ff8_0000_7fc0_1234 },
    Input { eax: 0xd1b1_0010, status: 0x3841, tags: 0x3fff, st: [ 1,  2,  3,  4,  5,  6,  7,  8], operand: 0xfff0_0001_7f80_0001 },
    Input { eax: 0xd1b1_0011, status: 0x2000, tags: 0x00ff, st: [ 1,  2,  3,  4,  5,  6,  7,  8], operand: 0x0010_0000_0080_0000 },
    Input { eax: 0xd1b1_0012, status: 0x1800, tags: 0x0fc0, st: [ 1,  2,  3,  4,  5,  6,  7,  8], operand: 0x7fef_ffff_7f7f_ffff },
    Input { eax: 0xd1b1_0013, status: 0x0000, tags: 0x0000, st: [ 9,  2,  3,  4,  5,  6,  7,  8], operand: 0x3ff0_0000_3f80_0001 },
];

// All four DLLs returned the input EAX and the same packet for each pair
// of entry and input. Indices in the captures refer to ten-byte REALS.
// The three stores are at offsets 0, 12, and 44 (the saved spill).
const RETURN_BYTES: [u32; 8] = [4, 8, 4, 4, 4, 8, 4, 4];

#[rustfmt::skip]
const CAPTURES: [[Capture; 20]; 8] = [
    // fdiv_m32
    [
        capture(0x0020, 0x2000, [10,  1,  2], [11,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x3a20, 0x3fff, [12,  1,  0], [13,  2,  3,  4,  5,  6,  7, 12], false),
        capture(0x3024, 0x2fff, [14,  1,  0], [15,  2,  3,  4,  5,  6,  7, 14], false),
        capture(0x4004, 0xfff2, [16,  1,  2], [17,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0841, 0x800b, [18,  1,  0], [18,  2,  3,  4,  5,  6,  7, 18], false),
        capture(0x2820, 0xc3ff, [19,  1,  0], [20,  2,  3,  4,  5,  6,  7, 21], true),
        capture(0x0020, 0x2000, [19,  1,  2], [20,  2,  3,  4,  5,  6,  7,  8], true),
        capture(0x1022, 0xf00f, [22,  1,  0], [23,  2,  3,  4,  5,  6,  7, 22], false),
        capture(0x0002, 0x2000, [24,  1,  2], [25,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0041, 0xfffa, [ 8, 18, 18], [18, 18,  3,  4,  5,  6,  7,  8], false),
        capture(0x0041, 0xfff8, [ 8,  1, 18], [26, 18,  3,  4,  5,  6,  7,  8], false),
        capture(0x3804, 0xbfff, [14,  1,  0], [15,  2,  3,  4,  5,  6,  7, 14], false),
        capture(0x0004, 0x2002, [14,  1,  2], [15,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0000, 0x2001, [ 0,  0,  0], [14,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x3000, 0x1fff, [ 0,  0,  0], [16,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0000, 0x2002, [ 0,  0,  0], [27,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x3841, 0xbfff, [ 0,  0,  0], [28,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x2000, 0x00ff, [29,  1,  0], [30,  2,  3,  4,  5,  6,  7, 29], false),
        capture(0x1841, 0x0fb8, [18, 18,  0], [18,  2,  3,  4,  5,  6,  7, 18], false),
        capture(0x0030, 0x2002, [31,  9,  2], [32,  2,  3,  4,  5,  6,  7,  8], false),
    ],
    // fdiv_m64
    [
        capture(0x0020, 0x2000, [33,  1,  2], [34,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x3a20, 0x3fff, [35,  1,  0], [36,  2,  3,  4,  5,  6,  7, 35], false),
        capture(0x3024, 0x2fff, [14,  1,  0], [15,  2,  3,  4,  5,  6,  7, 14], false),
        capture(0x4006, 0xfff0, [37,  1,  2], [38,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0841, 0x800b, [18,  1,  0], [18,  2,  3,  4,  5,  6,  7, 18], false),
        capture(0x2a20, 0xc3ff, [39,  1,  0], [40,  2,  3,  4,  5,  6,  7, 41], true),
        capture(0x0020, 0x2000, [39,  1,  2], [40,  2,  3,  4,  5,  6,  7,  8], true),
        capture(0x1022, 0xf00f, [42,  1,  0], [43,  2,  3,  4,  5,  6,  7, 42], false),
        capture(0x0022, 0x2000, [44,  1,  2], [38,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0041, 0xfffa, [45, 18, 18], [18, 18,  3,  4,  5,  6,  7,  8], false),
        capture(0x0061, 0xfff8, [45,  1, 18], [34, 18,  3,  4,  5,  6,  7,  8], false),
        capture(0x3800, 0x7fff, [ 0,  0,  0], [14,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0000, 0x2001, [ 0,  0,  0], [16,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0001, 0x2002, [ 0,  0,  0], [46,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x3000, 0x2fff, [ 0,  0,  0], [47,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0000, 0x2002, [ 0,  0,  0], [48,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x3841, 0xbfff, [ 0,  0,  0], [49,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x2220, 0x00ff, [50,  1,  0], [51,  2,  3,  4,  5,  6,  7, 50], false),
        capture(0x1841, 0x0fb8, [18, 18,  0], [18,  2,  3,  4,  5,  6,  7, 18], false),
        capture(0x0030, 0x2002, [52,  9,  2], [53,  2,  3,  4,  5,  6,  7,  8], false),
    ],
    // fidiv_m16
    [
        capture(0x0000, 0x2000, [ 1,  1,  2], [ 3,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x3800, 0x3fff, [54,  1,  0], [55,  2,  3,  4,  5,  6,  7, 54], false),
        capture(0x3024, 0x2fff, [14,  1,  0], [15,  2,  3,  4,  5,  6,  7, 14], false),
        capture(0x4004, 0xfff2, [14,  1,  2], [15,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0841, 0x800b, [18,  1,  0], [18,  2,  3,  4,  5,  6,  7, 18], false),
        capture(0x2804, 0xcbff, [14,  1,  0], [15,  2,  3,  4,  5,  6,  7, 14], false),
        capture(0x0004, 0x2002, [14,  1,  2], [15,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x1020, 0xf00f, [ 3,  1,  0], [ 1,  2,  3,  4,  5,  6,  7,  3], false),
        capture(0x0000, 0x2000, [ 3,  1,  2], [ 1,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0041, 0xfffa, [14, 18, 18], [18, 18,  3,  4,  5,  6,  7,  8], false),
        capture(0x0045, 0xfffa, [14,  1, 18], [15, 18,  3,  4,  5,  6,  7,  8], false),
        capture(0x3804, 0xbfff, [14,  1,  0], [15,  2,  3,  4,  5,  6,  7, 14], false),
        capture(0x0004, 0x2002, [14,  1,  2], [15,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0004, 0x2002, [14,  1,  2], [15,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x3004, 0x2fff, [14,  1,  0], [15,  2,  3,  4,  5,  6,  7, 14], false),
        capture(0x0020, 0x2000, [56,  1,  2], [57,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x3841, 0x3fff, [ 3,  1,  0], [ 1,  2,  3,  4,  5,  6,  7,  3], false),
        capture(0x2004, 0x02ff, [14,  1,  0], [15,  2,  3,  4,  5,  6,  7, 14], false),
        capture(0x1841, 0x0fb8, [18, 18,  0], [18,  2,  3,  4,  5,  6,  7, 18], false),
        capture(0x0000, 0x2000, [ 3,  9,  2], [ 9,  2,  3,  4,  5,  6,  7,  8], false),
    ],
    // fidiv_m32
    [
        capture(0x0020, 0x2000, [58,  1,  2], [59,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x3820, 0x3fff, [60,  1,  0], [61,  2,  3,  4,  5,  6,  7, 60], false),
        capture(0x3024, 0x2fff, [14,  1,  0], [15,  2,  3,  4,  5,  6,  7, 14], false),
        capture(0x4004, 0xfff0, [62,  1,  2], [63,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0841, 0x800b, [18,  1,  0], [18,  2,  3,  4,  5,  6,  7, 18], false),
        capture(0x2a20, 0xc3ff, [64,  1,  0], [65,  2,  3,  4,  5,  6,  7, 64], false),
        capture(0x0020, 0x2000, [64,  1,  2], [65,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x1020, 0xf00f, [ 3,  1,  0], [ 1,  2,  3,  4,  5,  6,  7,  3], false),
        capture(0x0020, 0x2000, [66,  1,  2], [63,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0041, 0xfffa, [67, 18, 18], [18, 18,  3,  4,  5,  6,  7,  8], false),
        capture(0x0041, 0xfff8, [67,  1, 18], [59, 18,  3,  4,  5,  6,  7,  8], false),
        capture(0x3804, 0xbfff, [14,  1,  0], [15,  2,  3,  4,  5,  6,  7, 14], false),
        capture(0x0004, 0x2002, [14,  1,  2], [15,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0020, 0x2000, [68,  1,  2], [69,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x3000, 0x0fff, [70,  1,  0], [71,  2,  3,  4,  5,  6,  7, 70], false),
        capture(0x0020, 0x2000, [72,  1,  2], [73,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x3a61, 0x3fff, [74,  1,  0], [69,  2,  3,  4,  5,  6,  7, 74], false),
        capture(0x2000, 0x00ff, [75,  1,  0], [76,  2,  3,  4,  5,  6,  7, 75], false),
        capture(0x1841, 0x0fb8, [18, 18,  0], [18,  2,  3,  4,  5,  6,  7, 18], false),
        capture(0x0030, 0x2001, [77,  9,  2], [14,  2,  3,  4,  5,  6,  7,  8], false),
    ],
    // fdivr_m32
    [
        capture(0x0020, 0x2000, [ 1, 10,  2], [78,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x3a20, 0x3fff, [ 1, 12,  0], [79,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x3020, 0x1fff, [ 1, 14,  0], [14,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x4004, 0xfff1, [ 1, 16,  2], [16,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0841, 0x800b, [ 1, 18,  0], [18,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x2a20, 0xc3ff, [ 1, 19,  0], [80,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x0020, 0x2000, [ 1, 19,  2], [80,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x1222, 0xf00f, [ 1, 22,  0], [81,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x0022, 0x2000, [ 1, 24,  2], [82,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0041, 0xfffa, [18,  8, 18], [18, 18,  3,  4,  5,  6,  7,  8], false),
        capture(0x0061, 0xfff8, [ 1,  8, 18], [83, 18,  3,  4,  5,  6,  7,  8], false),
        capture(0x3800, 0x7fff, [ 1, 14,  0], [14,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x0000, 0x2001, [ 1, 14,  2], [14,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0000, 0x2002, [ 0,  0,  0], [15,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x3000, 0x2fff, [ 0,  0,  0], [17,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0000, 0x2002, [ 0,  0,  0], [27,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x3841, 0xbfff, [ 0,  0,  0], [28,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x2220, 0x00ff, [ 1, 29,  0], [84,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x1841, 0x0fb8, [18, 18,  0], [18,  2,  3,  4,  5,  6,  7, 18], false),
        capture(0x0000, 0x2000, [ 9, 31,  2], [85,  2,  3,  4,  5,  6,  7,  8], false),
    ],
    // fdivr_m64
    [
        capture(0x0020, 0x2000, [ 1, 33,  2], [86,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x3a20, 0x3fff, [ 1, 35,  0], [87,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x3020, 0x1fff, [ 1, 14,  0], [14,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x4026, 0xfff0, [ 1, 37,  2], [88,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0841, 0x800b, [ 1, 18,  0], [18,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x2820, 0xc3ff, [ 1, 39,  0], [89,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x0020, 0x2000, [ 1, 39,  2], [89,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x1222, 0xf00f, [ 1, 42,  0], [90,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x0022, 0x2000, [ 1, 44,  2], [88,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0041, 0xfffa, [18, 45, 18], [18, 18,  3,  4,  5,  6,  7,  8], false),
        capture(0x0061, 0xfff8, [ 1, 45, 18], [86, 18,  3,  4,  5,  6,  7,  8], false),
        capture(0x3800, 0xbfff, [ 0,  0,  0], [15,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0000, 0x2002, [ 0,  0,  0], [17,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0001, 0x2002, [ 0,  0,  0], [46,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x3000, 0x2fff, [ 0,  0,  0], [47,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0000, 0x2002, [ 0,  0,  0], [48,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x3841, 0xbfff, [ 0,  0,  0], [49,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x2220, 0x00ff, [ 1, 50,  0], [91,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x1841, 0x0fb8, [18, 18,  0], [18,  2,  3,  4,  5,  6,  7, 18], false),
        capture(0x0020, 0x2000, [ 9, 52,  2], [92,  2,  3,  4,  5,  6,  7,  8], false),
    ],
    // fidivr_m16
    [
        capture(0x0000, 0x2000, [ 1,  1,  2], [ 3,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x3a20, 0x3fff, [ 1, 54,  0], [93,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x3020, 0x1fff, [ 1, 14,  0], [14,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x4004, 0xfff1, [ 1, 14,  2], [14,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0841, 0x800b, [ 1, 18,  0], [18,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x2800, 0xc7ff, [ 1, 14,  0], [14,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x0000, 0x2001, [ 1, 14,  2], [14,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x1220, 0xf00f, [ 1,  3,  0], [94,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x0020, 0x2000, [ 1,  3,  2], [94,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0041, 0xfffa, [18, 14, 18], [18, 18,  3,  4,  5,  6,  7,  8], false),
        capture(0x0041, 0xfff9, [ 1, 14, 18], [14, 18,  3,  4,  5,  6,  7,  8], false),
        capture(0x3800, 0x7fff, [ 1, 14,  0], [14,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x0000, 0x2001, [ 1, 14,  2], [14,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0000, 0x2001, [ 1, 14,  2], [14,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x3000, 0x1fff, [ 1, 14,  0], [14,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x0020, 0x2000, [ 1, 56,  2], [95,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x3a61, 0x3fff, [ 1,  3,  0], [94,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x2000, 0x01ff, [ 1, 14,  0], [14,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x1841, 0x0fb8, [18, 18,  0], [18,  2,  3,  4,  5,  6,  7, 18], false),
        capture(0x0000, 0x2000, [ 9,  3,  2], [96,  2,  3,  4,  5,  6,  7,  8], false),
    ],
    // fidivr_m32
    [
        capture(0x0020, 0x2000, [ 1, 58,  2], [97,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x3820, 0x3fff, [ 1, 60,  0], [98,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x3020, 0x1fff, [ 1, 14,  0], [14,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x4024, 0xfff0, [ 1, 62,  2], [99,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0841, 0x800b, [ 1, 18,  0], [18,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x2820, 0xc3ff, [ 1, 64,  0], [100,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x0020, 0x2000, [ 1, 64,  2], [100,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x1220, 0xf00f, [ 1,  3,  0], [94,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x0020, 0x2000, [ 1, 66,  2], [99,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0041, 0xfffa, [18, 67, 18], [18, 18,  3,  4,  5,  6,  7,  8], false),
        capture(0x0061, 0xfff8, [ 1, 67, 18], [97, 18,  3,  4,  5,  6,  7,  8], false),
        capture(0x3800, 0x7fff, [ 1, 14,  0], [14,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x0000, 0x2001, [ 1, 14,  2], [14,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x0000, 0x2000, [ 1, 68,  2], [101,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x3220, 0x0fff, [ 1, 70,  0], [102,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x0020, 0x2000, [ 1, 72,  2], [103,  2,  3,  4,  5,  6,  7,  8], false),
        capture(0x3861, 0x3fff, [ 1, 74,  0], [101,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x2220, 0x00ff, [ 1, 75,  0], [104,  2,  3,  4,  5,  6,  7,  1], false),
        capture(0x1841, 0x0fb8, [18, 18,  0], [18,  2,  3,  4,  5,  6,  7, 18], false),
        capture(0x0028, 0x2002, [ 9, 77,  2], [15,  2,  3,  4,  5,  6,  7,  8], false),
    ],
];

// Behavior.dll +0x5591c computes 3 / 2 with the same raw registers and
// operand in all four cases. Only the input status and tags change.
#[rustfmt::skip]
const TOP_CAPTURES: [(u16, u16, Capture); 4] = [
    (0x0000, 0x0000, capture(0x0000, 0x2000, [ 8,  1,  2], [26,  2,  3,  4,  5,  6,  7,  8], false)), // full, TOP=0
    (0x0800, 0x0000, capture(0x0841, 0x800b, [18,  1,  0], [18,  2,  3,  4,  5,  6,  7, 18], false)), // full, TOP=1
    (0x0000, 0xfffc, capture(0x0041, 0xfff8, [ 8,  1, 18], [26, 18,  3,  4,  5,  6,  7,  8], false)), // one occupied, TOP=0
    (0x3800, 0x3fff, capture(0x3800, 0x3fff, [ 8,  1,  0], [26,  2,  3,  4,  5,  6,  7,  8], false)), // one occupied, TOP=7
];

fn top_input(status: u16, tags: u16) -> Input {
    Input {
        eax: 0xd1b1_0000,
        status,
        tags,
        st: [1, 2, 3, 4, 5, 6, 7, 8],
        operand: 0x4000_0000_4000_0000,
    }
}

fn real(index: u8) -> Real {
    REALS[usize::from(index)].to_le_bytes()[..10]
        .try_into()
        .unwrap()
}

fn write_stack(packet: &mut [u8; PACKET_SIZE], stack: &X87Stack) {
    packet[60..62].copy_from_slice(&stack.status.to_le_bytes());
    packet[62..64].copy_from_slice(&stack.tags.to_le_bytes());
    for (bytes, value) in packet[64..144].chunks_exact_mut(10).zip(&stack.st) {
        bytes.copy_from_slice(value);
    }
}

impl Input {
    fn packet(&self) -> [u8; PACKET_SIZE] {
        let mut packet = [0xa5; PACKET_SIZE];
        packet[56..60].copy_from_slice(&self.eax.to_le_bytes());
        packet[144..152].copy_from_slice(&self.operand.to_le_bytes());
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
    fn packet(&self, mut packet: [u8; PACKET_SIZE], return_bytes: u32) -> [u8; PACKET_SIZE] {
        for (offset, index) in [0, 12, 44].into_iter().zip(self.stores) {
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
        packet[152..156].copy_from_slice(&return_bytes.to_le_bytes());
        packet
    }
}

fn run_packet(divide: MemoryDivide, packet: &mut [u8]) -> u32 {
    let packet: &mut [u8; PACKET_SIZE] = packet.try_into().unwrap();
    let eax = u32::from_le_bytes(packet[56..60].try_into().unwrap());
    let operand: [u8; 8] = packet[144..152].try_into().unwrap();
    let mut stack = X87Stack {
        status: u16::from_le_bytes(packet[60..62].try_into().unwrap()),
        tags: u16::from_le_bytes(packet[62..64].try_into().unwrap()),
        st: core::array::from_fn(|index| {
            let offset = 64 + index * 10;
            packet[offset..offset + 10].try_into().unwrap()
        }),
    };

    let (frame, spill) = packet[..56].split_at_mut(44);
    let (eax, return_bytes) = divide(
        frame.try_into().unwrap(),
        spill.try_into().unwrap(),
        &mut stack,
        eax,
        &operand,
    );
    write_stack(packet, &stack);
    packet[152..156].copy_from_slice(&return_bytes.to_le_bytes());
    eax
}

fn assert_packet(
    divide: MemoryDivide,
    input: &Input,
    captured: &Capture,
    return_bytes: u32,
    context: std::fmt::Arguments<'_>,
) {
    let mut packet = input.packet();
    let expected = captured.packet(packet, return_bytes);
    let eax = run_packet(divide, &mut packet);
    assert_eq!(eax, input.eax, "{context}, EAX");
    for (offset, (actual, expected)) in packet.into_iter().zip(expected).enumerate() {
        assert_eq!(actual, expected, "{context}, offset {offset:#04x}");
    }
}

#[test]
fn memory_divisions_match_captured_packets() {
    for (module, entries) in MODULES {
        for (column, (rva, divide)) in entries.into_iter().enumerate() {
            for (index, (input, captured)) in INPUTS.iter().zip(&CAPTURES[column]).enumerate() {
                assert_packet(
                    divide,
                    input,
                    captured,
                    RETURN_BYTES[column],
                    format_args!("{module} RVA {rva:#x}, vector {index}"),
                );
            }
        }
    }
}

#[test]
fn behavior_fdiv_m32_uses_top_with_full_and_sparse_stacks() {
    let (rva, divide) = BEHAVIOR_FDIV_M32;
    for (status, tags, captured) in &TOP_CAPTURES {
        let input = top_input(*status, *tags);
        assert_packet(
            divide,
            &input,
            captured,
            RETURN_BYTES[0],
            format_args!("Behavior.dll RVA {rva:#x}, status {status:#06x}, tags {tags:#06x}"),
        );
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn memory_divisions_match_original() {
    let inputs: Vec<_> = INPUTS.iter().map(|input| input.packet().to_vec()).collect();
    let mut behavior_fdiv_m32_inputs = inputs.clone();
    behavior_fdiv_m32_inputs.extend(
        TOP_CAPTURES
            .iter()
            .map(|&(status, tags, _)| top_input(status, tags).packet().to_vec()),
    );
    for (module, entries) in MODULES {
        for (rva, divide) in entries {
            let inputs = if module == "Behavior.dll" && rva == BEHAVIOR_FDIV_M32.0 {
                &behavior_fdiv_m32_inputs
            } else {
                &inputs
            };
            compare_abi(module, rva, 0, "divmemory", inputs, |packet| {
                run_packet(divide, packet)
            });
        }
    }
}
