//! Matrix-column transfer used by the Control and scene modules.

use crate::X87Stack;

/// Control.dll RVA 0xd500, AniMesh.dll RVA 0xb600, Terrain.dll RVA 0x19650,
/// and Effect.dll RVA 0x31b0. The three loads precede all three stores.
///
/// # Panics
/// Panics when `column` is outside the four-column matrix.
pub fn matrix_column_d500(stack: &mut X87Stack, matrix: &[u32; 16], column: usize) -> [u32; 3] {
    assert!(column < 4, "Control.dll RVA 0xd500: invalid matrix column");
    stack.fld_m32(matrix[8 + column]);
    stack.fld_m32(matrix[4 + column]);
    stack.fld_m32(matrix[column]);
    [stack.fstp_m32(), stack.fstp_m32(), stack.fstp_m32()]
}

#[cfg(test)]
mod tests;
