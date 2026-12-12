//! Terrain.dll, global words at RVA 0x73354 through 0x73368.

use crate::{fcos, fld32, fmul, fst32};

const PI: f32 = f32::from_bits(0x4049_0fd0); // RVA 0x65ffc
const INV_180: f32 = f32::from_bits(0x3bb6_0b61); // RVA 0x660dc

// Terrain.dll RVA 0x4a710
pub fn init_angle_15(words: &mut [u32; 6]) {
    let product = fmul(fld32(PI), fld32(15.0));
    words[5] = fst32(fmul(product, fld32(INV_180))).to_bits();
}

// Terrain.dll RVA 0x4a730
pub fn init_cos_15(words: &mut [u32; 6]) {
    words[4] = fst32(fcos(fld32(f32::from_bits(words[5])))).to_bits();
}

// Terrain.dll RVA 0x4a740
pub fn init_glare_scale(words: &mut [u32; 6]) {
    let one = 1.0_f32;
    // FSUB reads the original m32real directly, including signaling NaNs.
    x87!(
        "fld dword ptr [{one}]",
        "fsub dword ptr [{words} + 16]",
        "fdivr dword ptr [{one}]",
        "fstp dword ptr [{words} + 12]";
        one = in(reg) &raw const one, words = in(reg) words.as_mut_ptr()
    );
}

// Terrain.dll RVA 0x4a760
pub fn init_cos_30(words: &mut [u32; 6]) {
    let product = fmul(fld32(PI), fld32(30.0));
    words[2] = fst32(fcos(fmul(product, fld32(INV_180)))).to_bits();
}

// Terrain.dll RVA 0x4a780
pub fn init_cos_60(words: &mut [u32; 6]) {
    let product = fmul(fld32(PI), fld32(60.0));
    words[1] = fst32(fcos(fmul(product, fld32(INV_180)))).to_bits();
}

// Terrain.dll RVA 0x4a7a0
pub fn init_height_scale(words: &mut [u32; 6]) {
    let one = 1.0_f32;
    // Keep the difference in ST(0) until FDIVR, with no intermediate store.
    x87!(
        "fld dword ptr [{words} + 8]",
        "fsub dword ptr [{words} + 4]",
        "fdivr dword ptr [{one}]",
        "fstp dword ptr [{words}]";
        one = in(reg) &raw const one, words = in(reg) words.as_mut_ptr()
    );
}
