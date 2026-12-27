use super::normal::{INVERSE, TABLE, VECTORS};
use crate::behavior::{self, curves, direction};
use crate::oracle::compare_abi;

// Behavior.dll 0x1f150 and the two magnitude curves. Argument followed by four fields.
#[rustfmt::skip]
const CURVES: &[[u32;5]] = &[
    [0xff800000, 0x3f800000, 0x40800000, 0x40000000, 0x41100000],
    [0xc0a00000, 0x3f800000, 0x40800000, 0x40000000, 0x41100000],
    [0xc0800000, 0x3f800000, 0x40800000, 0x40000000, 0x41100000],
    [0xc0400000, 0x3f800000, 0x40800000, 0x40000000, 0x41100000],
    [0xbf800000, 0x3f800000, 0x40800000, 0x40000000, 0x41100000],
    [0x80000000, 0x3f800000, 0x40800000, 0x40000000, 0x41100000],
    [0x00000000, 0x3f800000, 0x40800000, 0x40000000, 0x41100000],
    [0x3f800000, 0x3f800000, 0x40800000, 0x40000000, 0x41100000],
    [0x3fc00000, 0x3f800000, 0x40800000, 0x40000000, 0x41100000],
    [0x40400000, 0x3f800000, 0x40800000, 0x40000000, 0x41100000],
    [0x40800000, 0x3f800000, 0x40800000, 0x40000000, 0x41100000],
    [0x40a00000, 0x3f800000, 0x40800000, 0x40000000, 0x41100000],
    [0x7f800000, 0x3f800000, 0x40800000, 0x40000000, 0x41100000],
    [0x00000001, 0x3f800000, 0x40800000, 0x40000000, 0x41100000],
    [0x80000001, 0x3f800000, 0x40800000, 0x40000000, 0x41100000],
    [0x7fc01234, 0x3f800000, 0x40800000, 0x40000000, 0x41100000],
    [0xff801234, 0x3f800000, 0x40800000, 0x40000000, 0x41100000],
    [0xbf800001, 0x3f800000, 0x40800000, 0x40000000, 0x41100000],
    [0x3f800001, 0x3f800000, 0x40800000, 0x40000000, 0x41100000],
    [0x407fffff, 0x3f800000, 0x40800000, 0x40000000, 0x41100000],
    [0xc07fffff, 0x3f800000, 0x40800000, 0x40000000, 0x41100000],
    [0x40000000, 0x7fc01234, 0x40800000, 0x40000000, 0x41100000],
    [0xc0400000, 0x3f800000, 0x7fc11222, 0x40000000, 0x41100000],
    [0xc0000000, 0xbf800000, 0xbf800000, 0x40000000, 0x40400000],
    [0x40000000, 0x3f800000, 0x40800000, 0x7f810123, 0x40400000],
    [0xc0000000, 0x3f800000, 0x40800000, 0xbf800000, 0x7f810123],
    [0x40000000, 0x3f800000, 0x40800000, 0xff7fffff, 0x7f7fffff],
    [0x00000000, 0x00000000, 0x00000000, 0xbf800000, 0x40400000],
];

// First vector, second vector and argument. The first cases reuse the Ngi32 vectors.
#[rustfmt::skip]
const PAIRS: &[[u32;7]] = &[
    [0x40400000, 0x40800000, 0x41400000, 0x3f800000, 0xbf800000, 0x40400000, 0x3f000000],
    [0x40400000, 0x40800000, 0x41400000, 0x3f800000, 0xbf800000, 0x40400000, 0x3f800000],
    [0x40400000, 0x40800000, 0x41400000, 0x3f800000, 0xbf800000, 0x40400000, 0x3fe00000],
    [0x40400000, 0x40800000, 0x41400000, 0x3f800000, 0xbf800000, 0x40400000, 0x40200000],
    [0x40400000, 0x40800000, 0x41400000, 0x3f800000, 0xbf800000, 0x40400000, 0x41200000],
    [0x40400000, 0x40800000, 0x41400000, 0xc0400000, 0xc0800000, 0xc1400000, 0x40200000],
    [0x42047e5d, 0xc0f174bc, 0x40000000, 0xbfbd2f1b, 0x4205d2f2, 0x3f43d70a, 0x40163a2a],
    [0x40400000, 0x40800000, 0x41400000, 0xc0e00000, 0x41000000, 0x40000000, 0xbf800000],
    [0x40400000, 0x40800000, 0x41400000, 0xc0000000, 0x40e00000, 0x00000000, 0x7fc12345],
    [0x40400000, 0x40800000, 0x41400000, 0xc0000000, 0x40e00000, 0x00000000, 0x3f800001],
    [0x40400000, 0x40800000, 0x41400000, 0xc0000000, 0x40e00000, 0x00000000, 0x401fffff],
];
const SCALARS: [u32; 5] = [0x1f150, 0x1f660, 0x1f680, 0x1f700, 0x1f8a0];
const OBJECT: usize = 141;
const SOURCE: usize = 198;
const ARG: usize = 204;

