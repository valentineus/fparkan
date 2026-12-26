use crate::X87Stack;

// Control.dll RVA 0x4350. X and Y are stored in scratch before Z is
// computed. The destination is written after all input reads.
pub(crate) fn cross_4350(stack: &mut X87Stack, axis: [u32; 3], u: [u32; 3]) -> [u32; 3] {
    stack.fld_m32(u[2]);
    stack.fmul_m32(axis[1]);
    stack.fld_m32(axis[2]);
    stack.fmul_m32(u[1]);
    stack.fsubp_st1();
    let x = stack.fstp_m32();
    stack.fld_m32(axis[2]);
    stack.fmul_m32(u[0]);
    stack.fld_m32(u[2]);
    stack.fmul_m32(axis[0]);
    stack.fsubp_st1();
    let y = stack.fstp_m32();
    stack.fld_m32(axis[0]);
    stack.fmul_m32(u[1]);
    stack.fld_m32(u[0]);
    stack.fmul_m32(axis[1]);
    stack.fsubp_st1();
    let z = stack.fstp_m32();
    [x, y, z]
}

// Control.dll RVA 0x42d0. The 16 arguments are copied as words.
pub(crate) fn matrix_42d0(
    axis: [u32; 3],
    u: [u32; 3],
    cross: [u32; 3],
    position: [u32; 3],
    bottom: [u32; 4],
) -> [u32; 16] {
    [
        axis[0],
        u[0],
        cross[0],
        position[0],
        axis[1],
        u[1],
        cross[1],
        position[1],
        axis[2],
        u[2],
        cross[2],
        position[2],
        bottom[0],
        bottom[1],
        bottom[2],
        bottom[3],
    ]
}

// Control.dll RVA 0x4070. `normalize_cell` is Ngi32.dll +0x3722c.
pub fn effect_basis_4070(
    stack: &mut X87Stack,
    axis: [u32; 3],
    aim: [u32; 3],
    position: [u32; 3],
    mxcsr: &mut u32,
    normalize_cell: &mut u32,
) -> [u32; 16] {
    stack.fld_m32(aim[1]);
    stack.fmul_m32(axis[2]);
    stack.fld_m32(axis[1]);
    stack.fmul_m32(aim[2]);
    stack.fsubp_st1();
    let x = stack.fstp_m32();
    stack.fld_m32(axis[0]);
    stack.fmul_m32(aim[2]);
    stack.fld_m32(aim[0]);
    stack.fmul_m32(axis[2]);
    stack.fsubp_st1();
    let y = stack.fstp_m32();
    stack.fld_m32(axis[1]);
    stack.fmul_m32(aim[0]);
    stack.fld_m32(axis[0]);
    stack.fmul_m32(aim[1]);
    stack.fsubp_st1();
    let z = stack.fstp_m32();

    let mut normal = [0_u8; 12];
    for (chunk, word) in normal.chunks_exact_mut(4).zip([x, y, z]) {
        chunk.copy_from_slice(&word.to_le_bytes());
    }
    // Ngi32.dll RVA 0x1df50 normalizes in place, updates the cell, and
    // leaves the length on ST(0) for the following FCOMP.
    crate::ngi32::fast::normalize_length_1df50(&mut normal, 0, normalize_cell, mxcsr, stack);
    let u: [u32; 3] =
        std::array::from_fn(|i| u32::from_le_bytes(normal[4 * i..4 * i + 4].try_into().unwrap()));
    if stack.fcomp_m32(0) & 0x4100 != 0 {
        // The fallback shares 0x3ef0's perpendicular axis selection. Its
        // matrix is packed as raw words by 0x42d0, including NaN payloads.
        let u = super::perpendicular_axis(stack, axis, mxcsr);
        let cross = cross_4350(stack, axis, u);
        return matrix_42d0(axis, u, cross, position, [0, 0, 0, 0x3f80_0000]);
    }

    // Positive length uses the same x87 stores as the tail of 0x3ef0.
    super::store_basis_matrix(stack, axis, u, position)
}

#[cfg(test)]
mod tests;
