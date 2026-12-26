//! Control.dll launch basis construction.

use crate::{
    control::effect_basis::{
        companion::{cross_4350, matrix_42d0},
        perpendicular_axis,
    },
    X87Stack,
};

/// Control.dll RVA 0x2b0f0. Build a row-major launch matrix from the live
/// direction, reference and translation. `normalize_cell` is Ngi32.dll +0x3722c.
pub fn launch_basis_2b0f0(
    stack: &mut X87Stack,
    direction: [u32; 3],
    reference: [u32; 3],
    translation: [u32; 3],
    mxcsr: &mut u32,
    normalize_cell: &mut u32,
) -> [u32; 16] {
    // The original rounds each direction × reference component to m32 before
    // calling Ngi32's length-returning normalizer. Operand order matters for NaNs.
    stack.fld_m32(reference[2]);
    stack.fmul_m32(direction[1]);
    stack.fld_m32(direction[2]);
    stack.fmul_m32(reference[1]);
    stack.fsubp_st1();
    let x = stack.fstp_m32();
    stack.fld_m32(direction[2]);
    stack.fmul_m32(reference[0]);
    stack.fld_m32(direction[0]);
    stack.fmul_m32(reference[2]);
    stack.fsubp_st1();
    let y = stack.fstp_m32();
    stack.fld_m32(direction[0]);
    stack.fmul_m32(reference[1]);
    stack.fld_m32(reference[0]);
    stack.fmul_m32(direction[1]);
    stack.fsubp_st1();
    let z = stack.fstp_m32();

    let mut normal = [0u8; 12];
    for (bytes, word) in normal.chunks_exact_mut(4).zip([x, y, z]) {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    crate::ngi32::fast::normalize_length_1df50(&mut normal, 0, normalize_cell, mxcsr, stack);
    let normal: [u32; 3] =
        std::array::from_fn(|i| u32::from_le_bytes(normal[4 * i..4 * i + 4].try_into().unwrap()));
    // FCOMP zero followed by TEST AH, 0x41 selects zero or unordered.
    if stack.fcomp_m32(0) & 0x4100 != 0 {
        let perpendicular = perpendicular_axis(stack, direction, mxcsr);
        let cross = cross_4350(stack, perpendicular, direction);
        return matrix_42d0(
            perpendicular,
            direction,
            cross,
            translation,
            [0, 0, 0, 0x3f80_0000],
        );
    }

    // The first normal × direction component remains in ST(0) until its
    // matrix store. The other two components are stored to m32 first.
    stack.fld_m32(normal[1]);
    stack.fmul_m32(direction[2]);
    stack.fld_m32(normal[2]);
    stack.fmul_m32(direction[1]);
    stack.fsubp_st1();
    stack.fld_m32(normal[2]);
    stack.fmul_m32(direction[0]);
    stack.fld_m32(normal[0]);
    stack.fmul_m32(direction[2]);
    stack.fsubp_st1();
    let cross_y = stack.fstp_m32();
    stack.fld_m32(normal[0]);
    stack.fmul_m32(direction[1]);
    stack.fld_m32(normal[1]);
    stack.fmul_m32(direction[0]);
    stack.fsubp_st1();
    let cross_z = stack.fstp_m32();

    let mut matrix = [0; 16];
    for i in 0..3 {
        stack.fld_m32(normal[i]);
        matrix[4 * i] = stack.fstp_m32();
        stack.fld_m32(direction[i]);
        matrix[4 * i + 1] = stack.fstp_m32();
        matrix[4 * i + 2] = match i {
            0 => stack.fstp_m32(),
            1 => {
                stack.fld_m32(cross_y);
                stack.fstp_m32()
            }
            _ => {
                stack.fld_m32(cross_z);
                stack.fstp_m32()
            }
        };
        stack.fld_m32(translation[i]);
        matrix[4 * i + 3] = stack.fstp_m32();
    }
    matrix[15] = 0x3f80_0000;
    matrix
}

#[cfg(test)]
mod tests;
