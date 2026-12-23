// Terrain.dll RVA 0x1c000, copy six planes to the aligned storage.
pub(in crate::ffi) fn copy_planes_1c000(
    dst: &mut [u32],
    this: u32,
    src: &[u32],
    source: u32,
) -> u32 {
    dst[0x1f0 / 4] = this.wrapping_add(0xf) & !15;
    for offset in (0..0x60u32).step_by(0x10) {
        let d = dst[0x1f0 / 4].wrapping_add(offset).wrapping_sub(this) as usize / 4;
        let s = src[0x1f0 / 4].wrapping_add(offset).wrapping_sub(source) as usize / 4;
        dst[d..d + 4].copy_from_slice(&src[s..s + 4]);
    }
    this
}

// Terrain.dll RVA 0x4dee0, frustum copy constructor.
pub(in crate::ffi) fn copy_frustum_4dee0(
    dst: &mut [u32],
    this: u32,
    src: &[u32],
    source: u32,
) -> u32 {
    dst[0] = this.wrapping_add(0x10) & !15;
    let d = dst[0].wrapping_sub(this) as usize / 4;
    let s = src[0].wrapping_sub(source) as usize / 4;
    dst[d..d + 16].copy_from_slice(&src[s..s + 16]);
    for i in 0x50 / 4..=0x98 / 4 {
        dst[i] = src[i];
    }
    dst[0x9c / 4..0xe4 / 4].copy_from_slice(&src[0x9c / 4..0xe4 / 4]);
    dst[0xe4 / 4..0x12c / 4].copy_from_slice(&src[0xe4 / 4..0x12c / 4]);

    dst[0x31c / 4] = this.wrapping_add(0x13b) & !15;
    for offset in (0..0x60u32).step_by(0x10) {
        let d = dst[0x31c / 4].wrapping_add(offset).wrapping_sub(this) as usize / 4;
        let s = src[0x31c / 4].wrapping_add(offset).wrapping_sub(source) as usize / 4;
        dst[d..d + 4].copy_from_slice(&src[s..s + 4]);
    }
    dst[0x510 / 4] = this.wrapping_add(0x32f) & !15;
    for offset in (0..0x60u32).step_by(0x10) {
        let d = dst[0x510 / 4].wrapping_add(offset).wrapping_sub(this) as usize / 4;
        let s = src[0x510 / 4].wrapping_add(offset).wrapping_sub(source) as usize / 4;
        dst[d..d + 4].copy_from_slice(&src[s..s + 4]);
    }
    dst[0x514 / 4..0x550 / 4].copy_from_slice(&src[0x514 / 4..0x550 / 4]);
    for i in 0x550 / 4..=0x560 / 4 {
        dst[i] = src[i];
    }
    dst[0x564 / 4] = (dst[0x564 / 4] & 0xff000000) | (src[0x564 / 4] & 0x00ffffff);
    this
}

// Terrain.dll RVA 0x2a070 @0x2a172..0x2a313, inline frustum assignment.
pub(in crate::ffi) fn assign_2a172(dst: &mut [u32], this: u32, src: &[u32], source: u32) {
    let d = dst[0].wrapping_sub(this) as usize / 4;
    let s = src[0].wrapping_sub(source) as usize / 4;
    dst[d..d + 16].copy_from_slice(&src[s..s + 16]);
    for i in 0x50 / 4..=0x98 / 4 {
        dst[i] = src[i];
    }
    for i in (0x9c / 4..0xe4 / 4).step_by(3) {
        dst[i] = src[i];
        dst[i + 1] = src[i + 1];
        dst[i + 2] = src[i + 2];
    }
    for i in (0xe4 / 4..0x12c / 4).step_by(3) {
        dst[i] = src[i];
        dst[i + 1] = src[i + 1];
        dst[i + 2] = src[i + 2];
    }
    copy_planes_1c000(
        &mut dst[0x12c / 4..0x320 / 4],
        this.wrapping_add(0x12c),
        &src[0x12c / 4..0x320 / 4],
        source.wrapping_add(0x12c),
    );
    copy_planes_1c000(
        &mut dst[0x320 / 4..0x514 / 4],
        this.wrapping_add(0x320),
        &src[0x320 / 4..0x514 / 4],
        source.wrapping_add(0x320),
    );
    for i in 0x514 / 4..=0x54c / 4 {
        dst[i] = src[i];
    }
    for i in 0x550 / 4..=0x560 / 4 {
        dst[i] = src[i];
    }
    dst[0x564 / 4] = (dst[0x564 / 4] & 0xff000000) | (src[0x564 / 4] & 0x00ffffff);
}

#[cfg(test)]
mod tests;
