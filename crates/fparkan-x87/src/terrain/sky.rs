use crate::{fadd, fdiv, fld32, fmul, fsin, fst32};

// Terrain.dll RVA 0x3e230, destination 0x72e0c.
pub fn init_3e230(words: &mut [u32; 9]) {
    let pi = fld32(f32::from_bits(0x4049_0fd0));
    words[8] = fst32(fdiv(fld32(1.0), pi)).to_bits();
}

// Terrain.dll RVA 0x3e250, destination 0x72e08.
pub fn init_3e250(words: &mut [u32; 9]) {
    let pi = fld32(f32::from_bits(0x4049_0fd0));
    words[7] = fst32(fmul(pi, fld32(0.5))).to_bits();
}

// Terrain.dll RVA 0x3e270, destination 0x72e04.
pub fn init_3e270(words: &mut [u32; 9]) {
    let pi = fld32(f32::from_bits(0x4049_0fd0));
    words[6] = fst32(fadd(pi, pi)).to_bits();
}

// Terrain.dll RVA 0x3e280, destination 0x72e00.
pub fn init_3e280(words: &mut [u32; 9]) {
    let angle = fld32(f32::from_bits(words[7]));
    words[5] = fst32(fmul(angle, fld32(0.5))).to_bits();
}

// Terrain.dll RVA 0x3e2a0, destination 0x72dfc.
pub fn init_3e2a0(words: &mut [u32; 9]) {
    let angle = fld32(f32::from_bits(words[5]));
    let sine = fsin(fmul(angle, fld32(0.5)));
    let numerator = fmul(fld32(10000.0), fld32(0.5));
    words[4] = fst32(fdiv(numerator, fmul(sine, sine))).to_bits();
}

// Terrain.dll RVA 0x3e2d0, destination 0x72df8.
pub fn init_3e2d0(words: &mut [u32; 9]) {
    words[3] = fst32(fadd(fld32(-5000.0), fld32(10000.0))).to_bits();
}

// Terrain.dll RVA 0x3e2f0, destination 0x72df4.
pub fn init_3e2f0(words: &mut [u32; 9]) {
    let value = fld32(f32::from_bits(words[4]));
    let scale = fld32(f32::from_bits(0x3eaa_aaab));
    words[2] = fst32(fmul(value, scale)).to_bits();
}

// Terrain.dll RVA 0x3e310, destination 0x72df0.
pub fn init_3e310(words: &mut [u32; 9]) {
    words[1] = fst32(fmul(fld32(20000.0), fld32(0.5))).to_bits();
}

// Terrain.dll RVA 0x3e330, destination 0x72dec.
pub fn init_3e330(words: &mut [u32; 9]) -> u32 {
    words[0] = 0x400 | 0x10;
    words[0]
}

// Terrain.dll RVA 0x43150, destination 0x72f04.
pub fn init_43150(words: &mut [u32; 9]) {
    let pi = fld32(f32::from_bits(0x4049_0fd0));
    words[8] = fst32(fdiv(fld32(1.0), pi)).to_bits();
}

// Terrain.dll RVA 0x43170, destination 0x72f00.
pub fn init_43170(words: &mut [u32; 9]) {
    let pi = fld32(f32::from_bits(0x4049_0fd0));
    words[7] = fst32(fmul(pi, fld32(0.5))).to_bits();
}

// Terrain.dll RVA 0x43190, destination 0x72efc.
pub fn init_43190(words: &mut [u32; 9]) {
    let pi = fld32(f32::from_bits(0x4049_0fd0));
    words[6] = fst32(fadd(pi, pi)).to_bits();
}

// Terrain.dll RVA 0x431a0, destination 0x72ef8.
pub fn init_431a0(words: &mut [u32; 9]) {
    let angle = fld32(f32::from_bits(words[7]));
    words[5] = fst32(fmul(angle, fld32(0.5))).to_bits();
}

// Terrain.dll RVA 0x431c0, destination 0x72ef4.
pub fn init_431c0(words: &mut [u32; 9]) {
    let angle = fld32(f32::from_bits(words[5]));
    let sine = fsin(fmul(angle, fld32(0.5)));
    let numerator = fmul(fld32(10000.0), fld32(0.5));
    words[4] = fst32(fdiv(numerator, fmul(sine, sine))).to_bits();
}

