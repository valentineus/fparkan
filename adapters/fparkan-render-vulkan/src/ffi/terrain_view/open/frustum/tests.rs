use super::*;
use crate::ffi::dx7_tests::{open_terrain_shade_for_test, started_textures};

mod replay;

const ONE: u32 = 0x3f800000;
const IDENTITY: [u32; 16] = [ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE];

// GOG Terrain.dll af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
// s7l2-get.txt, G rows, transcribed from s7l2-test-rows.txt.
#[rustfmt::skip]
const BASE_WORDS: [u32; 25] = [0x3f800000, 0x42c80000, 0x3f800000, 0x3b4ccccd, 0x3b4cccce, 0x43a00000, 0x43700000, 0x3dcccccd, 0x3f7d70a4, 0x00000000, 0x00000000, 0x00000280, 0x000001e0, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x3f400000, 0x3f0bda7b, 0x00000000, 0x00000000, 0x3f800000, 0x3f800000, 0x3f800000, 0xba000000];
type Vector = (
    u32,
    u32,
    usize,
    u16,
    u16,
    [u128; 4],
    &'static [(usize, u32)],
);
#[rustfmt::skip]
const VECTORS: &[Vector] = &[
    (0, 0, 0, 0x4020, 0xffff, [0x00000000000000000000, 0x3ff6cccccd0000000000, 0x3fff8000000000000000, 0x4005c800000000000000], &[]),
    (1, 0, 0, 0x0120, 0xffff, [0x00000000000000000000, 0x3fff8000000000000000, 0x3ffe9293691317ddd424, 0x4008af00000000000000], &[(0x50, 0x3f000000), (0x54, 0x442f0000), (0x58, 0x3f851eb8), (0x5c, 0x3acccccd), (0x60, 0x3acccccd), (0x64, 0x44200000), (0x68, 0x44000000), (0x7c, 0x00000500), (0x80, 0x00000400), (0x94, 0x3f4ccccd), (0x98, 0x3f129369)]),
    (2, 0, 0, 0x0120, 0xffff, [0x00000000000000000000, 0x3fff8000000000000000, 0x3ffe9293691317ddd424, 0x4008af00000000000000], &[(0x50, 0x3f000000), (0x54, 0x442f0000), (0x58, 0x3f851eb8), (0x5c, 0x3acf8e7e), (0x60, 0x3acf8e7e), (0x64, 0x44222000), (0x68, 0x43fec000), (0x74, 0x00000011), (0x78, 0xfffffffb), (0x7c, 0x000004ef), (0x80, 0x00000405), (0x94, 0x3f5091f0), (0x98, 0x3f129369)]),
    (3, 0, 0, 0x0020, 0xffff, [0x00000000000000000000, 0x3fff8000000000000000, 0x3ffe8bda7adf9a3a5219, 0x4005c800000000000000], &[(0x50, 0x3d4ccccd)]),
    (4, 0, 0, 0x0020, 0xffff, [0x00000000000000000000, 0x3fff8000000000000000, 0x3ffe8bda7adf9a3a5219, 0x4002a000000000000000], &[(0x54, 0x41200000)]),
    (5, 0, 0, 0x4021, 0xffff, [0x00000000000000000000, 0x3ff6cccccd0000000000, 0x3fff8000000000000000, 0x4005c800000000000000], &[]),
    (6, 0, 0, 0x4521, 0xffff, [0x00000000000000000000, 0x3ff6cccccd0000000000, 0x3fff8000000000000000, 0x4005c800000000000000], &[]),
    (7, 0, 0, 0x4021, 0xffff, [0x00000000000000000000, 0x3ff6cccccd0000000000, 0x3fff8000000000000000, 0xffffc123450000000000], &[]),
    (8, 0, 0, 0x0d61, 0xffff, [0x3ff6cccccd0000000000, 0x407dffffff0000000000, 0x4005c800000000000000, 0x00000000000000000000], &[(0x54, 0xffc00000), (0x58, 0x7f7fffff), (0x98, 0x42c80000)]),
    (8, 1, 0, 0x0520, 0xffff, [0x3ff6cccccd0000000000, 0x407dffffff0000000000, 0x4005c800000000000000, 0x3fff8000000000000000], &[(0x54, 0x3f800000), (0x58, 0x7f7fffff), (0x98, 0x42c80000)]),
    (9, 0, 0, 0x0020, 0xffff, [0x00000000000000000000, 0x3fff8000000000000000, 0x80000000000000000000, 0x4005c800000000000000], &[(0x58, 0x80000000), (0x98, 0x80000000)]),
    (10, 0, 0, 0x4020, 0xffff, [0x00000000000000000000, 0x3ff6cccccd0000000000, 0x3fff8000000000000000, 0x4005c800000000000000], &[]),
    (11, 0, 0, 0x0020, 0xffff, [0x00000000000000000000, 0x3ff6cccccd0000000000, 0x00000000000000000000, 0x4005c800000000000000], &[(0x550, 0xbf200000), (0x564, 0xba010000)]),
    (12, 0, 0, 0x0020, 0xffff, [0x00000000000000000000, 0x3ff6cccccd0000000000, 0x00000000000000000000, 0x4005c800000000000000], &[(0x554, 0xbf200000), (0x564, 0xba010000)]),
    (13, 0, 0, 0x0020, 0xffff, [0x00000000000000000000, 0x3ff6cccccd0000000000, 0x3fff8000000000000000, 0x4005c800000000000000], &[(0x558, 0xbf200000), (0x564, 0xba010000)]),
    (14, 0, 0, 0x0020, 0xffff, [0x00000000000000000000, 0x3ff6cccccd0000000000, 0x3fff8000000000000000, 0x4005c800000000000000], &[(0x55c, 0xbf200000), (0x564, 0xba010000)]),
    (15, 0, 0, 0x0020, 0xffff, [0x00000000000000000000, 0x3ff6cccccd0000000000, 0x3fff8000000000000000, 0x4005c800000000000000], &[(0x560, 0xbf200000), (0x564, 0xba010000)]),
    (16, 0, 0, 0x0120, 0xffff, [0x00000000000000000000, 0x3ff6cccccd0000000000, 0x4005c800000000000000, 0x4005c800010000000000], &[(0x54, 0x42c80001), (0x564, 0xba010000)]),
    (17, 0, 0, 0x0120, 0xffff, [0x00000000000000000000, 0x3ff6cccccd0000000000, 0x3fff8000000000000000, 0x4005c800000000000000], &[(0x50, 0x3f800001), (0x564, 0xba010000)]),
    (18, 0, 0, 0x4021, 0xffff, [0x00000000000000000000, 0x3ff6cccccd0000000000, 0x3fff8000000000000000, 0x4005c800000000000000], &[]),
    (19, 0, 0, 0x0020, 0xffff, [0x00000000000000000000, 0x3ff6cccccd0000000000, 0x3fff8000000000000000, 0x4008af00000000000000], &[(0x50, 0x3f000000), (0x54, 0x442f0000), (0x550, 0xbf000000), (0x554, 0x3f400000), (0x558, 0xbf800000), (0x55c, 0x40000000), (0x560, 0x3f200000), (0x564, 0xba010000)]),
    (20, 0, 0, 0x0021, 0xffff, [0x00000000000000000000, 0x3ff6cccccd0000000000, 0x3fff8000000000000000, 0x7fffc123450000000000], &[(0x50, 0x3f000000), (0x54, 0x7fc12345), (0x550, 0xbf000000), (0x554, 0x3f400000), (0x558, 0xbf800000), (0x55c, 0x40000000), (0x560, 0x3f200000), (0x564, 0xba010000)]),
    (21, 0, 4, 0x0020, 0xffff, [0x00000000000000000000, 0x3ff6cccccd0000000000, 0x3fff8000000000000000, 0x4008af00000000000000], &[(0x50, 0x3f000000), (0x54, 0x442f0000), (0x550, 0xbf000000), (0x554, 0x3f400000), (0x558, 0xbf800000), (0x55c, 0x40000000), (0x560, 0x3f200000), (0x564, 0xba010000)]),
    (22, 0, 1, 0x0020, 0xffff, [0x00000000000000000000, 0x3ff6cccccd0000000000, 0x3ffbcccccd0000000000, 0x3ffefd70a40000000000], &[]),
    (23, 0, 6, 0x0020, 0xffff, [0x00000000000000000000, 0x3ff6cccccd0000000000, 0x3ffbcccccd0000000000, 0x3ffefd70a40000000000], &[]),
    (24, 0, 4, 0x4020, 0xffff, [0x00000000000000000000, 0x3ff6cccccd0000000000, 0x3fff8000000000000000, 0x4005c800000000000000], &[]),
    (25, 0, 0, 0x4025, 0xffff, [0x00000000000000000000, 0x7fff8000000000000000, 0x3fff8000000000000000, 0x4005c800000000000000], &[(0x5c, 0x7f800000), (0x60, 0xffc00000), (0x64, 0x00000000), (0x68, 0x00000000), (0x7c, 0x00000000), (0x80, 0x00000000), (0x94, 0xffc00000)]),
    (26, 0, 0, 0x4024, 0xffff, [0x00000000000000000000, 0x7fff8000000000000000, 0x3fff8000000000000000, 0x4005c800000000000000], &[(0x5c, 0x7f800000), (0x60, 0x7f800000), (0x64, 0x00000000), (0x7c, 0x00000000), (0x94, 0x7f800000)]),
    (27, 0, 0, 0x4025, 0xffff, [0x00000000000000000000, 0x3ff6cccccd0000000000, 0x3fff8000000000000000, 0x4005c800000000000000], &[(0x60, 0xffc00000), (0x68, 0x00000000), (0x80, 0x00000000), (0x94, 0x00000000)]),
    (28, 0, 0, 0x4020, 0xffff, [0x00000000000000000000, 0xbfe18000010000000000, 0x3fff8000000000000000, 0x4005c800000000000000], &[(0x5c, 0xb0800001), (0x60, 0xb0800001), (0x64, 0xcf3fffff), (0x68, 0x4dfffffc), (0x74, 0x80000001), (0x78, 0x40000000), (0x7c, 0x800000ff), (0x80, 0xbfffff00), (0x94, 0x3f000003)]),
    (29, 0, 0, 0x4021, 0xffff, [0x00000000000000000000, 0x3ff6cccccd0000000000, 0x3fff8000000000000000, 0x4005c800000000000000], &[(0x6c, 0x7fc12345), (0x70, 0x80000000)]),
    (30, 0, 0, 0x0121, 0xffff, [0x00000000000000000000, 0x3fff8000000000000000, 0x3ffe9cf476de868f63c7, 0x7fffc123450000000000], &[(0x50, 0x7f812345), (0x54, 0x7fc12345), (0x58, 0x3f8ccccd), (0x98, 0x3f1cf477)]),
];

