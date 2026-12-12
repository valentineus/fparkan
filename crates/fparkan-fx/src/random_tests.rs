use crate::{advance_native_fx_random_state, oracle::compare_abi};
use fparkan_x87::{effect::random_offset, fst32};

const SCRATCH: u32 = 0xdead_beef;
const ZERO_SLOT: u32 = 0x5555_5555;

// GOG Effect.dll SHA-256 386a3e8db1ce23f61957825d633c7dae1ed40c25cab0cf10a534385fd7cee789.
#[test]
fn advance_random_state_matches_captured_vectors() {
    // Seed, updated state, EAX.
    let cases = [
        (0, 0, 0),
        (1, 0x0002_0002, 2),
        (0x8000, 0, 0),
        (0xffff, 0xfffe_fffe, 0xfffe),
        (0x0001_0000, 0x0001_0001, 1),
        (0x8000_0000, 0xc000_8000, 0xc000),
        (0xffff_ffff, 0x7ffe_0001, 0x7ffe),
        (0x1234_5678, 0xb7de_bec4, 0xb7de),
        (0x7654_3210, 0x295e_1274, 0x295e),
        (0xa5a5_5a5a, 0x43c3_1111, 0x43c3),
        (0xdead_beef, 0xcc25_a373, 0xcc25),
    ];
    for (seed, expected_state, expected_eax) in cases {
        let mut state = seed;
        let eax = advance_native_fx_random_state(&mut state);
        assert_eq!(
            (state, eax),
            (expected_state, expected_eax),
            "seed {seed:08x}"
        );
    }
}

#[test]
fn random_offset_matches_captured_vectors() {
    // Seed, width bits, updated state, scratch bits, EAX, ST0 in memory order, FST32 bits.
    #[rustfmt::skip]
    let cases = [
        (0x1234_5678, 0x3dcc_cccd, 0xb7de_bec4, 0x35cc_cccd, 0xb7de, [0, 0, 0, 0, 0, 0x66, 0xc6, 0xb2, 0xf9, 0x3f], 0x3cb2_c666),
        (0xffff_ffff, 0x3dcc_cccd, 0x7ffe_0001, 0x35cc_cccd, 0x7ffe, [0, 0, 0, 0, 0, 0, 0xc0, 0xcc, 0xec, 0xbf], 0xb64c_c000),
        (1,           0x0000_8001, 0x0002_0002, 1,           2,      [0, 0, 0, 0, 0, 0, 0xfa, 0xff, 0x77, 0xbf], 0x8000_3ffe),
        (0x1234_5678, 1,           0xb7de_bec4, 0,           0xb7de, [0, 0, 0, 0, 0, 0, 0, 0x80, 0x69, 0xbf],    0x8000_0000),
        (0x1234_5678, 0x8000_0000, 0xb7de_bec4, 0x8000_0000, 0xb7de, [0; 10],                                     0),
        (0,           0x7f80_0000, 0,           0x7f80_0000, 0,      [0, 0, 0, 0, 0, 0, 0, 0xc0, 0xff, 0xff],    0xffc0_0000),
        (0x1234_5678, 0x7f80_1234, 0xb7de_bec4, 0x7fc0_1234, 0xb7de, [0, 0, 0, 0, 0, 0x34, 0x12, 0xc0, 0xff, 0x7f], 0x7fc0_1234),
    ];
    for (seed, width, state, scratch, expected_eax, expected_st0, expected_fst32) in cases {
        let mut globals = [seed, SCRATCH, ZERO_SLOT];
        let (eax, st0) = random_offset(&mut globals, f32::from_bits(width));
        assert_eq!(
            (globals, eax, st0, fst32(st0).to_bits()),
            (
                [state, scratch, 0],
                expected_eax,
                expected_st0,
                expected_fst32
            ),
            "seed {seed:08x}, width {width:08x}"
        );
    }
}

#[test]
#[ignore = "requires GOG Effect.dll and the x86 oracle"]
fn compare_gog_fx_random_state() {
    let single_bits = (0..32).map(|bit| 1_u32 << bit);
    let inputs: Vec<_> = [
        0,
        u32::MAX,
        0x0000_ffff,
        0xffff_0000,
        0x7fff_8000,
        0x8000_7fff,
        0x1234_5678,
        0x7654_3210,
        0xa5a5_5a5a,
        0xdead_beef,
    ]
    .into_iter()
    .chain(single_bits.clone())
    .chain(single_bits.map(|seed| !seed))
    .map(|seed| {
        [0x1357_9bdf, seed, 0x2468_ace0]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect()
    })
    .collect();
    compare_abi("Effect.dll", 0x2220, 0, "fxrng", &inputs, |packet| {
        let mut state = u32::from_le_bytes(packet[4..8].try_into().unwrap());
        let eax = advance_native_fx_random_state(&mut state);
        packet[4..8].copy_from_slice(&state.to_le_bytes());
        u32::from(eax)
    });
}

#[test]
#[ignore = "requires GOG Effect.dll and the x86 oracle"]
fn compare_gog_fx_random_offset() {
    let seeds = [
        0,
        1,
        0x8000,
        0xffff,
        0x0001_0000,
        0x8000_0000,
        u32::MAX,
        0x1234_5678,
        0xa5a5_5a5a,
        0xdead_beef,
    ];
    let widths = [
        0x3f80_0000,
        0,
        0x8000_0000,
        0x3dcc_cccd,
        0xc049_0fdb,
        0x7f7f_ffff,
        1,
        0x0080_0000,
        0x8001,
        0x7f80_0000,
        0xff80_0000,
        0x7fc0_1234,
        0x7f80_1234,
    ];
    let inputs: Vec<_> = seeds
        .into_iter()
        .flat_map(|seed| {
            widths.map(|width| {
                [seed, SCRATCH, ZERO_SLOT, width]
                    .into_iter()
                    .flat_map(u32::to_le_bytes)
                    .chain([0xa5; 10])
                    .collect()
            })
        })
        .collect();
    compare_abi("Effect.dll", 0x2680, 0x2_3688, "fxrng", &inputs, |packet| {
        let word = |offset| u32::from_le_bytes(packet[offset..offset + 4].try_into().unwrap());
        let mut globals = [word(0), word(4), word(8)];
        let (eax, st0) = random_offset(&mut globals, f32::from_bits(word(12)));
        for (slot, value) in packet[..12].chunks_exact_mut(4).zip(globals) {
            slot.copy_from_slice(&value.to_le_bytes());
        }
        packet[16..26].copy_from_slice(&st0);
        eax
    });
}