// Terrain.dll RVA 0x431f0, destination 0x72ef0.
pub fn init_431f0(words: &mut [u32; 9]) {
    words[3] = fst32(fadd(fld32(-5000.0), fld32(10000.0))).to_bits();
}

// Terrain.dll RVA 0x43210, destination 0x72eec.
pub fn init_43210(words: &mut [u32; 9]) {
    let value = fld32(f32::from_bits(words[4]));
    let scale = fld32(f32::from_bits(0x3eaa_aaab));
    words[2] = fst32(fmul(value, scale)).to_bits();
}

// Terrain.dll RVA 0x43230, destination 0x72ee8.
pub fn init_43230(words: &mut [u32; 9]) {
    words[1] = fst32(fmul(fld32(20000.0), fld32(0.5))).to_bits();
}

// Terrain.dll RVA 0x43250, destination 0x72ee4.
pub fn init_43250(words: &mut [u32; 9]) -> u32 {
    words[0] = 0x400 | 0x10;
    words[0]
}

// Terrain.dll RVA 0x43db0, destination 0x73058.
pub fn init_43db0(words: &mut [u32; 9]) {
    let pi = fld32(f32::from_bits(0x4049_0fd0));
    words[8] = fst32(fdiv(fld32(1.0), pi)).to_bits();
}

// Terrain.dll RVA 0x43dd0, destination 0x73054.
pub fn init_43dd0(words: &mut [u32; 9]) {
    let pi = fld32(f32::from_bits(0x4049_0fd0));
    words[7] = fst32(fmul(pi, fld32(0.5))).to_bits();
}

// Terrain.dll RVA 0x43df0, destination 0x73050.
pub fn init_43df0(words: &mut [u32; 9]) {
    let pi = fld32(f32::from_bits(0x4049_0fd0));
    words[6] = fst32(fadd(pi, pi)).to_bits();
}

// Terrain.dll RVA 0x43e00, destination 0x7304c.
pub fn init_43e00(words: &mut [u32; 9]) {
    let angle = fld32(f32::from_bits(words[7]));
    words[5] = fst32(fmul(angle, fld32(0.5))).to_bits();
}

// Terrain.dll RVA 0x43e20, destination 0x73048.
pub fn init_43e20(words: &mut [u32; 9]) {
    let angle = fld32(f32::from_bits(words[5]));
    let sine = fsin(fmul(angle, fld32(0.5)));
    let numerator = fmul(fld32(10000.0), fld32(0.5));
    words[4] = fst32(fdiv(numerator, fmul(sine, sine))).to_bits();
}

// Terrain.dll RVA 0x43e50, destination 0x73044.
pub fn init_43e50(words: &mut [u32; 9]) {
    words[3] = fst32(fadd(fld32(-5000.0), fld32(10000.0))).to_bits();
}

// Terrain.dll RVA 0x43e70, destination 0x73040.
pub fn init_43e70(words: &mut [u32; 9]) {
    let value = fld32(f32::from_bits(words[4]));
    let scale = fld32(f32::from_bits(0x3eaa_aaab));
    words[2] = fst32(fmul(value, scale)).to_bits();
}

// Terrain.dll RVA 0x43e90, destination 0x7303c.
pub fn init_43e90(words: &mut [u32; 9]) {
    words[1] = fst32(fmul(fld32(20000.0), fld32(0.5))).to_bits();
}

// Terrain.dll RVA 0x43eb0, destination 0x73038.
pub fn init_43eb0(words: &mut [u32; 9]) -> u32 {
    words[0] = 0x400 | 0x10;
    words[0]
}

// Terrain.dll RVA 0x47150, destination 0x73250.
pub fn init_47150(words: &mut [u32; 9]) {
    let pi = fld32(f32::from_bits(0x4049_0fd0));
    words[8] = fst32(fdiv(fld32(1.0), pi)).to_bits();
}

// Terrain.dll RVA 0x47170, destination 0x7324c.
pub fn init_47170(words: &mut [u32; 9]) {
    let pi = fld32(f32::from_bits(0x4049_0fd0));
    words[7] = fst32(fmul(pi, fld32(0.5))).to_bits();
}

// Terrain.dll RVA 0x47190, destination 0x73248.
pub fn init_47190(words: &mut [u32; 9]) {
    let pi = fld32(f32::from_bits(0x4049_0fd0));
    words[6] = fst32(fadd(pi, pi)).to_bits();
}