fn packet(entry: u32, index: usize, inverse: u32) -> [u32; 206] {
    let mut p = [0xa5a5_a5a5; 206];
    p[..3].copy_from_slice(&[inverse, 0x1f80, 0x12345678]);
    p[13..OBJECT].fill(0);
    if SCALARS.contains(&entry) {
        let base = OBJECT
            + match entry {
                0x1f150 => 1,
                0x1f660 => 38,
                0x1f680 => 43,
                0x1f700 => 48,
                0x1f8a0 => 53,
                _ => unreachable!(),
            };
        p[ARG] = CURVES[index][0];
        p[base..base + 4].copy_from_slice(&CURVES[index][1..]);
    } else {
        let [x, y, z, a, b, c, arg] = if let Some(&[x, y, z]) = VECTORS.get(index) {
            [x, y, z, 0, 0, 0, 2f32.to_bits()]
        } else {
            PAIRS[index - VECTORS.len()]
        };
        p[3..6].copy_from_slice(&[x, y, z]);
        p[OBJECT + 14] = 792;
        p[OBJECT + 16..OBJECT + 19].copy_from_slice(&[a, b, c]);
        if entry == 0x1f780 {
            p[OBJECT + 31..OBJECT + 33].copy_from_slice(&[0x40200000, 0x3f800000]);
        }
        let src = if entry == 0x1f5b0 {
            [x, y, z]
        } else {
            [a, b, c]
        };
        p[SOURCE..SOURCE + 3].copy_from_slice(&src);
        p[SOURCE + 3] = 0x40500000;
        p[SOURCE + 5] = 0x41280000;
        p[ARG] = arg;
    }
    p
}

fn run(entry: u32, p: &mut [u32; 206]) -> u32 {
    let mut object: [u32; 57] = p[OBJECT..SOURCE].try_into().unwrap();
    let arg = p[ARG];
    let first = p[3..6].try_into().unwrap();
    let mut output: [u32; 3] = p[6..9].try_into().unwrap();
    let source: [u32; 6] = p[SOURCE..ARG].try_into().unwrap();
    let inverse = INVERSE.iter().find(|f| f.0 == p[0]).unwrap().1;
    let (mut scratch, mut mode) = (p[2], p[1]);
    let mut result = 0;
    let status = match entry {
        0x1f5b0 => direction::update_direction(
            &mut object,
            &source,
            inverse,
            &mut scratch,
            &TABLE,
            &mut mode,
        ),
        0x21070 | 0x1f780 => {
            let dest = output.as_ptr();
            let (addr, status) = if entry == 0x21070 {
                direction::xy_copy(
                    &mut output,
                    &first,
                    inverse,
                    &mut scratch,
                    &TABLE,
                    &mut mode,
                )
            } else {
                direction::blend_direction(
                    &object,
                    &mut output,
                    &first,
                    source[..3].try_into().unwrap(),
                    arg,
                    inverse,
                    &mut scratch,
                    &TABLE,
                    &mut mode,
                )
            };
            assert_eq!(addr.as_ptr(), dest);
            result = 24;
            status
        }
        _ => {
            let (real, status) = match entry {
                0x1f150 => curves::signed_curve(object[..5].try_into().unwrap(), arg),
                0x1f660 => behavior::curve_94(&object, arg),
                0x1f680 => curves::magnitude_ac(&object, arg),
                0x1f700 => curves::magnitude_c0(&object, arg),
                0x1f8a0 => behavior::curve_d0(&object, arg),
                0x20f70 => behavior::length_xy(&first),
                _ => unreachable!(),
            };
            p[9] = u32::from_le_bytes([0, 0, real[0], real[1]]);
            p[10] = u32::from_le_bytes(real[2..6].try_into().unwrap());
            p[11] = u32::from_le_bytes(real[6..10].try_into().unwrap());
            status
        }
    };
    p[1] = mode;
    p[2] = scratch;
    p[6..9].copy_from_slice(&output);
    p[9] = (p[9] & 0xffff0000) | u32::from(status);
    p[13..OBJECT].copy_from_slice(&TABLE);
    p[OBJECT..SOURCE].copy_from_slice(&object);
    result
}

