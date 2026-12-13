use crate::{
    ngi32::{projection_matrix, view_matrix},
    oracle::compare_abi,
};

const PACKET_LEN: usize = 0x8c4;
const VIEWPORT: usize = 0x18;
const PARAMS: usize = 0x38;
const INVERSE_FAR: usize = 0x58;
const MODE: usize = 0x118;
const CAMERA: usize = 0x844;
const MATRIX: usize = 0x884;
const CANARY_BYTE: u8 = 0xa5;
const CANARY_WORD: u32 = u32::from_le_bytes([CANARY_BYTE; 4]);

struct ProjectionVector {
    viewport: [i32; 4],
    mode: u8,
    params: [u32; 8],
    inverse_far: u32,
    matrix_entries: [u32; 7],
}

const PROJECTION_ENTRIES: [usize; 7] = [0, 5, 8, 9, 10, 11, 14];

// GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
// RVA 0x7030. Parameters in order: near, far, left shift, top shift, span X,
// span Y, distance, field of view. All other matrix entries are positive zero.
#[rustfmt::skip]
const PROJECTION: [ProjectionVector; 9] = [
    ProjectionVector {
        viewport: [0, 0, 800, 600], mode: 0x01,
        params: [0x3f00_0000, 0x442f_0000, CANARY_WORD, CANARY_WORD,
                 CANARY_WORD, CANARY_WORD, CANARY_WORD, 0x3f85_1eb8],
        inverse_far: 0x3abb_3ee7,
        matrix_entries: [0x3f5e_2966, 0x3f94_1b9a, 0, 0, 0x3efe_95a0, 0x3efe_6712, 0xbe7e_95a0],
    },
    ProjectionVector {
        viewport: [0, 0, 1_024, 768], mode: 0x01,
        params: [0x3f00_0000, 0x442f_0000, CANARY_WORD, CANARY_WORD,
                 CANARY_WORD, CANARY_WORD, CANARY_WORD, 0x3fa6_6666],
        inverse_far: 0x3abb_3ee7,
        matrix_entries: [0x3f4b_cc26, 0x3f87_dd6f, 0, 0, 0x3f1b_09d9, 0x3f1a_ed7f, 0xbe9b_09d9],
    },
    // Nonzero mode other than 1 and a viewport with an offset origin.
    ProjectionVector {
        viewport: [-24, 13, 1_896, 1_093], mode: 0xff,
        params: [0x3e00_0000, 0x45fa_0000, CANARY_WORD, CANARY_WORD,
                 CANARY_WORD, CANARY_WORD, CANARY_WORD, 0x3f4a_3d71],
        inverse_far: 0x3903_126f,
        matrix_entries: [0x3f6c_4981, 0x3fd2_0873, 0, 0, 0x3ec5_065f, 0x3ec5_0595, 0xbd45_065f],
    },
    ProjectionVector {
        viewport: [0, 0, 1_366, 768], mode: 0x01,
        params: [0x4030_0000, 0x43f9_e000, CANARY_WORD, CANARY_WORD,
                 CANARY_WORD, CANARY_WORD, CANARY_WORD, 0x3f8f_5c29],
        inverse_far: 0x3b03_2338,
        matrix_entries: [0x3f58_e5b6, 0x3fc0_e449, 0, 0, 0x3f08_bc71, 0x3f07_fbd2, 0xbfbc_031b],
    },
    // Dimensions beyond the range of consecutive f32 integers.
    ProjectionVector {
        viewport: [0, 0, 16_777_217, 16_777_219], mode: 0x01,
        params: [0x3dcc_cccd, 0x447a_0000, CANARY_WORD, CANARY_WORD,
                 CANARY_WORD, CANARY_WORD, CANARY_WORD, 0x3fc8_f5c3],
        inverse_far: 0x3a83_126f,
        matrix_entries: [0x3f35_1765, 0x3f35_1764, 0, 0, 0x3f34_f721, 0x3f34_f27f, 0xbd90_c5b4],
    },
    // Zero viewport height, zero FOV, and coincident depth planes.
    ProjectionVector {
        viewport: [0, 0, 800, 0], mode: 0x01,
        params: [0x3f80_0000, 0x3f80_0000, CANARY_WORD, CANARY_WORD,
                 CANARY_WORD, CANARY_WORD, CANARY_WORD, 0],
        inverse_far: 0x3f80_0000,
        matrix_entries: [0x3f80_0000, 0x7f80_0000, 0, 0, 0xffc0_0000, 0, 0x7fc0_0000],
    },
    // Shifted projection window.
    ProjectionVector {
        viewport: [0, 0, 0, 0], mode: 0x00,
        params: [0x3f00_0000, 0x442f_0000, 0xc39c_3adc, 0xc2fd_cf91,
                 0x43e4_a7ac, 0x438c_d694, 0x420c_0000, 0],
        inverse_far: 0x3abb_3ee7,
        matrix_entries: [0x3e1c_be22, 0x3e7e_79f7, 0xbebb_a781, 0xbdca_9a95, 0x3f80_176c, 0x3f80_0000, 0xbf00_176c],
    },
    // Centered projection window with a negative zero matrix entry.
    ProjectionVector {
        viewport: [0, 0, 0, 0], mode: 0x00,
        params: [0x3e00_0000, 0x4480_0000, 0xc280_0000, 0xc1c0_0000,
                 0x4300_0000, 0x4240_0000, 0x4234_0000, 0],
        inverse_far: 0x3a80_0000,
        matrix_entries: [0x3f34_0000, 0x3ff0_0000, 0, 0x8000_0000, 0x3f80_0400, 0x3f80_0000, 0xbe00_0400],
    },
    // Degenerate projection window, including zero far plane.
    ProjectionVector {
        viewport: [0, 0, 0, 0], mode: 0x00,
        params: [0, 0, 0, 0,
                 0, 0, 0, 0],
        inverse_far: 0x7f80_0000,
        matrix_entries: [0xffc0_0000, 0xffc0_0000, 0xffc0_0000, 0x7fc0_0000, 0xffc0_0000, 0x3f80_0000, 0x7fc0_0000],
    },
];

