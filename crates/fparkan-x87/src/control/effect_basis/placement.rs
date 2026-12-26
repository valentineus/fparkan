use crate::control::camera::points::{
    evaluate_point_1b4f0, CameraPoint, PointArithmetic, PointOutputs,
};
use crate::X87Stack;

// Control.dll RVA 0x3650. The squared length remains on ST(0).
pub fn length_squared_3650(stack: &mut X87Stack, axis: [u32; 3]) {
    stack.fld_m32(axis[2]);
    stack.fld_m32(axis[1]);
    stack.fld_m32(axis[0]);
    stack.fld_st(0);
    stack.fmul_st0_st1();
    stack.fld_st(2);
    stack.fmul_st0_st3();
    stack.faddp_st1();
    stack.fld_st(3);
    stack.fmul_st0_st4();
    stack.faddp_st1();
    stack.fstp_st3();
    stack.fstp_st0();
    stack.fstp_st0();
}

// Control.dll RVA 0x3ea0. Only the three basis columns are written.
// The middle column and the first row of the last column load scale first.
pub fn scale_basis_3ea0(stack: &mut X87Stack, matrix: &mut [u32; 16], scale: [u32; 3]) {
    for row in 0..3 {
        let i = 4 * row;
        stack.fld_m32(matrix[i]);
        stack.fmul_m32(scale[0]);
        matrix[i] = stack.fstp_m32();
    }
    for row in 0..3 {
        let i = 4 * row + 1;
        stack.fld_m32(scale[1]);
        stack.fmul_m32(matrix[i]);
        matrix[i] = stack.fstp_m32();
    }
    stack.fld_m32(scale[2]);
    stack.fmul_m32(matrix[2]);
    matrix[2] = stack.fstp_m32();
    for row in 1..3 {
        let i = 4 * row + 2;
        stack.fld_m32(matrix[i]);
        stack.fmul_m32(scale[2]);
        matrix[i] = stack.fstp_m32();
    }
}

// Control.dll RVA 0x3620. C3 also accepts unordered comparisons.
pub(crate) fn equal_3620(stack: &mut X87Stack, left: [u32; 3], right: [u32; 3]) -> bool {
    for i in 0..3 {
        stack.fld_m32(left[i]);
        if stack.fcomp_m32(right[i]) & 0x4000 == 0 {
            return false;
        }
    }
    true
}

// Control.dll RVA 0x3780. Store a three-word column into the affine matrix.
pub(in crate::control) fn set_column_3780(matrix: &mut [u32; 16], column: usize, value: [u32; 3]) {
    matrix[column] = value[0];
    matrix[4 + column] = value[1];
    matrix[8 + column] = value[2];
}

/// Control.dll RVA 0x2800, type 4. Resolve the three local CPT points and
/// compute the matrix passed to the effect. The caller owns the effect.
pub fn type4_matrix_2800(
    stack: &mut X87Stack,
    points: [CameraPoint; 3],
    owner_scale: [u32; 3],
    mxcsr: &mut u32,
    normalize_cell: &mut u32,
) -> [u32; 16] {
    let mut positions = [[0; 3]; 3];
    let mut directions = [[0; 3]; 3];
    for (i, point) in points.into_iter().enumerate() {
        let mut memory = [0; 24];
        evaluate_point_1b4f0(
            point,
            owner_scale,
            1,
            PointOutputs {
                position: Some(0),
                direction: Some(12),
            },
            &mut memory,
            PointArithmetic { stack, mxcsr },
            |_, _, _, _, _| unreachable!("local CPT query cannot access the mesh"),
        )
        .expect("both triples fit in 24 bytes");
        for j in 0..3 {
            positions[i][j] = u32::from_le_bytes(memory[4 * j..4 * j + 4].try_into().unwrap());
            directions[i][j] =
                u32::from_le_bytes(memory[12 + 4 * j..16 + 4 * j].try_into().unwrap());
        }
    }

    // The X sum stays on ST(0) across the Y and Z stores. Only the latter
    // two sums are rounded to binary32 before adding the third point.
    stack.fld_m32(positions[1][0]);
    stack.fadd_m32(positions[0][0]);
    stack.fld_m32(positions[1][1]);
    stack.fadd_m32(positions[0][1]);
    let tmp_y = stack.fstp_m32();
    stack.fld_m32(positions[1][2]);
    stack.fadd_m32(positions[0][2]);
    let tmp_z = stack.fstp_m32();
    stack.fadd_m32(positions[2][0]);
    stack.fld_m32(positions[2][1]);
    stack.fadd_m32(tmp_y);
    let sum_y = stack.fstp_m32();
    stack.fld_m32(positions[2][2]);
    stack.fadd_m32(tmp_z);
    let sum_z = stack.fstp_m32();
    const THIRD: u32 = 0x3eaa_aaab; // Control.dll +0x3b23c.
    stack.fmul_m32(THIRD);
    let center_x = stack.fstp_m32();
    stack.fld_m32(sum_y);
    stack.fmul_m32(THIRD);
    let center_y = stack.fstp_m32();
    stack.fld_m32(sum_z);
    stack.fmul_m32(THIRD);
    let center_z = stack.fstp_m32();
    let center = [center_x, center_y, center_z];

    // The first two comparisons are inlined in 0x2800. A failed X comparison
    // against direction 2 jumps directly to the 0x3620 calls at 0x2d53.
    let same_01 = equal_3620(stack, directions[0], directions[1]);
    let mut skip_02 = false;
    let mut same_all = false;
    if same_01 {
        stack.fld_m32(directions[0][0]);
        let same_x = stack.fcomp_m32(directions[2][0]) & 0x4000 != 0;
        if same_x {
            stack.fld_m32(directions[0][1]);
            let same_y = stack.fcomp_m32(directions[2][1]) & 0x4000 != 0;
            if same_y {
                stack.fld_m32(directions[0][2]);
                same_all = stack.fcomp_m32(directions[2][2]) & 0x4000 != 0;
            }
        } else {
            skip_02 = true;
        }
    }
    if same_all {
        length_squared_3650(stack, directions[0]);
        stack.fsqrt();
        let length = stack.fstp_m32();
        let mut axis = [0; 3];
        for i in (0..3).rev() {
            stack.fld_m32(directions[0][i]);
            stack.fdiv_m32(length);
            axis[i] = stack.fstp_m32();
        }
        let mut matrix = super::effect_basis_3ef0(stack, axis, center, mxcsr);
        scale_basis_3ea0(stack, &mut matrix, [length; 3]);
        return matrix;
    }
    if !skip_02 && equal_3620(stack, directions[0], directions[2]) {
        return super::companion::effect_basis_4070(
            stack,
            directions[0],
            directions[1],
            center,
            mxcsr,
            normalize_cell,
        );
    }
    let aim = if equal_3620(stack, directions[0], directions[1]) {
        directions[2]
    } else if equal_3620(stack, directions[1], directions[2]) {
        directions[1]
    } else {
        // The distinct-direction path starts with the initialized identity
        // and uses four integer column stores.
        let mut matrix = [0; 16];
        matrix[15] = 0x3f80_0000;
        set_column_3780(&mut matrix, 0, directions[0]);
        set_column_3780(&mut matrix, 1, directions[1]);
        set_column_3780(&mut matrix, 2, directions[2]);
        set_column_3780(&mut matrix, 3, center);
        return matrix;
    };
    super::companion::effect_basis_4070(stack, directions[0], aim, center, mxcsr, normalize_cell)
}

#[cfg(test)]
mod tests;