fn check_real(entry: u32, index: usize, real: u128, status: u16) {
    let mut p = packet(entry, index, 0x24660);
    run(entry, &mut p);
    let bits = u128::from(p[9] >> 16) | (u128::from(p[10]) << 16) | (u128::from(p[11]) << 48);
    assert_eq!(
        (bits, p[9] as u16),
        (real, status),
        "{entry:#x} case {index}"
    );
}

#[test]
fn curve_registers() {
    // Each pair contains ST(0) and the original status before popping it.
    #[rustfmt::skip]
    let expected=[
        (0xc0029000000000000000u128, 0x3900, 0x40008000000000000000u128, 0x3800),
        (0xc0029000000000000000u128, 0x3900, 0x40008000000000000000u128, 0x3800),
        (0xc0029000000000000000u128, 0x7800, 0x40008000000000000000u128, 0x7800),
        (0xc001d555550000000000u128, 0x3920, 0x40018aaaab0000000000u128, 0x3920),
        (0x00000000000000000000u128, 0x3900, 0x40029000000000000000u128, 0x7800),
        (0x00000000000000000000u128, 0x3900, 0x40029000000000000000u128, 0x3900),
        (0x00000000000000000000u128, 0x3900, 0x40029000000000000000u128, 0x3900),
        (0x00000000000000000000u128, 0x7800, 0x40029000000000000000u128, 0x7800),
        (0x4000caaaaa0000000000u128, 0x3820, 0x4001faaaab0000000000u128, 0x3b20),
        (0x4001d555550000000000u128, 0x3820, 0x40018aaaab0000000000u128, 0x3920),
        (0x40029000000000000000u128, 0x7800, 0x40008000000000000000u128, 0x7800),
        (0x40029000000000000000u128, 0x3800, 0x40008000000000000000u128, 0x3800),
        (0x40029000000000000000u128, 0x3800, 0x40008000000000000000u128, 0x3800),
        (0x00000000000000000000u128, 0x3902, 0x40029000000000000000u128, 0x3902),
        (0x00000000000000000000u128, 0x3902, 0x40029000000000000000u128, 0x3902),
        (0x00000000000000000000u128, 0x7d01, 0xffffc012340000000000u128, 0x7d01),
        (0x00000000000000000000u128, 0x7d01, 0x7fffc012340000000000u128, 0x7d01),
        (0xc0008000010000000000u128, 0x3920, 0x40029000000000000000u128, 0x3b20),
        (0x40008000010000000000u128, 0x3820, 0x40029000000000000000u128, 0x3b20),
        (0x40029000000000000000u128, 0x3a20, 0x40008000020000000000u128, 0x3920),
        (0xc0029000000000000000u128, 0x3b20, 0x40008000020000000000u128, 0x3920),
        (0x00000000000000000000u128, 0x7d01, 0x7fffc012340000000000u128, 0x3901),
        (0xffffc112220000000000u128, 0x3901, 0x7fffc112220000000000u128, 0x7d01),
        (0xc000c000000000000000u128, 0x3900, 0x40008000000000000000u128, 0x3800),
        (0x7fffc101230000000000u128, 0x3801, 0x7fffc101230000000000u128, 0x3901),
        (0xffffc101230000000000u128, 0x3901, 0x7fffc101230000000000u128, 0x3901),
        (0xc07daaaaaa0000000000u128, 0x3800, 0x407daaaaaa0000000000u128, 0x3900),
        (0x00000000000000000000u128, 0x7800, 0x4000c000000000000000u128, 0x7800),
    ];
    assert_eq!(expected.len(), CURVES.len());
    for (i, (signed, sw, magnitude, mw)) in expected.into_iter().enumerate() {
        for rva in [0x1f150, 0x1f660, 0x1f8a0] {
            check_real(rva, i, signed, sw);
        }
        for rva in [0x1f680, 0x1f700] {
            check_real(rva, i, magnitude, mw);
        }
    }
}

