use super::EffectArithmetic;

// Control.dll +0x3d70 initializes this template at +0x41ba8.
const TEMPLATE: [u32; 16] = [
    0,
    0x3f80_0000,
    0,
    0,
    0,
    0,
    0x3f80_0000,
    0,
    0x3f80_0000,
    0,
    0,
    0,
    0,
    0,
    0,
    0x3f80_0000,
];

// Control.dll RVA 0x2800, type 5. The source's fourth word scales the
// template in column order. The first three words are the translation.
pub(super) fn spatial_matrix_2800(position: [u32; 4], fp: &mut EffectArithmetic<'_>) -> [u32; 16] {
    let mut matrix = TEMPLATE;
    for column in 0..3 {
        for index in [column, column + 4, column + 8] {
            fp.stack.fld_m32(matrix[index]);
            fp.stack.fmul_m32(position[3]);
            matrix[index] = fp.stack.fstp_m32();
        }
    }
    matrix[3] = position[0];
    matrix[7] = position[1];
    matrix[11] = position[2];
    matrix
}