fn expected_words(
    this: u32,
    matrix: [u32; 16],
    base: [u32; 25],
    deltas: &[(usize, u32)],
    fill: u32,
) -> Vec<u32> {
    let mut words = vec![fill; 0x568 / 4];
    let addresses = [
        [0x10, 0x130, 0x320],
        [0xc, 0x12c, 0x32c],
        [8, 0x138, 0x328],
        [4, 0x134, 0x324],
    ][(this as usize & 15) / 4];
    for (offset, relative) in [0usize, 0x31c, 0x510].into_iter().zip(addresses) {
        words[offset / 4] = this.wrapping_add(relative);
    }
    let relative = addresses[0] as usize / 4;
    words[relative..relative + 16].copy_from_slice(&matrix);
    for relative in &addresses[1..] {
        let index = *relative as usize / 4;
        words[index..index + 24].fill(0xcdcdcdcd);
    }
    words[0x9c / 4..0x12c / 4].fill(0xcdcdcdcd);
    words[0x50 / 4..0x9c / 4].copy_from_slice(&base[..19]);
    words[0x514 / 4..0x550 / 4].copy_from_slice(&[0, 4, 1, 0, 1, 2, 0, 2, 3, 0, 3, 4, 4, 3, 2]);
    words[0x550 / 4..0x568 / 4].copy_from_slice(&base[19..]);
    for &(offset, value) in deltas {
        words[offset / 4] = value;
    }
    words[0x564 / 4] = (words[0x564 / 4] & 0x00ffffff) | (fill & 0xff000000);
    words
}