#[test]
fn lengths() {
    for (i, real, status) in [
        (0, 0x00000000000000000000u128, 0x3800),
        (2, 0x4001a000000000000000u128, 0x3800),
        (12, 0x3f6ab504f30000000000u128, 0x3822),
        (14, 0x407fb504f20000000000u128, 0x3820),
        (15, 0x7fff8000000000000000u128, 0x3800),
        (17, 0x7fffc012340000000000u128, 0x3800),
        (18, 0x7fffc077770000000000u128, 0x3801),
        (19, 0x00000000000000000000u128, 0x3800),
        (20, 0xffffc0ffff0000000000u128, 0x3801),
        (21, 0x4002983d9d0000000000u128, 0x3820),
        (26, 0x3ff583126f0000000000u128, 0x3820),
    ] {
        check_real(0x20f70, i, real, status);
    }
}

#[test]
fn directions() {
    #[rustfmt::skip]
    let expected=[
        (0x21070, 0, 0x24660, 0x12345678, 0x0100, [0x00000000, 0x00000000, 0x00000000]),
        (0x21070, 2, 0x24660, 0x3e4c8000, 0x0020, [0x3f19997a, 0x3f4ccca2, 0x00000000]),
        (0x21070, 9, 0x24660, 0x12345678, 0x0120, [0x00000000, 0x00000000, 0x00000000]),
        (0x21070, 10, 0x24660, 0x447a0000, 0x0020, [0x3f800000, 0x00000000, 0x00000000]),
        (0x21070, 14, 0x24660, 0x1f7f8000, 0x0028, [0xff800000, 0xff800000, 0x00000000]),
        (0x21070, 17, 0x24660, 0x12345678, 0x4501, [0x00000000, 0x00000000, 0x00000000]),
        (0x21070, 21, 0x24660, 0x3dd80000, 0x0020, [0x3e8df73b, 0x3f75f50e, 0x00000000]),
        (0x21070, 26, 0x24660, 0x12345678, 0x4020, [0x00000000, 0x00000000, 0x00000000]),
        (0x21070, 2, 0x1d6d0, 0x3e4cc800, 0x0000, [0x3f199600, 0x3f4cc800, 0x00000000]),
        (0x21070, 21, 0x1d6d0, 0x3dd74000, 0x0020, [0x3e8df9eb, 0x3f75f9b6, 0x00000000]),
        (0x1f780, 0, 0x24660, 0x12345678, 0x0120, [0x00000000, 0x00000000, 0x00000000]),
        (0x1f780, 2, 0x24660, 0x3e4c8000, 0x0020, [0x3f19997a, 0x3f4ccca2, 0x00000000]),
        (0x1f780, 14, 0x24660, 0x1f7f8000, 0x0028, [0xff800000, 0xff800000, 0x00000000]),
        (0x1f780, 17, 0x24660, 0x12345678, 0x4521, [0x00000000, 0x00000000, 0x00000000]),
        (0x1f780, 21, 0x24660, 0x3dd80000, 0x0020, [0x3e8df73b, 0x3f75f50e, 0x00000000]),
        (0x1f780, 32, 0x24660, 0x12345678, 0x0100, [0x40400000, 0x40800000, 0x41400000]),
        (0x1f780, 33, 0x24660, 0x12345678, 0x4000, [0x40400000, 0x40800000, 0x41400000]),
        (0x1f780, 34, 0x24660, 0x3e4f0000, 0x0020, [0x3f3504ed, 0x3f3504ed, 0x00000000]),
        (0x1f780, 35, 0x24660, 0x3e4c8000, 0x0020, [0x3f4ccca2, 0x3f19997a, 0x00000000]),
        (0x1f780, 36, 0x24660, 0x3e4c8000, 0x0020, [0x3f4ccca2, 0x3f19997a, 0x00000000]),
        (0x1f780, 37, 0x24660, 0x12345678, 0x0100, [0x00000000, 0x00000000, 0x00000000]),
        (0x1f780, 38, 0x24660, 0x3cd30000, 0x0020, [0x3f50f3e0, 0x3f13e4d4, 0x00000000]),
        (0x1f780, 39, 0x24660, 0x12345678, 0x0100, [0x40400000, 0x40800000, 0x41400000]),
        (0x1f780, 40, 0x24660, 0x12345678, 0x4501, [0x00000000, 0x00000000, 0x00000000]),
        (0x1f780, 41, 0x24660, 0x3e4c8000, 0x0020, [0x3f199977, 0x3f4ccca2, 0x00000000]),
        (0x1f780, 42, 0x24660, 0x3dba0000, 0x0020, [0x3db96a1f, 0x3f7ef1e4, 0x00000000]),
        (0x1f780, 34, 0x1d6d0, 0x3e4ee000, 0x0000, [0x3f350400, 0x3f350400, 0x00000000]),
        (0x1f780, 35, 0x1d6d0, 0x3e4cc800, 0x0000, [0x3f4cc800, 0x3f199600, 0x00000000]),
        (0x1f780, 38, 0x1d6d0, 0x3cd25000, 0x0020, [0x3f50f88a, 0x3f13e821, 0x00000000]),
    ];
    for (entry, i, target, scratch, sw, v) in expected {
        let mut p = packet(entry, i, target);
        assert_eq!(run(entry, &mut p), 24);
        assert_eq!(
            (&p[6..9], p[2], p[9] as u16),
            (&v[..], scratch, sw),
            "{entry:#x} case {i}"
        );
    }
}

