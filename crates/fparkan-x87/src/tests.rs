use super::*;

mod ai_math;
mod ani_triangle;
mod animesh;
mod arealmap;
mod behavior_curves;
mod behavior_expression;
mod behavior_timer;
mod behavior_values;
mod camera;
mod control;
mod control_resource;
mod crt_math;
mod div_memory;
mod div_switch;
mod division;
mod exponent;
mod hemisphere;
mod live;
mod material;
mod ngi_bind;
mod ngi_compose;
mod ngi_construct;
mod ngi_construct_oracle;
mod ngi_cpu;
mod ngi_create;
mod ngi_draw;
mod ngi_driver;
mod ngi_fast;
mod ngi_matrix;
mod ngi_projection;
mod ngi_render;
mod ngi_rows;
mod ngi_stages;
mod ngi_startup_oracle;
mod ngi_state;
mod ngi_texel;
mod ngi_texture;
mod normal;
mod point_poly;
mod point_projection;
mod remainder;
mod satellite;
mod segment_plane;
mod sky;
mod sun;
mod sun_params;

#[cfg(target_arch = "x86_64")]
#[test]
fn host_control_flags_and_stack_top_survive_a_stack_fault() {
    use core::arch::asm;
    #[repr(align(16))]
    struct State([u8; 512]);
    let mut original = State([0; 512]);
    let mut before = State([0; 512]);
    let mut after = State([0; 512]);
    let host_cw = 0x0b7f_u16;
    // SAFETY: FXSAVE areas are aligned and large enough. All exceptions
    // remain masked and the x87 stack is empty across the Rust calls.
    unsafe {
        asm!(
            "fnsave [{original}]", "fldcw word ptr [{cw}]",
            "fldz", "fldz", "fdivp", "fstp st(0)", "fxsave64 [{before}]",
            original = in(reg) &raw mut original, cw = in(reg) &raw const host_cw,
            before = in(reg) &raw mut before,
        );
    }
    let mut pair = [0.0; 2];
    let mut stack = X87Stack::EMPTY;
    ngi32::ngi_get_sin_cos(&mut stack, f64::from_bits(0x43e0000000000000), &mut pair);
    let sw = stack.status;
    let integer = terrain::ftol(fld64(1.5));
    // SAFETY: restore x87 only. The host's XMM registers may now hold
    // live Rust values, so do not overwrite them with a stale snapshot.
    unsafe {
        asm!("fxsave64 [{after}]", "frstor [{original}]",
            after = in(reg) &raw mut after, original = in(reg) &raw const original);
    }
    assert_eq!(&before.0[..5], &after.0[..5]);
    assert_eq!((sw, integer), (0x0c41, 1));
}

// Ngi32.dll +0x1b6e0: binary64 input, binary32 sin/cos and final x87 SW.
const SINCOS: &[(u64, [u32; 2], u16)] = &[
    (0, [0, 0x3f800000], 0),
    (0x8000000000000000, [0x80000000, 0x3f800000], 0),
    (0x3ff0000000000000, [0x3f576aa4, 0x3f0a5140], 0x20),
    (0xbff0000000000000, [0xbf576aa4, 0x3f0a5140], 0x20),
    (0x400921fb54442d18, [0x250d3000, 0xbf800000], 0x20),
    (0x3ff921fb54442d18, [0x3f800000, 0x248d3000], 0x20),
    (0x43dfffffffffffff, [0x3f7cc270, 0xbe2269b7], 0x20),
    (0x43e0000000000000, [0xffc00000, 0x5f000000], 0xc41),
    (0xc3e0000000000000, [0xffc00000, 0xdf000000], 0xc41),
    (0x7ff0000000000000, [0xffc00000, 0xffc00000], 1),
    (0x7ff8002468ace000, [0x7fc00123, 0x7fc00123], 0),
    (1, [0, 0x3f800000], 0x32),
];