// Terrain.dll RVA 0x471a0, destination 0x73244.
pub fn init_471a0(words: &mut [u32; 9]) {
    let angle = fld32(f32::from_bits(words[7]));
    words[5] = fst32(fmul(angle, fld32(0.5))).to_bits();
}

// Terrain.dll RVA 0x471c0, destination 0x73240.
pub fn init_471c0(words: &mut [u32; 9]) {
    let angle = fld32(f32::from_bits(words[5]));
    let sine = fsin(fmul(angle, fld32(0.5)));
    let numerator = fmul(fld32(10000.0), fld32(0.5));
    words[4] = fst32(fdiv(numerator, fmul(sine, sine))).to_bits();
}

// Terrain.dll RVA 0x471f0, destination 0x7323c.
pub fn init_471f0(words: &mut [u32; 9]) {
    words[3] = fst32(fadd(fld32(-5000.0), fld32(10000.0))).to_bits();
}

// Terrain.dll RVA 0x47210, destination 0x73238.
pub fn init_47210(words: &mut [u32; 9]) {
    let value = fld32(f32::from_bits(words[4]));
    let scale = fld32(f32::from_bits(0x3eaa_aaab));
    words[2] = fst32(fmul(value, scale)).to_bits();
}

// Terrain.dll RVA 0x47230, destination 0x73234.
pub fn init_47230(words: &mut [u32; 9]) {
    words[1] = fst32(fmul(fld32(20000.0), fld32(0.5))).to_bits();
}

// Terrain.dll RVA 0x47250, destination 0x73230.
pub fn init_47250(words: &mut [u32; 9]) -> u32 {
    words[0] = 0x400 | 0x10;
    words[0]
}

// Terrain.dll RVA 0x49a30, destination 0x73390.
pub fn init_49a30(words: &mut [u32; 9]) {
    let pi = fld32(f32::from_bits(0x4049_0fd0));
    words[8] = fst32(fdiv(fld32(1.0), pi)).to_bits();
}

// Terrain.dll RVA 0x49a50, destination 0x7338c.
pub fn init_49a50(words: &mut [u32; 9]) {
    let pi = fld32(f32::from_bits(0x4049_0fd0));
    words[7] = fst32(fmul(pi, fld32(0.5))).to_bits();
}

// Terrain.dll RVA 0x49a70, destination 0x73388.
pub fn init_49a70(words: &mut [u32; 9]) {
    let pi = fld32(f32::from_bits(0x4049_0fd0));
    words[6] = fst32(fadd(pi, pi)).to_bits();
}

// Terrain.dll RVA 0x49a80, destination 0x73384.
pub fn init_49a80(words: &mut [u32; 9]) {
    let angle = fld32(f32::from_bits(words[7]));
    words[5] = fst32(fmul(angle, fld32(0.5))).to_bits();
}

// Terrain.dll RVA 0x49aa0, destination 0x73380.
pub fn init_49aa0(words: &mut [u32; 9]) {
    let angle = fld32(f32::from_bits(words[5]));
    let sine = fsin(fmul(angle, fld32(0.5)));
    let numerator = fmul(fld32(10000.0), fld32(0.5));
    words[4] = fst32(fdiv(numerator, fmul(sine, sine))).to_bits();
}

// Terrain.dll RVA 0x49ad0, destination 0x7337c.
pub fn init_49ad0(words: &mut [u32; 9]) {
    words[3] = fst32(fadd(fld32(-5000.0), fld32(10000.0))).to_bits();
}

// Terrain.dll RVA 0x49af0, destination 0x73378.
pub fn init_49af0(words: &mut [u32; 9]) {
    let value = fld32(f32::from_bits(words[4]));
    let scale = fld32(f32::from_bits(0x3eaa_aaab));
    words[2] = fst32(fmul(value, scale)).to_bits();
}

// Terrain.dll RVA 0x49b10, destination 0x73374.
pub fn init_49b10(words: &mut [u32; 9]) {
    words[1] = fst32(fmul(fld32(20000.0), fld32(0.5))).to_bits();
}

// Terrain.dll RVA 0x49b30, destination 0x73370.
pub fn init_49b30(words: &mut [u32; 9]) -> u32 {
    words[0] = 0x400 | 0x10;
    words[0]
}