#[test]
fn direction_record() {
    // Scratch, status, then the seven words at object + 0x60 through + 0x78.
    #[rustfmt::skip]
    let expected=[
        (0, 0x24660, 0x12345678, 0x0100, [0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000]),
        (2, 0x24660, 0x3e4c8000, 0x0020, [0x40400000, 0x40800000, 0x41400000, 0x3f19997a, 0x3f4ccca2, 0x00000000, 0x40a00000]),
        (3, 0x24660, 0x3ee50000, 0x0020, [0xbf800000, 0xc0000000, 0xc0400000, 0xbee4f92e, 0xbf64f92e, 0x00000000, 0x400f1bbd]),
        (12, 0x24660, 0x12345678, 0x0132, [0x00000001, 0x80000001, 0x007fffff, 0x00000000, 0x00000000, 0x00000000, 0x00000001]),
        (14, 0x24660, 0x1f7f8000, 0x0228, [0x7f7fffff, 0x7f7fffff, 0xff7fffff, 0xff800000, 0xff800000, 0x00000000, 0x7f800000]),
        (17, 0x24660, 0x12345678, 0x4501, [0x7fc01234, 0x40400000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x7fc01234]),
        (18, 0x24660, 0x12345678, 0x4501, [0x00000000, 0x7fc07777, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x7fc07777]),
        (21, 0x24660, 0x3dd80000, 0x0020, [0x4028dabc, 0x41124567, 0xbcc0abcd, 0x3e8df73b, 0x3f75f50e, 0x00000000, 0x41183d9d]),
        (26, 0x24660, 0x12345678, 0x4020, [0x3a83126e, 0x34b504f3, 0x41100000, 0x00000000, 0x00000000, 0x00000000, 0x3a83126f]),
        (32, 0x24660, 0x3e3e0000, 0x0020, [0x40000000, 0x40a00000, 0x41100000, 0x3ebe26df, 0x3f6db097, 0x00000000, 0x40ac5345]),
        (37, 0x24660, 0x3dcc8000, 0x0020, [0x40c00000, 0x41000000, 0x41c00000, 0x3f19997a, 0x3f4ccca2, 0x00000000, 0x41200000]),
        (38, 0x24660, 0x3c998000, 0x0020, [0x420a67d6, 0xc224018a, 0x3f9e147b, 0x3f25190a, 0xbf43a2a8, 0x00000000, 0x42569a27]),
        (2, 0x1d6d0, 0x3e4cc800, 0x0000, [0x40400000, 0x40800000, 0x41400000, 0x3f199600, 0x3f4cc800, 0x00000000, 0x40a00000]),
        (21, 0x1d6d0, 0x3dd74000, 0x0020, [0x4028dabc, 0x41124567, 0xbcc0abcd, 0x3e8df9eb, 0x3f75f9b6, 0x00000000, 0x41183d9d]),
        (38, 0x1d6d0, 0x3c98b000, 0x0020, [0x420a67d6, 0xc224018a, 0x3f9e147b, 0x3f25199d, 0xbf43a356, 0x00000000, 0x42569a27]),
    ];
    for (i, target, scratch, sw, fields) in expected {
        let mut p = packet(0x1f5b0, i, target);
        let mut object = p[OBJECT..SOURCE].to_vec();
        object[19..22].copy_from_slice(&p[SOURCE..SOURCE + 3]);
        object[22] = p[SOURCE + 5];
        object[23] = p[SOURCE + 3];
        object[24..31].copy_from_slice(&fields);
        object[31..33].copy_from_slice(&[0x40200000, 0x3f800000]);
        run(0x1f5b0, &mut p);
        assert_eq!(&p[OBJECT..SOURCE], object, "case {i}");
        assert_eq!((p[2], p[9] as u16), (scratch, sw), "case {i}");
    }
}