#[test]
fn sincos_preserves_store_order_and_stack_fault() {
    for &(angle, expected, sw) in SINCOS {
        let mut pair = [0.0; 2];
        let mut stack = X87Stack::EMPTY;
        ngi32::ngi_get_sin_cos(&mut stack, f64::from_bits(angle), &mut pair);
        let status = stack.status;
        assert_eq!(
            (pair.map(f32::to_bits), status),
            (expected, sw),
            "{angle:x}"
        );
    }
}

// FLD m64, Terrain.dll +0x58e14 and the three FISTP routines at RVA 0x1000.
const INTEGERS: &[(u64, i64, i64)] = &[
    (0, 0, 0),
    (0x3fe0000000000000, 0, 0),
    (0x3ff8000000000000, 1, 2),
    (0x4004000000000000, 2, 2),
    (0xbff8000000000000, -1, -2),
    (0x41f00000001c0000, 0x100000001, 0x100000002),
    (0x43dfffffffffffff, 0x7ffffffffffffc00, 0x7ffffffffffffc00),
    (0x43e0000000000000, i64::MIN, i64::MIN),
    (0xc3e0000000000000, i64::MIN, i64::MIN),
    (0x7ff0000000000000, i64::MIN, i64::MIN),
    (0x7ff8002468ace000, i64::MIN, i64::MIN),
];

// ST(0) as an explicit significand and sign/exponent. The adjacent values
// on either side of 0.5 would both become exactly 0.5 through an f64.
fn extended_rounding_inputs() -> impl Iterator<Item = (Real, i64)> {
    [
        (0_u64, 0x8000_u16, 0),
        (1, 0, 0),
        (0xffff_ffff_ffff_ffff, 0x3ffd, 0),
        (0x8000_0000_0000_0001, 0x3ffe, 1),
        (0x8000_0000_0000_0001, 0xbffe, -1),
        (0xa000_0000_0000_0000, 0xc000, -2),
        (0xffff_ffff_8000_0000, 0x401e, 0x1_0000_0000),
    ]
    .into_iter()
    .map(|(mantissa, exponent, result)| {
        let mut value = [0; 10];
        value[..8].copy_from_slice(&mantissa.to_le_bytes());
        value[8..].copy_from_slice(&exponent.to_le_bytes());
        (value, result)
    })
    .chain([i64::MAX, i64::MIN + 1].map(|value| (fild64(value), value)))
}

#[test]
fn rounding_and_truncation_match_both_qwords_and_low_return() {
    let inputs = INTEGERS.iter().map(|&(bits, truncated, rounded)| {
        let value = fld64(f64::from_bits(bits));
        assert_eq!(terrain::ftol(value), truncated, "{bits:x}");
        (value, rounded)
    });
    for (value, rounded) in inputs.chain(extended_rounding_inputs()) {
        for round in [
            behavior::round_to_word,
            crate::arealmap::round_to_word,
            wizard::round_to_word,
        ] {
            let mut scratch = -1;
            let low = round(value, &mut scratch);
            assert_eq!((scratch, low), (rounded, rounded as u32), "{value:x?}");
        }
    }
}

#[test]
fn real_preserves_all_significant_integer_bits_until_store() {
    let x = fild64(i64::MAX);
    assert_eq!(terrain::ftol(x), i64::MAX);
    assert_eq!(fst64(x).to_bits(), 0x43e0000000000000);
    assert_eq!(terrain::ftol(fld64(fst64(x))), i64::MIN);
    assert_eq!(fistp64(fadd(fild32(16_777_216), fild32(1))), 16_777_216);
}

// ai.dll +0x5c70 receives (word, !word). Bytes 0..4 of the object survive.
const COORDINATES: &[(u32, u32, u32)] = &[
    (0, 0, 0x4f800000),
    (1, 0x3f800000, 0x4f800000),
    (0x01000001, 0x4b800000, 0x4f7f0000),
    (0x01000003, 0x4b800002, 0x4f7f0000),
    (0xffffffff, 0x4f800000, 0),
    (0x80000001, 0x4f000000, 0x4f000000),
];

