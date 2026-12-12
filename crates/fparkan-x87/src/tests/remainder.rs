use crate::{ai, behavior, control, effect, oracle::compare_abi, Real, X87Stack};

type Remainder = fn(&mut [u8; 48], &mut X87Stack, &mut u16, u32, u32) -> u32;

// GOG module hashes are recorded in docs/reference/original-binaries.md.
const MODULES: [(&str, [(u32, Remainder); 8]); 4] = [
    (
        "ai.dll",
        [
            (0x322f6, ai::remainder::fprem_core),
            (0x324fc, ai::remainder::fprem_pair),
            (0x325ae, ai::remainder::fprem1_core),
            (0x327b4, ai::remainder::fprem1_pair),
            (0x32869, ai::remainder::fprem_call),
            (0x3286f, ai::remainder::fprem1_call),
            (0x32875, ai::remainder::fpatan),
            (0x32878, ai::remainder::fptan),
        ],
    ),
    (
        "Behavior.dll",
        [
            (0x55b46, behavior::remainder::fprem_core),
            (0x55d4c, behavior::remainder::fprem_pair),
            (0x55dfe, behavior::remainder::fprem1_core),
            (0x56004, behavior::remainder::fprem1_pair),
            (0x560b9, behavior::remainder::fprem_call),
            (0x560bf, behavior::remainder::fprem1_call),
            (0x560c5, behavior::remainder::fpatan),
            (0x560c8, behavior::remainder::fptan),
        ],
    ),
    (
        "Control.dll",
        [
            (0x38516, control::remainder::fprem_core),
            (0x3871c, control::remainder::fprem_pair),
            (0x387ce, control::remainder::fprem1_core),
            (0x389d4, control::remainder::fprem1_pair),
            (0x38a89, control::remainder::fprem_call),
            (0x38a8f, control::remainder::fprem1_call),
            (0x38a95, control::remainder::fpatan),
            (0x38a98, control::remainder::fptan),
        ],
    ),
    (
        "Effect.dll",
        [
            (0x1a2b6, effect::remainder::fprem_core),
            (0x1a4bc, effect::remainder::fprem_pair),
            (0x1a56e, effect::remainder::fprem1_core),
            (0x1a774, effect::remainder::fprem1_pair),
            (0x1a829, effect::remainder::fprem_call),
            (0x1a82f, effect::remainder::fprem1_call),
            (0x1a835, effect::remainder::fpatan),
            (0x1a838, effect::remainder::fptan),
        ],
    ),
];

type Packet = [u8; 160];

struct StackBits {
    status: u16,
    tags: u16,
    st: [u8; 8],
}

const fn stack(status: u16, tags: u16, st: [u8; 8]) -> StackBits {
    StackBits { status, tags, st }
}

struct Input {
    edx: u32,
    frame_values: [u8; 3],
    stack: StackBits,
}

const EMPTY_FRAME: [u8; 3] = [0; 3];
const NO_SAVED_WORDS: [u16; 5] = [0xa5a5; 5];

const fn core_input(edx: u32, frame_values: [u8; 3]) -> Input {
    Input {
        edx,
        frame_values,
        stack: CORE_INPUT_STACK,
    }
}

const fn stack_input(edx: u32, stack: StackBits) -> Input {
    Input {
        edx,
        frame_values: EMPTY_FRAME,
        stack,
    }
}

struct Capture {
    eax: u32,
    frame_values: [u8; 3],
    frame_words: [u16; 5],
    stack: StackBits,
    control: u16,
}

const fn saved_words(control: u16, temporary: u16, status: u16) -> [u16; 5] {
    [control, 0xa5a5, temporary, 0xa5a5, status]
}

const fn capture(
    eax: u32,
    frame_values: [u8; 3],
    frame_words: [u16; 5],
    stack: StackBits,
    control: u16,
) -> Capture {
    Capture {
        eax,
        frame_values,
        frame_words,
        stack,
        control,
    }
}

const CORE_INPUT_STACK: StackBits = stack(0x0000, 0xffff, [1, 2, 3, 4, 5, 6, 7, 8]);

