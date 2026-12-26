//! Placement matrix used by the mission loader.

use crate::X87Stack;

/// MisLoad.dll RVA 0x1d80. The caller supplies separate position, orientation
/// and output storage. The three trigonometric results spilled to memory are
/// rounded at the native stores. Other intermediates remain on the x87 stack.
pub fn placement_matrix_01d80(
    stack: &mut X87Stack,
    position: [u32; 3],
    orientation: [u32; 3],
) -> [u32; 16] {
    let mut matrix = [0; 16];
    stack.fld_m32(orientation[0]);
    stack.fcos();
    stack.fld_m32(orientation[0]);
    stack.fsin();
    stack.fld_m32(orientation[1]);
    stack.fcos();
    let cos_y = stack.fstp_m32();
    stack.fld_m32(orientation[1]);
    stack.fsin();
    stack.fld_m32(orientation[2]);
    stack.fcos();
    let cos_z = stack.fstp_m32();
    stack.fld_m32(orientation[2]);
    stack.fsin();
    let sin_z = stack.fstp_m32();

    stack.fld_m32(cos_z);
    stack.fmul_m32(cos_y);
    matrix[0] = stack.fstp_m32();
    stack.fld_m32(sin_z);
    stack.fmul_m32(cos_y);
    matrix[4] = stack.fstp_m32();
    stack.fld_st(0);
    stack.fchs();
    matrix[8] = stack.fstp_m32();

    stack.fld_m32(cos_z);
    stack.fmul_st0_st1();
    let cos_z_sin_y = stack.fst_m32();
    stack.fmul_st0_st2();
    stack.fld_m32(sin_z);
    stack.fmul_st0_st4();
    stack.fsubp_st1();
    matrix[1] = stack.fstp_m32();

    stack.fmul_m32(sin_z);
    stack.fld_st(0);
    stack.fmul_st0_st2();
    stack.fld_m32(cos_z);
    stack.fmul_st0_st4();
    stack.faddp_st1();
    matrix[5] = stack.fstp_m32();
    stack.fld_m32(cos_y);
    stack.fmul_st0_st2();
    matrix[9] = stack.fstp_m32();

    stack.fld_m32(cos_z_sin_y);
    stack.fmul_st0_st3();
    stack.fld_m32(sin_z);
    stack.fmul_st0_st3();
    stack.faddp_st1();
    matrix[2] = stack.fstp_m32();
    stack.fmul_st0_st2();
    stack.fld_m32(cos_z);
    stack.fmul_st0_st2();
    stack.fsubp_st1();
    matrix[6] = stack.fstp_m32();
    stack.fstp_st0();
    stack.fld_m32(cos_y);
    stack.fmul_st0_st1();
    matrix[10] = stack.fstp_m32();
    stack.fstp_st0();

    [matrix[3], matrix[7], matrix[11]] = position;
    matrix[15] = 0x3f80_0000;
    matrix
}

#[cfg(test)]
mod tests;