#[test]
fn unsigned_coordinates_use_zero_extended_qwords() {
    for &(word, x, y) in COORDINATES {
        let mut record = [0xabad1dea, 0, 0];
        ai::store_coordinates(&mut record, word, !word);
        assert_eq!(record, [0xabad1dea, x, y]);
    }
}

const DIMENSIONS: &[(i32, i32, [u32; 3])] = &[
    (640, 480, [0x3faaaaab, 0x3f800000, 0x3f800000]),
    (1, 3, [0x3eaaaaab, 0x3acccccd, 0x3bccccce]),
    (-3, 2, [0xbfc00000, 0xbb99999a, 0x3b888889]),
    (-1, 0, [0xff800000, 0xbacccccd, 0]),
    (0, 0, [0xffc00000, 0, 0]),
    (i32::MIN, i32::MAX, [0xbf800000, 0xca4ccccd, 0x4a888889]),
    (16777217, -16777219, [0xbf7ffffe, 0x46ccccce, 0xc708888b]),
    (-1, -2, [0x3f000000, 0xbacccccd, 0xbb888889]),
];

#[test]
fn signed_dimensions_preserve_zero_division_and_record_address() {
    for &(w, h, [ratio, sx, sy]) in DIMENSIONS {
        let mut record = [u32::MAX; 6];
        let addr = record.as_ptr();
        let mut stack = X87Stack::EMPTY;
        let result = services::set_dimensions(&mut stack, &mut record, w, h, 0x80001234);
        assert_eq!(result.as_ptr(), addr);
        assert_eq!(*result, [w as u32, h as u32, 0x80001234, ratio, sx, sy]);
    }
}

#[test]
fn constant_initializers_match_dll_globals() {
    let mut dst = f32::NAN;
    iron3d::init_sine(&mut dst);
    assert_eq!(dst.to_bits(), 0x3f000000);
    terrain::init_cosine(&mut dst);
    assert_eq!(dst.to_bits(), 0x3f3504f3);
    terrain::init_sqrt_two(&mut dst);
    assert_eq!(dst.to_bits(), 0x3fb504f3);
}

// Arithmetic after the virtual query in Terrain.dll +0x4f9c0.
// This tests the x87 operations, not the object interface.
fn angles(xyz: [u32; 3]) -> [u32; 3] {
    let [x, y, z] = xyz.map(|word| fld32(f32::from_bits(word)));
    let first = fst32(fpatan(y, x));
    let second = fst32(fpatan(x, y));
    let radius = fsqrt(fadd(fmul(y, y), fmul(x, x)));
    [first, second, fst32(fpatan(z, radius))].map(f32::to_bits)
}

#[rustfmt::skip]
const ANGLES: &[([u32; 3], [u32; 3])] = &[
    ([0, 0, 0], [0, 0, 0]),
    ([0x80000000, 0, 0x80000000], [0x40490fdb, 0x80000000, 0x80000000]),
    ([0x3f800000; 3], [0x3f490fdb, 0x3f490fdb, 0x3f1d9014]),
    ([0xc0400000, 0x40800000, 0xc0a00000], [0x400db70d, 0xbf24bc7d, 0xbf490fdb]),
    ([0x40000000, 0xbf800000, 0x3f000000], [0xbeed6338, 0x40023454, 0x3e614487]),
    ([0xc0000000, 0xc0000000, 0x3f800000], [0xc016cbe4, 0xc016cbe4, 0x3eadff1b]),
    ([0x00800000; 3], [0x3f490fdb, 0x3f490fdb, 0x3f1d9014]),
    ([0x7f7fffff; 3], [0x3f490fdb, 0x3f490fdb, 0x3f1d9014]),
    ([0x3f810004, 0x3f7ff091, 0x3faf981a], [0x3f48091e, 0x3f4a1697, 0x3f44aed0]),
];

#[test]
fn atan_quadrants_and_intermediate_exponent_range() {
    for &(input, expected) in ANGLES {
        assert_eq!(angles(input), expected, "{input:x?}");
    }
}