// Entry 0 is the untouched frame sentinel. All values are raw binary80 bits.
const REALS: [u128; 55] = [
    0xa5a5_a5a5_a5a5_a5a5_a5a5,
    0x4007_8000_0000_0000_0000,
    0x4008_8000_0000_0000_0000,
    0x4001_8000_0000_0000_0000,
    0x4002_8000_0000_0000_0000,
    0x4003_8000_0000_0000_0000,
    0x4004_8000_0000_0000_0000,
    0x4005_8000_0000_0000_0000,
    0x4006_8000_0000_0000_0000,
    0x4000_8000_0000_0000_0000,
    0xc000_8000_0000_0000_0000,
    0x4001_e000_0000_0000_0000,
    0x3fff_8700_0000_0000_0000,
    0x7fff_8f00_0000_0000_0000,
    0x3fff_8000_0000_0000_0000,
    0x3fff_8f00_0000_0000_0000,
    0x0000_0000_0000_0000_0001,
    0x7fff_8000_0000_0000_0000,
    0xc001_e000_0000_0000_0000,
    0x41f3_8000_0000_0000_0000,
    0x0000_0000_0000_0000_0000,
    0x7fff_c000_0000_0000_0007,
    0x8000_0000_0000_0000_0000,
    0x0000_0000_0000_0000_0003,
    0x7fbe_8000_0000_0000_0000,
    0x7fbf_8000_0000_0000_0000,
    0x41fe_8000_0000_0000_0000,
    0x0000_8000_0000_0000_0000,
    0xbfff_8000_0000_0000_0000,
    0x403e_8000_0000_0000_0000,
    0x403d_8000_0000_0000_0000,
    0x3ffe_ac00_0000_0000_0000,
    0x7fff_cf00_0000_0000_0000,
    0xffff_c000_0000_0000_0000,
    0x3ffd_9800_0000_0000_0000,
    0x3fbf_8000_0000_0000_0000,
    0xbfbf_8000_0000_0000_0000,
    0x0003_c000_0000_0000_0000,
    0x0002_8000_0000_0000_0000,
    0x7ffe_8000_0000_0000_0000,
    0x0041_8000_0000_0000_0000,
    0x403f_8000_0000_0000_0000,
    0xbffd_c400_0000_0000_0000,
    0xbffb_f000_0000_0000_0000,
    0x3fff_8db7_0c97_5df2_2363,
    0x4000_8234_5456_726f_b083,
    0x4000_c90f_daa2_2168_c235,
    0x3ffe_c90f_daa2_2168_c235,
    0x3fc1_8000_0000_0000_0000,
    0x3fc2_8000_0000_0000_0000,
    0x3ffd_8e7d_4afb_d46e_72ab,
    0x3fff_c759_22e5_f71d_2dc6,
    0xbfff_c759_22e5_f71d_2dc6,
    0x3fff_8002_6c65_41a0_88b0,
    0x3ffe_df17_3709_f753_c4c1,
];

#[rustfmt::skip]
const CORE_INPUTS: [Input; 16] = [
    core_input(0x0000_0000, [ 9, 10, 11]),
    core_input(0x0000_0000, [12, 10, 11]),
    core_input(0x0000_0000, [13, 10, 14]),
    core_input(0x0000_0000, [15, 10, 16]),
    core_input(0x0000_0000, [15, 10, 17]),
    core_input(0x0000_0000, [15, 10, 11]),
    core_input(0x0000_0000, [15, 10, 14]),
    core_input(0x0000_0001, [ 9, 10, 11]),
    core_input(0x0000_0002, [ 9, 10, 11]),
    core_input(0x0000_0003, [ 9, 10, 11]),
    core_input(0xffff_ffff, [ 9, 10, 18]),
    core_input(0x0000_0000, [ 9, 10, 19]),
    core_input(0x0000_0000, [20, 10, 14]),
    core_input(0x0000_0000, [ 9, 10, 17]),
    core_input(0x0000_0000, [14, 10, 21]),
    core_input(0x0000_0000, [ 9, 10, 22]),
];