struct ViewVector {
    camera: [u32; 16],
    matrix: [u32; 16],
}

// RVA 0x9450. Camera and matrix words are grouped by rows.
#[rustfmt::skip]
const VIEW: [ViewVector; 6] = [
    ViewVector {
        camera: [
            0x3f80_0000, 0, 0, 0,
            0, 0x3f80_0000, 0, 0,
            0, 0, 0x3f80_0000, 0,
            0, 0, 0, 0x3f80_0000,
        ],
        matrix: [
            0x8000_0000, 0, 0x3f80_0000, 0,
            0xbf80_0000, 0, 0, 0,
            0x8000_0000, 0x3f80_0000, 0, 0,
            0, 0x8000_0000, 0x8000_0000, 0x3f80_0000,
        ],
    },
    ViewVector {
        camera: [
            0, 0xbf80_0000, 0, 0x4120_0000,
            0x3f80_0000, 0, 0, 0x41a0_0000,
            0, 0, 0x3f80_0000, 0x41f0_0000,
            0, 0, 0, 0x3f80_0000,
        ],
        matrix: [
            0x3f80_0000, 0, 0, 0,
            0x8000_0000, 0, 0x3f80_0000, 0,
            0x8000_0000, 0x3f80_0000, 0, 0,
            0xc120_0000, 0xc1f0_0000, 0xc1a0_0000, 0x3f80_0000,
        ],
    },
    // Translations with cancellation sensitive to the order of additions.
    ViewVector {
        camera: [
            0x3f80_0000, 0x3f80_0000, 0x3f80_0000, 0x3f80_0000,
            0x3f80_0000, 0x3f80_0000, 0x3f80_0000, 0xcb80_0000,
            0x3f80_0000, 0x3f80_0000, 0x3f80_0000, 0x4b80_0000,
            0, 0, 0, 0x3f80_0000,
        ],
        matrix: [
            0xbf80_0000, 0x3f80_0000, 0x3f80_0000, 0,
            0xbf80_0000, 0x3f80_0000, 0x3f80_0000, 0,
            0xbf80_0000, 0x3f80_0000, 0x3f80_0000, 0,
            0x3f80_0000, 0xbf80_0000, 0x8000_0000, 0x3f80_0000,
        ],
    },
    ViewVector {
        camera: [
            0x3f9e_064b, 0x3de3_8e37, 0x3f4c_cccd, 0x4489_e666,
            0xbf63_d70a, 0x3f05_1eb8, 0x3da3_d70a, 0x4355_170a,
            0x3e99_999a, 0x3e2e_147b, 0x3f68_f5c3, 0xc348_3852,
            0, 0, 0, 0x3f80_0000,
        ],
        matrix: [
            0xbde3_8e37, 0x3f4c_cccd, 0x3f9e_064b, 0,
            0xbf05_1eb8, 0x3da3_d70a, 0xbf63_d70a, 0,
            0xbe2e_147b, 0x3f68_f5c3, 0x3e99_999a, 0,
            0x4347_58df, 0xc433_5a0c, 0xc48b_0843, 0x3f80_0000,
        ],
    },
    ViewVector {
        camera: [
            0xb33b_bd2e, 0xbf80_0000, 0, 0x43fa_2492,
            0x3f80_0000, 0xb33b_bd2e, 0, 0x443b_f497,
            0, 0, 0x3f80_0000, 0x423d_0506,
            0, 0, 0, 0x3f80_0000,
        ],
        matrix: [
            0x3f80_0000, 0, 0xb33b_bd2e, 0,
            0x333b_bd2e, 0, 0x3f80_0000, 0,
            0x8000_0000, 0x3f80_0000, 0, 0,
            0xc3fa_2493, 0xc23d_0506, 0xc43b_f497, 0x3f80_0000,
        ],
    },
    ViewVector {
        camera: [
            0x3f7a_9654, 0x3e4e_392c, 0xbd0a_b9cb, 0x43ad_f659,
            0xbe4e_16e8, 0x3f7a_c02b, 0x3be3_9f6e, 0x4436_43d9,
            0x3d0d_9da6, 0x378c_7f9c, 0x3f7f_d378, 0x40a6_ce42,
            0, 0, 0, 0x3f80_0000,
        ],
        matrix: [
            0xbe4e_392c, 0xbd0a_b9cb, 0x3f7a_9654, 0,
            0xbf7a_c02b, 0x3be3_9f6e, 0xbe4e_16e8, 0,
            0xb78c_7f9c, 0x3f7f_d378, 0x3d0d_9da6, 0,
            0x4444_0b77, 0x3fc1_4d28, 0xc342_04b0, 0x3f80_0000,
        ],
    },
];

