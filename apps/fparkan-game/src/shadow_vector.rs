//! AutoDemo tick 2. Terrain.dll +0x30f60 passes batch 31 of bases.rlb/r_l_01.msh.
//! Matrices come from the live draw. Expected state is from a separate call
//! to GOG Ngi32.dll +0x10820 with that batch on an empty 64 x 64 surface.
//! SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.

use fparkan_fx::shadow::ShadowBatch;
use fparkan_x87::{ngi32::projection::project, X87Stack};

#[repr(align(16))]
struct Matrix([f32; 16]);

const EMPTY: [u32; 6] = [0x7fffffff, 0x80000000, 0, 0x7fffffff, 0x80000000, 0];

pub(super) fn check_autodemo_batch(batch: &ShadowBatch) {
    assert_eq!(
        (batch.lod, batch.positions.len(), batch.indices.len()),
        (1, 124, 192)
    );
    let projection = Matrix(
        [
            0xba4f185b, 0xbd41a613, 0xbe328aff, 0x42190f79, 0x3e38f74d, 0xbb45cf3c, 0xaeb90485,
            0xc2a84bd4, 0xbc7f1785, 0xbf6e8773, 0x3e816422, 0x443b276a, 0, 0, 0, 0x3f800000,
        ]
        .map(f32::from_bits),
    );
    let world = Matrix(
        [
            0xbf76a77e, 0x3e891446, 0, 0x43ef8fde, 0xbe891446, 0xbf76a77e, 0, 0x4446fd04, 0, 0,
            0x3f800000, 0x3fcfb9c3, 0, 0, 0, 0x3f800000,
        ]
        .map(f32::from_bits),
    );
    let mut obj = [0; 34];
    obj[13] = 1;
    obj[22] = 4;
    obj[24..33].copy_from_slice(&[3, 2, 124, 4, 0, 128, 64, 64, 2]);
    let mut spans = [EMPTY; 64];
    let mut pixels = [0; 8192];
    let mut points = vec![[0.0; 2]; 124];
    let mut stack = X87Stack {
        status: 0,
        tags: 0xffff,
        st: [[0; 10]; 8],
    };
    let mut csr = 0x1f80;
    let eax = project(
        &mut obj,
        &mut spans,
        &mut pixels,
        &mut stack,
        &mut points,
        3,
        0xff000000,
        &projection.0,
        1,
        16,
        &world.0,
        &mut csr,
        |off| batch.positions[off as usize / 12],
        12,
        124,
        &batch.indices,
        192,
    );
    assert_eq!(
        (eax, csr, stack.status, stack.tags, obj[33]),
        (0, 0x1fa0, 0x22, 0xffff, 1)
    );
    let st = [
        0xf000f000u32,
        0xf000f000,
        0xffff,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0xb0000000,
        0x4000c48c,
        0,
        0x83f46c00,
        0x3fff,
        0xeb000000,
        0xc003b50f,
    ];
    assert_eq!(
        stack.st.as_flattened(),
        st.map(u32::to_le_bytes).as_flattened()
    );
    for (i, xy) in points.iter().enumerate() {
        assert_eq!(xy.map(f32::to_bits), XY[ORDER[i]], "vertex {i}");
    }
    check_page(spans, pixels);
}

fn check_page(spans: [[u32; 6]; 64], pixels: [u8; 8192]) {
    let mut expected = [EMPTY; 64];
    for (row, (left, right)) in (25..37).zip([
        (30, 34),
        (30, 35),
        (30, 35),
        (28, 29),
        (33, 34),
        (31, 34),
        (31, 34),
        (31, 34),
        (31, 34),
        (28, 29),
        (32, 34),
        (30, 34),
    ]) {
        expected[row][..3].copy_from_slice(&[left, right, 0xf000]);
        if (28..=35).contains(&row) {
            expected[row][5] = 0xf000;
        }
    }
    assert_eq!(spans, expected);
    let mut image = [0; 8192];
    for (y, range) in (28..36).zip([
        29..35,
        27..35,
        27..35,
        27..35,
        27..35,
        27..35,
        29..35,
        29..33,
    ]) {
        for x in range {
            image[2 * (y * 64 + x) + 1] = 0xf0;
        }
    }
    assert_eq!(pixels, image);
}

// Repeated vertices share a pair of screen coordinates.
const ORDER: [usize; 124] = [
    0, 1, 2, 2, 3, 4, 0, 2, 5, 2, 4, 5, 6, 7, 8, 7, 9, 10, 6, 11, 7, 7, 11, 9, 2, 12, 3, 13, 12, 1,
    14, 7, 10, 15, 8, 14, 10, 16, 17, 3, 1, 0, 6, 15, 13, 8, 4, 18, 5, 9, 11, 19, 20, 21, 22, 23,
    24, 25, 26, 27, 28, 29, 22, 20, 30, 17, 16, 31, 13, 15, 12, 13, 30, 14, 31, 15, 3, 30, 16, 12,
    10, 17, 31, 14, 0, 5, 11, 6, 32, 23, 20, 25, 32, 33, 25, 26, 29, 26, 34, 22, 21, 24, 34, 24,
    35, 28, 28, 27, 18, 11, 5, 19, 9, 18, 4, 19, 3, 10, 25, 35, 24, 33, 28, 26,
];
const XY: [[u32; 2]; 36] = [
    [0x41fa6ab2, 0x41f11c52],
    [0x41f92e35, 0x41f58d71],
    [0x41eea5ef, 0x41e343d4],
    [0x41e3859d, 0x41e7397f],
    [0x41ecd27c, 0x41e1bca8],
    [0x4209abf1, 0x41e5f7c1],
    [0x41f81f6f, 0x42075ddf],
    [0x41eb71e0, 0x42064f19],
    [0x41f6e2c8, 0x42099658],
    [0x41ea8710, 0x41ff5be6],
    [0x41e13a46, 0x42026bd6],
    [0x420811ea, 0x4207a90c],
    [0x41eb2b8a, 0x41e1e01f],
    [0x41e8ba64, 0x41f64436],
    [0x41e6e1bd, 0x420c9df8],
    [0x41e66f0c, 0x4209f131],
    [0x41db6cfc, 0x41e7397f],
    [0x41d921a4, 0x42026bd6],
    [0x4207c08f, 0x41e3c46f],
    [0x42068790, 0x4201aaca],
    [0x42008e21, 0x42133d95],
    [0x41f54aea, 0x41d17e2e],
    [0x4203be31, 0x41d42da6],
    [0x41eeeacb, 0x4211e5d9],
    [0x41f08afa, 0x41cc1f3f],
    [0x41ea2adc, 0x420f3661],
    [0x4204e6ee, 0x420f3661],
    [0x420a76f5, 0x41d17e2e],
    [0x420816fd, 0x41cc1f3f],
    [0x420746e6, 0x4211e5d9],
    [0x41e312e9, 0x41e1e01f],
    [0x41dec91c, 0x420c9df8],
    [0x41fbd46b, 0x4213fb56],
    [0x41f79c64, 0x420ddea5],
    [0x4201a22d, 0x41c7f443],
    [0x41fdfc83, 0x41c96fc7],
];