#[test]
fn terrain_frustum_matches_native_vectors() {
    let (mut dx7, mut ngi) = started_textures();
    open_terrain_shade_for_test(&mut ngi, &mut dx7);
    let owner = ngi.terrain_buffers.primitive_buffers[0];
    let mut count = 0;
    for id in 0..31u32 {
        for a in [0u32, 4, 8, 12] {
            let b = (a + 4 * id) & 15;
            let selection = if id % 2 == 0 { [0, 0] } else { [1, 6] };
            let layer = layer_1e940(&ngi.heap, owner, selection[0], selection[1]);
            let mut pair = ngi.terrain_view.main;
            pair.component[0x220 / 4] = owner;
            pair.component[0x288 / 4] = 0x101;
            pair.component[0x230 / 4] = if (10..=21).contains(&id) { 2 } else { 0 };
            pair.component[0x234 / 4] = ONE;
            let mut params = [ONE, 0x42c80000, 0x3dcccccd, 0x3f7d70a4];
            let mut rect = [0, 0, 640, 480];
            let mut window = [0, 0, ONE, ONE, ONE];
            match id {
                1 | 2 => {
                    pair.component[0x234 / 4] = 0x3f851eb8;
                    params[..2].copy_from_slice(&[0x3f000000, 0x442f0000]);
                    rect = [
                        if id == 1 { 0 } else { 17 },
                        if id == 1 { 0 } else { (-5i32) as u32 },
                        1280,
                        1024,
                    ];
                }
                3 => params[0] = 0x3d4ccccd,
                4 => params[1] = 0x41200000,
                5 => pair.component[0x234 / 4] = 0x7fc01234,
                6 => params[0] = 0x7f813456,
                7 => params[1] = 0xff812345,
                8 => pair.component[0x234 / 4] = 0x7f7fffff,
                9 => pair.component[0x234 / 4] = 0x80000000,
                11..=15 => window[(id - 11) as usize] = 0xbf200000,
                16 => params[1] = 0x42c80001,
                17 => params[0] = 0x3f800001,
                18 => window[1] = 0xff800001,
                19..=21 => {
                    window = [0xbf000000, 0x3f400000, 0xbf800000, 0x40000000, 0x3f200000];
                    params[..2].copy_from_slice(&[
                        0x3f000000,
                        if id == 20 { 0x7f812345 } else { 0x442f0000 },
                    ]);
                    if id == 21 {
                        pair.component[0x288 / 4] = 0x100;
                    }
                }
                22 => pair.component[0x230 / 4] = 1,
                23 => {
                    pair.component[0x230 / 4] = 0x80000002;
                    pair.component[0x288 / 4] = 0;
                }
                24 => pair.component[0x288 / 4] = 0,
                25 => rect[2..].fill(0),
                26 => rect[2] = 0,
                27 => rect[3] = 0,
                28 => rect = [0x80000001, 0x40000000, 0x100, 0xffffff00],
                29 => params[2..].copy_from_slice(&[0x7f812345, 0x80000000]),
                30 => {
                    pair.component[0x234 / 4] = 0x3f8ccccd;
                    params[..2].fill(0x7f812345);
                }
                _ => {}
            }
            ngi.heap.blocks.get_mut(&layer).unwrap()[2..6].copy_from_slice(&params);
            pair.component[0x10 / 4..0x20 / 4].copy_from_slice(&rect);
            pair.component[0x28c / 4..0x2a0 / 4].copy_from_slice(&window);
            let matrix = if a & 4 != 0 {
                pair.component[0x238 / 4] = pair.owner_address + 4;
                pair.matrix_present = true;
                let matrix = std::array::from_fn(|i| 0xf0000000 + i as u32);
                pair.owner[0x60 / 4..0xa0 / 4].copy_from_slice(&matrix);
                matrix
            } else {
                pair.component[0x238 / 4] = 0;
                pair.component[0x240 / 4..0x280 / 4].copy_from_slice(&IDENTITY);
                IDENTITY
            };
            for depth in [0, 1] {
                let case = (id, a, b, depth);
                let (.., calls, status, tags, tail, deltas) = *VECTORS
                    .iter()
                    .find(|v| v.0 == id && v.1 == if id == 8 { depth } else { 0 })
                    .unwrap();
                let mut stack = X87Stack::EMPTY;
                if depth != 0 {
                    stack.fld_m32(ONE);
                }
                let mut diagnostics = Vec::new();
                let mut dst = [0xbaadf00d; 0x568 / 4];
                let mut m = [0xcdcdcdcd; 0x568 / 4];
                let destination = 0x30010000 + b;
                let base = 0x30000000 + a;
                let component = pair.component_address;
                let result = get_frustum_4d9c0(
                    &ngi.heap,
                    &mut pair,
                    component,
                    &mut stack,
                    &mut dst,
                    destination,
                    &mut m,
                    base,
                    selection,
                    |method, args| diagnostics.push((method, args)),
                );
                assert_eq!(result, destination, "{case:?} EAX");
                let mut expected = X87Stack::EMPTY;
                expected.status = status;
                expected.tags = tags;
                for (slot, value) in expected.st[4..].iter_mut().zip(tail) {
                    slot.copy_from_slice(&value.to_le_bytes()[..10]);
                }
                if depth == 1 && id != 8 {
                    expected.status ^= 0x3800;
                    expected.tags = 0x3fff;
                    expected.st[0] = [0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f];
                }
                let expected_dst =
                    expected_words(destination, matrix, BASE_WORDS, deltas, 0xbaadf00d);
                for (i, (&word, &expected)) in dst.iter().zip(&expected_dst).enumerate() {
                    assert_eq!(word, expected, "{case:?} dst+{:03x}", i * 4);
                }
                let expected_m = expected_words(base, matrix, BASE_WORDS, deltas, 0xcdcdcdcd);
                for (i, (&word, &expected)) in m.iter().zip(&expected_m).enumerate() {
                    assert_eq!(word, expected, "{case:?} m+{:03x}", i * 4);
                }
                assert_eq!(stack, expected, "{case:?} x87");
                let mut expected_diagnostics = Vec::new();
                if matches!(id, 21 | 23 | 24) {
                    for method in [0x4d9c0, 0x4e3f0, 0x4d900, 0x4d930] {
                        expected_diagnostics.push((method, [0x6a3fc, 0x6dc98, 0x6dcac]));
                    }
                }
                if id == 23 {
                    expected_diagnostics.push((0x4d930, [0x6a3fc, 0x6dc98, 0x6dcac]));
                }
                if matches!(id, 22 | 23) {
                    expected_diagnostics.push((
                        0x4dd17,
                        [0x6a3fc, 0x6dda4, if id == 22 { 1 } else { 0x80000002 }],
                    ));
                }
                assert_eq!(diagnostics.len(), calls, "{case:?} diagnostics count");
                assert_eq!(diagnostics, expected_diagnostics, "{case:?} diagnostics");
                count += 1;
            }
        }
    }
    assert_eq!(count, 248);
}