#[rustfmt::skip]
const PAIR_INPUTS: [Input; 18] = [
    stack_input(0x1234_0000, stack(0x3000, 0x0fff, [11,  9,  3,  4,  5,  6,  7,  8])),
    stack_input(0x1234_0001, stack(0x3000, 0x0fff, [18,  9,  3,  4,  5,  6,  7,  8])),
    stack_input(0x1234_0002, stack(0x3000, 0x0fff, [14, 15,  3,  4,  5,  6,  7,  8])),
    stack_input(0x1234_0003, stack(0x3000, 0x0fff, [14, 20,  3,  4,  5,  6,  7,  8])),
    stack_input(0x1234_0004, stack(0x3000, 0x0fff, [14, 22,  3,  4,  5,  6,  7,  8])),
    stack_input(0x1234_0005, stack(0x3000, 0x0fff, [16, 23,  3,  4,  5,  6,  7,  8])),
    stack_input(0x1234_0006, stack(0x3000, 0x0fff, [24, 16,  3,  4,  5,  6,  7,  8])),
    stack_input(0x1234_0007, stack(0x3000, 0x0fff, [25, 16,  3,  4,  5,  6,  7,  8])),
    stack_input(0x1234_0008, stack(0x3000, 0x0fff, [17, 16,  3,  4,  5,  6,  7,  8])),
    stack_input(0x1234_0009, stack(0x3000, 0x0fff, [26,  9,  3,  4,  5,  6,  7,  8])),
    stack_input(0x1234_000a, stack(0x3000, 0x0fff, [14, 27,  3,  4,  5,  6,  7,  8])),
    stack_input(0x1234_000b, stack(0x3000, 0x0fff, [22,  9,  3,  4,  5,  6,  7,  8])),
    stack_input(0x1234_000c, stack(0x3000, 0x0fff, [21, 14,  3,  4,  5,  6,  7,  8])),
    stack_input(0x1234_000d, stack(0x3000, 0x0fff, [14, 17,  3,  4,  5,  6,  7,  8])),
    stack_input(0x1234_000e, stack(0x0400, 0x00ff, [11,  9,  3,  4,  5,  6,  7,  8])),
    stack_input(0x1234_000f, stack(0x3020, 0x0fff, [11,  9,  3,  4,  5,  6,  7,  8])),
    stack_input(0x1234_0010, stack(0x0800, 0x0000, [11,  9,  3,  4,  5,  6,  7,  8])),
    stack_input(0x1234_0011, stack(0x0000, 0xffff, [11,  9,  3,  4,  5,  6,  7,  8])),
];

#[rustfmt::skip]
const TRIG_INPUTS: [Input; 12] = [
    stack_input(0x2345_0000, stack(0x3000, 0x0fff, [14,  9,  3,  4,  5,  6,  7,  8])),
    stack_input(0x2345_0001, stack(0x3000, 0x0fff, [28,  9,  3,  4,  5,  6,  7,  8])),
    stack_input(0x2345_0002, stack(0x3000, 0x0fff, [20, 22,  3,  4,  5,  6,  7,  8])),
    stack_input(0x2345_0003, stack(0x3000, 0x0fff, [22, 20,  3,  4,  5,  6,  7,  8])),
    stack_input(0x2345_0004, stack(0x3000, 0x0fff, [17, 14,  3,  4,  5,  6,  7,  8])),
    stack_input(0x2345_0005, stack(0x3000, 0x0fff, [21, 14,  3,  4,  5,  6,  7,  8])),
    stack_input(0x2345_0006, stack(0x3000, 0x0fff, [16, 16,  3,  4,  5,  6,  7,  8])),
    stack_input(0x2345_0007, stack(0x3000, 0x0fff, [29,  9,  3,  4,  5,  6,  7,  8])),
    stack_input(0x2345_0008, stack(0x3000, 0x0fff, [30,  9,  3,  4,  5,  6,  7,  8])),
    stack_input(0x2345_0009, stack(0x0000, 0x0000, [11,  9,  3,  4,  5,  6,  7,  8])),
    stack_input(0x2345_000a, stack(0x0000, 0xffff, [14,  9,  3,  4,  5,  6,  7,  8])),
    stack_input(0x2345_000b, stack(0x3820, 0x3fff, [11,  9,  3,  4,  5,  6,  7,  8])),
];

