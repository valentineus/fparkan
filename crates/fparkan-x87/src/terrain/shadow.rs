//! Terrain.dll shadow projection matrix arithmetic.

use crate::X87Stack;

/// Terrain.dll RVA 0x19670, scale one column of the first three matrix rows.
pub fn scale_column_19670(stack: &mut X87Stack, matrix: &mut [u32; 16], column: u32, factor: u32) {
    let offset = column.wrapping_mul(4);
    for row in [0u32, 0x10, 0x20] {
        stack.fld_m32(factor);
        let index = row.wrapping_add(offset) as usize / 4;
        let word = matrix.get_mut(index).unwrap_or_else(|| {
            panic!("Terrain.dll RVA 0x19670: matrix word {index} out of bounds")
        });
        stack.fmul_m32(*word);
        *word = stack.fstp_m32();
    }
}

/// Terrain.dll RVA 0x31f20, selects a scale component using x87 C0.
pub fn largest_scale_31f20(stack: &mut X87Stack, scale: [u32; 3]) -> u32 {
    stack.fld_m32(scale[0]);
    if stack.fcomp_m32(scale[1]) & 0x100 != 0 {
        stack.fld_m32(scale[1]);
        if stack.fcomp_m32(scale[2]) & 0x100 != 0 {
            2
        } else {
            1
        }
    } else {
        stack.fld_m32(scale[0]);
        if stack.fcomp_m32(scale[2]) & 0x100 != 0 {
            2
        } else {
            0
        }
    }
}

/// Terrain.dll RVA 0x30db9..0x30f29, matrix and local scale words in 0x30d00.
pub fn scale_shadow_matrix_30d00(
    stack: &mut X87Stack,
    mut matrix: [u32; 16],
    scale: [u32; 3],
) -> ([u32; 16], [u32; 7]) {
    let mut local = [0; 7];
    local[..3].copy_from_slice(&scale);
    for (i, factor) in scale.into_iter().enumerate() {
        stack.fld_m32(0x3f800000);
        stack.fdiv_m32(factor);
        local[i + 3] = stack.fstp_m32();
    }
    local[6] = (8 << 16) | (largest_scale_31f20(stack, scale) & 0xffff);
    scale_column_19670(stack, &mut matrix, 0, scale[0]);
    scale_column_19670(stack, &mut matrix, 1, scale[1]);
    for i in [2, 6, 10] {
        stack.fld_m32(scale[2]);
        stack.fmul_m32(matrix[i]);
        matrix[i] = stack.fstp_m32();
    }
    (matrix, local)
}

#[cfg(test)]
mod tests;