#[test]
#[ignore = "requires GOG Behavior.dll, Ngi32.dll and the Windows x86 oracle"]
fn original_curves_and_directions() {
    for entry in SCALARS
        .into_iter()
        .chain([0x20f70, 0x21070, 0x1f5b0, 0x1f780])
    {
        let cases = if SCALARS.contains(&entry) {
            CURVES.len()
        } else {
            VECTORS.len() + PAIRS.len()
        };
        let variants = if matches!(entry, 0x21070 | 0x1f5b0 | 0x1f780) {
            2
        } else {
            1
        };
        let mut inputs = Vec::new();
        for &(target, _) in &INVERSE[..variants] {
            for i in 0..cases {
                inputs.push(
                    packet(entry, i, target)
                        .into_iter()
                        .flat_map(u32::to_le_bytes)
                        .collect(),
                );
            }
        }
        compare_abi("Behavior.dll", entry, 0x590fc, "bcurve", &inputs, |bytes| {
            let mut p = [0; 206];
            for (word, field) in p.iter_mut().zip(bytes.chunks_exact(4)) {
                *word = u32::from_le_bytes(field.try_into().unwrap());
            }
            let result = run(entry, &mut p);
            for (word, field) in p.into_iter().zip(bytes.chunks_exact_mut(4)) {
                field.copy_from_slice(&word.to_le_bytes());
            }
            result
        });
    }
}

#[test]
#[ignore = "requires GOG Behavior.dll, Ngi32.dll and the Windows x86 oracle"]
fn original_xy_copy_boundary_with_live_stack() {
    // Adjacent binary32 X values straddle the squared-length threshold.
    let vectors = [
        [0, 0, 0],
        [0x8000_0000, 0x8000_0000, 0],
        [0x3a83_126e, 0, 0],
        [0x3a83_126f, 0, 0],
        [0x3a83_1270, 0, 0],
        [0x3a83_126e, 0x34b5_04f3, 0x4110_0000],
        [0x7fc0_1234, 0x4040_0000, 0],
    ];
    let inputs: Vec<Vec<u8>> = [0x1f80, 0x9f80]
        .into_iter()
        .flat_map(|mode| {
            vectors.into_iter().map(move |v| {
                let mut p = packet(0x21070, 0, 0x1d6d0);
                p[1] = mode;
                p[3..6].copy_from_slice(&v);
                p.into_iter().flat_map(u32::to_le_bytes).collect()
            })
        })
        .collect();
    let results =
        crate::oracle::original_results("Behavior.dll", 0x21070, 0x590fc, "bcurve", &inputs);
    for (input, (eax, native)) in inputs.iter().zip(results) {
        let mut legacy: [u32; 206] = std::array::from_fn(|i| {
            u32::from_le_bytes(input[i * 4..i * 4 + 4].try_into().unwrap())
        });
        assert_eq!(run(0x21070, &mut legacy), eax);
        let mut live: [u32; 206] = std::array::from_fn(|i| {
            u32::from_le_bytes(input[i * 4..i * 4 + 4].try_into().unwrap())
        });
        let v = live[3..6].try_into().unwrap();
        let mut out = live[6..9].try_into().unwrap();
        let (mut mode, mut scratch) = (live[1], live[2]);
        let mut stack = crate::X87Stack::EMPTY;
        direction::xy_copy_on_stack(&mut out, &v, &mut stack, |stack, squared| {
            crate::ngi32::normal::rsqrt_1d6d0_stack(stack, squared, &mut scratch, &mut mode);
        });
        live[1] = mode;
        live[2] = scratch;
        live[6..9].copy_from_slice(&out);
        live[9] = (live[9] & 0xffff_0000) | u32::from(stack.status);
        live[13..OBJECT].copy_from_slice(&TABLE);
        let expected: Vec<u8> = legacy.into_iter().flat_map(u32::to_le_bytes).collect();
        let actual: Vec<u8> = live.into_iter().flat_map(u32::to_le_bytes).collect();
        assert_eq!(expected, native, "legacy 0x21070");
        assert_eq!(actual, native, "live stack 0x21070");
    }
}