#[test]
fn projection_matches_captured_results() {
    for (index, vector) in PROJECTION.iter().enumerate() {
        let mut inverse_far = f32::from_bits(CANARY_WORD);
        let mut matrix = [f32::from_bits(CANARY_WORD); 16];
        projection_matrix(
            &mut { crate::X87Stack::EMPTY },
            vector.viewport,
            &vector.params.map(f32::from_bits),
            vector.mode,
            &mut inverse_far,
            &mut matrix,
        );
        let mut expected = [0; 16];
        for (slot, word) in PROJECTION_ENTRIES.into_iter().zip(vector.matrix_entries) {
            expected[slot] = word;
        }

        assert_eq!(matrix.map(f32::to_bits), expected, "matrix, vector {index}");
        assert_eq!(
            inverse_far.to_bits(),
            vector.inverse_far,
            "inverse far plane, vector {index}",
        );
    }
}

#[test]
fn view_matches_captured_results() {
    for (index, vector) in VIEW.iter().enumerate() {
        let mut matrix = [f32::from_bits(CANARY_WORD); 16];
        view_matrix(
            &mut { crate::X87Stack::EMPTY },
            &vector.camera.map(f32::from_bits),
            &mut matrix,
        );
        assert_eq!(
            matrix.map(f32::to_bits),
            vector.matrix,
            "matrix, vector {index}",
        );
    }
}

fn read_words<const N: usize>(bytes: &[u8], offset: usize) -> [u32; N] {
    std::array::from_fn(|index| {
        let start = offset + 4 * index;
        u32::from_le_bytes(bytes[start..start + 4].try_into().unwrap())
    })
}

fn write_words(bytes: &mut [u8], offset: usize, words: &[u32]) {
    for (dst, word) in bytes[offset..offset + 4 * words.len()]
        .chunks_exact_mut(4)
        .zip(words)
    {
        dst.copy_from_slice(&word.to_le_bytes());
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn projection_matches_original() {
    let inputs: Vec<_> = PROJECTION
        .iter()
        .map(|vector| {
            let mut packet = vec![CANARY_BYTE; PACKET_LEN];
            write_words(&mut packet, VIEWPORT, &vector.viewport.map(|x| x as u32));
            write_words(&mut packet, PARAMS, &vector.params);
            packet[MODE] = vector.mode;
            packet
        })
        .collect();
    compare_abi(
        "Ngi32.dll",
        0x7030,
        0x31684,
        "ngimatrix",
        &inputs,
        |bytes| {
            let viewport = read_words::<4>(bytes, VIEWPORT).map(|word| word as i32);
            let params = read_words::<8>(bytes, PARAMS).map(f32::from_bits);
            let mut inverse_far = f32::from_bits(read_words::<1>(bytes, INVERSE_FAR)[0]);
            let mut matrix = read_words::<16>(bytes, MATRIX).map(f32::from_bits);
            projection_matrix(
                &mut { crate::X87Stack::EMPTY },
                viewport,
                &params,
                bytes[MODE],
                &mut inverse_far,
                &mut matrix,
            );
            write_words(bytes, INVERSE_FAR, &[inverse_far.to_bits()]);
            write_words(bytes, MATRIX, &matrix.map(f32::to_bits));
            MATRIX as u32
        },
    );
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn view_matches_original() {
    let inputs: Vec<_> = VIEW
        .iter()
        .map(|vector| {
            let mut packet = vec![CANARY_BYTE; PACKET_LEN];
            write_words(&mut packet, CAMERA, &vector.camera);
            packet
        })
        .collect();
    compare_abi(
        "Ngi32.dll",
        0x9450,
        0x31684,
        "ngimatrix",
        &inputs,
        |bytes| {
            let camera = read_words::<16>(bytes, CAMERA).map(f32::from_bits);
            let mut matrix = read_words::<16>(bytes, MATRIX).map(f32::from_bits);
            view_matrix(&mut { crate::X87Stack::EMPTY }, &camera, &mut matrix);
            write_words(bytes, MATRIX, &matrix.map(f32::to_bits));
            CAMERA as u32
        },
    );
}
