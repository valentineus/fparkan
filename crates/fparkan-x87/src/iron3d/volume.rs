use crate::X87Stack;

/// iron3d.dll RVA 0x5bbc0 @0x5bf59..0x5bf6a and @0x5c031..0x5c042.
pub fn volume_percent_5bf59(stack: &mut X87Stack, value: i32) -> u32 {
    stack.fild_m32(value);
    stack.fmul_m32(0x3c23d70a); // iron3d.dll RVA 0xe5b84.
    stack.fstp_m32()
}

/// iron3d.dll RVA 0x5bbc0 @0x5bd38..0x5c04b.
pub fn apply_volume_5bd38<C>(
    com: &mut C,
    stack: &mut X87Stack,
    mut exists: impl FnMut(&str) -> bool,
    mut read: impl FnMut(&str) -> i32,
    mut get: impl FnMut(&mut C, &mut X87Stack, u32, u32, &mut u32) -> u32,
    mut set: impl FnMut(&mut C, &mut X87Stack, u32, u32) -> u32,
) {
    const SFX: &str = "SFX_VOLUME";
    const CD: &str = "CD_VOLUME";
    if !exists(SFX) && !exists(CD) {
        let mut wave = 0;
        // The caller's stack slot at 0x5be78 is ESP + 0x10.
        get(com, stack, 2, 0x001afd18, &mut wave);
        stack.fld_m32(wave);
        stack.fmul_m32(0x3e800000); // iron3d.dll RVA 0xe5f48.
        let cd = stack.fstp_m32();
        set(com, stack, 1, cd);
        return;
    }
    if exists(SFX) {
        let volume = volume_percent_5bf59(stack, read(SFX));
        set(com, stack, 2, volume);
    }
    if exists(CD) {
        let volume = volume_percent_5bf59(stack, read(CD));
        set(com, stack, 1, volume);
    }
}

#[cfg(test)]
mod tests;