// All four GOG DLLs returned identical packets and EAX for each column.
// The two call entries returned the same bytes as their respective pair entries.
#[rustfmt::skip]
const FPREM_CORE: [Capture; 16] = [
    capture(0xface_0000, [ 9, 10, 11], NO_SAVED_WORDS, stack(0x7200, 0x0fff, [14,  9,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_0001, [12, 10, 11], NO_SAVED_WORDS, stack(0x7100, 0x0fff, [31, 12,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_0002, [13, 10, 14], NO_SAVED_WORDS, stack(0x3001, 0xafff, [32, 13,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_0003, [15, 10, 16], NO_SAVED_WORDS, stack(0x3002, 0x2fff, [16, 15,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_0004, [15, 10, 17], NO_SAVED_WORDS, stack(0x3001, 0x2fff, [33, 15,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_0005, [15, 10, 11], NO_SAVED_WORDS, stack(0x7100, 0x0fff, [34, 15,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_0006, [15, 10, 14], NO_SAVED_WORDS, stack(0x3000, 0x0fff, [14, 15,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_0007, [ 9, 10, 11], saved_words(0x007f, 0x037f, 0x7200), stack(0x7200, 0x0fff, [35, 10,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_0008, [ 9, 10, 11], saved_words(0xa5a5, 0xa5a5, 0x7200), stack(0x7200, 0x0fff, [14, 10,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_0009, [ 9, 10, 11], saved_words(0x007f, 0x037f, 0x7200), stack(0x7200, 0x0fff, [35, 10,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_000a, [ 9, 10, 18], saved_words(0x007f, 0x037f, 0x7200), stack(0x7200, 0x0fff, [36, 10,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_000b, [ 9, 10, 19], NO_SAVED_WORDS, stack(0x3400, 0x1fff, [20,  9,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_000c, [20, 10, 14], NO_SAVED_WORDS, stack(0x3001, 0x6fff, [33, 20,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_000d, [ 9, 10, 17], NO_SAVED_WORDS, stack(0x3001, 0x2fff, [33,  9,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_000e, [14, 10, 21], NO_SAVED_WORDS, stack(0x3000, 0x2fff, [21, 14,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_000f, [ 9, 10, 22], NO_SAVED_WORDS, stack(0x3000, 0x1fff, [22,  9,  1,  2,  3,  4,  5,  6]), 0x007f),
];

#[rustfmt::skip]
const FPREM_PAIR: [Capture; 18] = [
    capture(0x4000_8000, [ 9,  0, 11], NO_SAVED_WORDS, stack(0x7200, 0x0fff, [14,  9,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0x4000_8000, [ 9,  0, 18], NO_SAVED_WORDS, stack(0x7200, 0x0fff, [28,  9,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0x3fff_8f00, [15,  0, 14], NO_SAVED_WORDS, stack(0x3000, 0x0fff, [14, 15,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0x0000_0000, [20,  0, 14], NO_SAVED_WORDS, stack(0x3001, 0x6fff, [33, 20,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0x0000_0000, [22,  0, 14], NO_SAVED_WORDS, stack(0x3001, 0x6fff, [33, 22,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0x0000_0000, [37, 23, 38], saved_words(0x007f, 0x037f, 0x3002), stack(0x3002, 0xafff, [16, 23,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0x0000_7fbe, [38, 16, 39], saved_words(0x007f, 0x037f, 0x3402), stack(0x3402, 0x9fff, [20, 16,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0xa5a5_037f, [38, 16, 25], saved_words(0x037f, 0x037f, 0x3402), stack(0x3402, 0x9fff, [20, 16,  3,  4,  5,  6,  7,  8]), 0x037f),
    capture(0xa5a5_037f, [38, 16, 17], saved_words(0x037f, 0x037f, 0x3003), stack(0x3003, 0xafff, [33, 16,  3,  4,  5,  6,  7,  8]), 0x037f),
    capture(0x4000_8000, [ 9,  0, 26], NO_SAVED_WORDS, stack(0x3400, 0x1fff, [20,  9,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0x0000_3fff, [40, 27, 41], saved_words(0x007f, 0x037f, 0x3402), stack(0x3402, 0x9fff, [20, 27,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0x4000_8000, [ 9,  0, 22], NO_SAVED_WORDS, stack(0x3000, 0x1fff, [22,  9,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0x3fff_8000, [14,  0, 21], NO_SAVED_WORDS, stack(0x3000, 0x2fff, [21, 14,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0x7fff_8000, [17,  0, 14], NO_SAVED_WORDS, stack(0x3000, 0x8fff, [14, 17,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0xffff_c000, [33,  0, 33], NO_SAVED_WORDS, stack(0x0041, 0x00fa, [33, 33,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0x4000_8000, [ 9,  0, 11], NO_SAVED_WORDS, stack(0x7220, 0x0fff, [14,  9,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0x4000_8000, [ 9,  0, 11], NO_SAVED_WORDS, stack(0x4a00, 0x0000, [14,  9,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0xffff_c000, [33,  0, 33], NO_SAVED_WORDS, stack(0x0041, 0xfffa, [33, 33,  3,  4,  5,  6,  7,  8]), 0x007f),
];

#[rustfmt::skip]
const FPREM1_CORE: [Capture; 16] = [
    capture(0xface_0000, [ 9, 10, 11], NO_SAVED_WORDS, stack(0x3100, 0x0fff, [28,  9,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_0001, [12, 10, 11], NO_SAVED_WORDS, stack(0x7300, 0x0fff, [42, 12,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_0002, [13, 10, 14], NO_SAVED_WORDS, stack(0x3001, 0xafff, [32, 13,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_0003, [15, 10, 16], NO_SAVED_WORDS, stack(0x3002, 0x2fff, [16, 15,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_0004, [15, 10, 17], NO_SAVED_WORDS, stack(0x3001, 0x2fff, [33, 15,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_0005, [15, 10, 11], NO_SAVED_WORDS, stack(0x7100, 0x0fff, [34, 15,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_0006, [15, 10, 14], NO_SAVED_WORDS, stack(0x3200, 0x0fff, [43, 15,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_0007, [ 9, 10, 11], saved_words(0x007f, 0x037f, 0x3100), stack(0x3100, 0x0fff, [36, 10,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_0008, [ 9, 10, 11], saved_words(0xa5a5, 0xa5a5, 0x3100), stack(0x3100, 0x0fff, [28, 10,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_0009, [ 9, 10, 11], saved_words(0x007f, 0x037f, 0x3100), stack(0x3100, 0x0fff, [36, 10,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_000a, [ 9, 10, 18], saved_words(0x007f, 0x037f, 0x3100), stack(0x3100, 0x0fff, [35, 10,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_000b, [ 9, 10, 19], NO_SAVED_WORDS, stack(0x3400, 0x1fff, [20,  9,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_000c, [20, 10, 14], NO_SAVED_WORDS, stack(0x3001, 0x6fff, [33, 20,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_000d, [ 9, 10, 17], NO_SAVED_WORDS, stack(0x3001, 0x2fff, [33,  9,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_000e, [14, 10, 21], NO_SAVED_WORDS, stack(0x3000, 0x2fff, [21, 14,  1,  2,  3,  4,  5,  6]), 0x007f),
    capture(0xface_000f, [ 9, 10, 22], NO_SAVED_WORDS, stack(0x3000, 0x1fff, [22,  9,  1,  2,  3,  4,  5,  6]), 0x007f),
];

#[rustfmt::skip]
const FPREM1_PAIR: [Capture; 18] = [
    capture(0x4000_8000, [ 9,  0, 11], NO_SAVED_WORDS, stack(0x3100, 0x0fff, [28,  9,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0x4000_8000, [ 9,  0, 18], NO_SAVED_WORDS, stack(0x3100, 0x0fff, [14,  9,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0x3fff_8f00, [15,  0, 14], NO_SAVED_WORDS, stack(0x3200, 0x0fff, [43, 15,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0x0000_0000, [20,  0, 14], NO_SAVED_WORDS, stack(0x3001, 0x6fff, [33, 20,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0x0000_0000, [22,  0, 14], NO_SAVED_WORDS, stack(0x3001, 0x6fff, [33, 22,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0x0000_0000, [37, 23, 38], saved_words(0x007f, 0x037f, 0x3002), stack(0x3002, 0xafff, [16, 23,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0x0000_7fbe, [38, 16, 39], saved_words(0x007f, 0x037f, 0x3402), stack(0x3402, 0x9fff, [20, 16,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0xa5a5_037f, [38, 16, 25], saved_words(0x037f, 0x037f, 0x3402), stack(0x3402, 0x9fff, [20, 16,  3,  4,  5,  6,  7,  8]), 0x037f),
    capture(0xa5a5_037f, [38, 16, 17], saved_words(0x037f, 0x037f, 0x3003), stack(0x3003, 0xafff, [33, 16,  3,  4,  5,  6,  7,  8]), 0x037f),
    capture(0x4000_8000, [ 9,  0, 26], NO_SAVED_WORDS, stack(0x3400, 0x1fff, [20,  9,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0x0000_3fff, [40, 27, 41], saved_words(0x007f, 0x037f, 0x3402), stack(0x3402, 0x9fff, [20, 27,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0x4000_8000, [ 9,  0, 22], NO_SAVED_WORDS, stack(0x3000, 0x1fff, [22,  9,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0x3fff_8000, [14,  0, 21], NO_SAVED_WORDS, stack(0x3000, 0x2fff, [21, 14,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0x7fff_8000, [17,  0, 14], NO_SAVED_WORDS, stack(0x3000, 0x8fff, [14, 17,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0xffff_c000, [33,  0, 33], NO_SAVED_WORDS, stack(0x0041, 0x00fa, [33, 33,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0x4000_8000, [ 9,  0, 11], NO_SAVED_WORDS, stack(0x3120, 0x0fff, [28,  9,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0x4000_8000, [ 9,  0, 11], NO_SAVED_WORDS, stack(0x0900, 0x0000, [28,  9,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0xffff_c000, [33,  0, 33], NO_SAVED_WORDS, stack(0x0041, 0xfffa, [33, 33,  3,  4,  5,  6,  7,  8]), 0x007f),
];

#[rustfmt::skip]
const FPATAN: [Capture; 12] = [
    capture(0xface_0000, EMPTY_FRAME, NO_SAVED_WORDS, stack(0x3820, 0x3fff, [44,  3,  4,  5,  6,  7,  8, 14]), 0x007f),
    capture(0xface_0001, EMPTY_FRAME, NO_SAVED_WORDS, stack(0x3820, 0x3fff, [45,  3,  4,  5,  6,  7,  8, 28]), 0x007f),
    capture(0xface_0002, EMPTY_FRAME, NO_SAVED_WORDS, stack(0x3800, 0x7fff, [22,  3,  4,  5,  6,  7,  8, 20]), 0x007f),
    capture(0xface_0003, EMPTY_FRAME, NO_SAVED_WORDS, stack(0x3a20, 0x3fff, [46,  3,  4,  5,  6,  7,  8, 22]), 0x007f),
    capture(0xface_0004, EMPTY_FRAME, NO_SAVED_WORDS, stack(0x3800, 0x7fff, [20,  3,  4,  5,  6,  7,  8, 17]), 0x007f),
    capture(0xface_0005, EMPTY_FRAME, NO_SAVED_WORDS, stack(0x3800, 0xbfff, [21,  3,  4,  5,  6,  7,  8, 21]), 0x007f),
    capture(0xface_0006, EMPTY_FRAME, NO_SAVED_WORDS, stack(0x3a22, 0x3fff, [47,  3,  4,  5,  6,  7,  8, 16]), 0x007f),
    capture(0xface_0007, EMPTY_FRAME, NO_SAVED_WORDS, stack(0x3a20, 0x3fff, [48,  3,  4,  5,  6,  7,  8, 29]), 0x007f),
    capture(0xface_0008, EMPTY_FRAME, NO_SAVED_WORDS, stack(0x3a20, 0x3fff, [49,  3,  4,  5,  6,  7,  8, 30]), 0x007f),
    capture(0xface_0009, EMPTY_FRAME, NO_SAVED_WORDS, stack(0x0820, 0x0003, [50,  3,  4,  5,  6,  7,  8, 11]), 0x007f),
    capture(0xface_000a, EMPTY_FRAME, NO_SAVED_WORDS, stack(0x0841, 0xfffb, [33,  3,  4,  5,  6,  7,  8, 14]), 0x007f),
    capture(0xface_000b, EMPTY_FRAME, NO_SAVED_WORDS, stack(0x0061, 0xfffe, [33,  3,  4,  5,  6,  7,  8, 11]), 0x007f),
];

#[rustfmt::skip]
const FPTAN: [Capture; 12] = [
    capture(0xface_0000, EMPTY_FRAME, NO_SAVED_WORDS, stack(0x2a20, 0x03ff, [14, 51,  9,  3,  4,  5,  6,  7]), 0x007f),
    capture(0xface_0001, EMPTY_FRAME, NO_SAVED_WORDS, stack(0x2a20, 0x03ff, [14, 52,  9,  3,  4,  5,  6,  7]), 0x007f),
    capture(0xface_0002, EMPTY_FRAME, NO_SAVED_WORDS, stack(0x2800, 0x53ff, [14, 20, 22,  3,  4,  5,  6,  7]), 0x007f),
    capture(0xface_0003, EMPTY_FRAME, NO_SAVED_WORDS, stack(0x2800, 0x53ff, [14, 22, 20,  3,  4,  5,  6,  7]), 0x007f),
    capture(0xface_0004, EMPTY_FRAME, NO_SAVED_WORDS, stack(0x2801, 0x2bff, [33, 33, 14,  3,  4,  5,  6,  7]), 0x007f),
    capture(0xface_0005, EMPTY_FRAME, NO_SAVED_WORDS, stack(0x2800, 0x2bff, [21, 21, 14,  3,  4,  5,  6,  7]), 0x007f),
    capture(0xface_0006, EMPTY_FRAME, NO_SAVED_WORDS, stack(0x2832, 0xa3ff, [14, 16, 16,  3,  4,  5,  6,  7]), 0x007f),
    capture(0xface_0007, EMPTY_FRAME, NO_SAVED_WORDS, stack(0x3400, 0x0fff, [29,  9,  3,  4,  5,  6,  7,  8]), 0x007f),
    capture(0xface_0008, EMPTY_FRAME, NO_SAVED_WORDS, stack(0x2820, 0x03ff, [14, 53,  9,  3,  4,  5,  6,  7]), 0x007f),
    capture(0xface_0009, EMPTY_FRAME, NO_SAVED_WORDS, stack(0x3a41, 0x8002, [33, 33,  9,  3,  4,  5,  6,  7]), 0x007f),
    capture(0xface_000a, EMPTY_FRAME, NO_SAVED_WORDS, stack(0x3841, 0xbffe, [33, 33,  9,  3,  4,  5,  6,  7]), 0x007f),
    capture(0xface_000b, EMPTY_FRAME, NO_SAVED_WORDS, stack(0x3020, 0x0fff, [14, 54,  9,  3,  4,  5,  6,  7]), 0x007f),
];

struct Vectors {
    abi: &'static str,
    inputs: &'static [Input],
    captures: &'static [Capture],
}

const fn vectors(
    abi: &'static str,
    inputs: &'static [Input],
    captures: &'static [Capture],
) -> Vectors {
    Vectors {
        abi,
        inputs,
        captures,
    }
}

const VECTORS: [Vectors; 8] = [
    vectors("remcore", &CORE_INPUTS, &FPREM_CORE),
    vectors("rempair", &PAIR_INPUTS, &FPREM_PAIR),
    vectors("remcore", &CORE_INPUTS, &FPREM1_CORE),
    vectors("rempair", &PAIR_INPUTS, &FPREM1_PAIR),
    vectors("rementry", &PAIR_INPUTS, &FPREM_PAIR),
    vectors("rementry", &PAIR_INPUTS, &FPREM1_PAIR),
    vectors("rementry", &TRIG_INPUTS, &FPATAN),
    vectors("rementry", &TRIG_INPUTS, &FPTAN),
];

fn real(index: u8) -> Real {
    REALS[usize::from(index)].to_le_bytes()[..10]
        .try_into()
        .unwrap()
}

fn write_frame_values(packet: &mut Packet, values: [u8; 3]) {
    for (offset, index) in [0, 12, 24].into_iter().zip(values) {
        packet[offset..offset + 10].copy_from_slice(&real(index));
    }
}

fn write_stack(packet: &mut Packet, stack: &X87Stack) {
    packet[56..58].copy_from_slice(&stack.status.to_le_bytes());
    packet[58..60].copy_from_slice(&stack.tags.to_le_bytes());
    for (bytes, value) in packet[60..140].chunks_exact_mut(10).zip(&stack.st) {
        bytes.copy_from_slice(value);
    }
}

impl StackBits {
    fn to_stack(&self) -> X87Stack {
        X87Stack {
            status: self.status,
            tags: self.tags,
            st: self.st.map(real),
        }
    }
}

impl Input {
    fn packet(&self, index: u32) -> Packet {
        let mut packet = [0xa5; 160];
        write_frame_values(&mut packet, self.frame_values);
        packet[48..52].copy_from_slice(&(0xface_0000 + index).to_le_bytes());
        packet[52..56].copy_from_slice(&self.edx.to_le_bytes());
        write_stack(&mut packet, &self.stack.to_stack());
        packet[140..144].copy_from_slice(&0x0bad_f00d_u32.to_le_bytes());
        packet[144..148].copy_from_slice(&0xbadc_afe0_u32.to_le_bytes());
        packet
    }
}

impl Capture {
    fn packet(&self, mut packet: Packet) -> Packet {
        write_frame_values(&mut packet, self.frame_values);
        for (bytes, word) in packet[36..46].chunks_exact_mut(2).zip(self.frame_words) {
            bytes.copy_from_slice(&word.to_le_bytes());
        }
        write_stack(&mut packet, &self.stack.to_stack());
        packet[148..150].copy_from_slice(&self.control.to_le_bytes());
        packet
    }
}

fn run_packet(remainder: Remainder, packet: &mut [u8]) -> u32 {
    let packet: &mut Packet = packet.try_into().unwrap();
    let eax = u32::from_le_bytes(packet[48..52].try_into().unwrap());
    let edx = u32::from_le_bytes(packet[52..56].try_into().unwrap());
    let mut stack = X87Stack {
        status: u16::from_le_bytes(packet[56..58].try_into().unwrap()),
        tags: u16::from_le_bytes(packet[58..60].try_into().unwrap()),
        st: core::array::from_fn(|index| {
            let offset = 60 + index * 10;
            packet[offset..offset + 10].try_into().unwrap()
        }),
    };
    let mut control = 0x007f;
    let returned_eax = remainder(
        (&mut packet[..48]).try_into().unwrap(),
        &mut stack,
        &mut control,
        eax,
        edx,
    );
    write_stack(packet, &stack);
    packet[148..150].copy_from_slice(&control.to_le_bytes());
    returned_eax
}

#[test]
fn remainder_and_trig_match_captured_packets() {
    for (module, entries) in MODULES {
        for ((rva, remainder), vectors) in entries.into_iter().zip(VECTORS) {
            assert_eq!(vectors.inputs.len(), vectors.captures.len());
            for (index, (input, captured)) in
                vectors.inputs.iter().zip(vectors.captures).enumerate()
            {
                let mut packet = input.packet(index as u32);
                let expected = captured.packet(packet);
                let eax = run_packet(remainder, &mut packet);
                let case = format_args!("{module} RVA {rva:#x}, vector {index}");
                assert_eq!(eax, captured.eax, "{case}, EAX");
                for (offset, (actual, expected)) in packet.into_iter().zip(expected).enumerate() {
                    assert_eq!(actual, expected, "{case}, offset {offset:#04x}");
                }
            }
        }
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn remainder_and_trig_match_original() {
    for (module, entries) in MODULES {
        for ((rva, remainder), vectors) in entries.into_iter().zip(VECTORS) {
            let inputs: Vec<_> = vectors
                .inputs
                .iter()
                .enumerate()
                .map(|(index, input)| input.packet(index as u32).to_vec())
                .collect();
            compare_abi(module, rva, 0, vectors.abi, &inputs, |packet| {
                run_packet(remainder, packet)
            });
        }
    }
}

#[test]
fn remainder_cores_cannot_enter_software_reduction() {
    // In both cores the first check requires bits 0..2 of frame[7] to be 111:
    // that byte occupies bits 8..15 of the little-endian dword at frame[6].
    // At the last check the same byte occupies bits 24..31 of the dword at
    // frame[4]. Doubling shifts left by one and preserves bits 0..6 of the
    // byte at positions 25..31. Lower bytes can only affect bits 1..24.
    // Thus a zero result requires bits 0..6 of frame[7] to be zero. The
    // simultaneous predicates imply a contradiction for every frame, so
    // no native input can reach either software reduction loop.
    for byte7 in u8::MIN..=u8::MAX {
        let dword6_byte7 = u32::from(byte7) << 8;
        let dword4_byte7 = u32::from(byte7) << 24;
        let passes_first = ((dword6_byte7 ^ 0x700) & 0x700) == 0;
        let passes_last_byte7 = dword4_byte7.wrapping_mul(2) == 0;
        assert!(
            !(passes_first && passes_last_byte7),
            "frame[7] = {byte7:#04x}"
        );
    }
}
