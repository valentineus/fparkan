use crate::{fcos, fld32, fld64, fsqrt, fst32, Real};

pub mod camera;
pub mod projection;
pub mod sky;
pub mod sun;
pub mod sun_params;

/// Terrain.dll RVA 0x6210. Constant at RVA 0x64208, destination at 0x718f0.
pub fn init_cosine(destination: &mut f32) {
    *destination = fst32(fcos(fld32(f32::from_bits(0x3f49_0fdb))));
}

/// Terrain.dll RVA 0x44c80. Constant at RVA 0x65d90, destination at 0x73030.
pub fn init_sqrt_two(destination: &mut f32) {
    *destination = fst32(fsqrt(fld64(2.0)));
}

/// Terrain.dll RVA 0x58e14 (__ftol). Temporarily set both rounding bits,
/// then restore the original word before returning EDX:EAX.
pub fn ftol(value: Real) -> i64 {
    let mut words = [0_u16; 2];
    let mut result = 0_i64;
    x87!(
        "fld tbyte ptr [{value}]",
        "fstcw word ptr [{words}]",
        "mov ax, word ptr [{words}]",
        "or ah, 0x0c",
        "mov word ptr [{words} + 2], ax",
        "fldcw word ptr [{words} + 2]",
        "fistp qword ptr [{result}]",
        "fldcw word ptr [{words}]";
        value = in(reg) &raw const value, words = in(reg) words.as_mut_ptr(),
        result = in(reg) &raw mut result, out("ax") _
    );
    result
}
