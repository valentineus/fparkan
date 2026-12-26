//! Vector operations shared by the engine modules.

use crate::X87Stack;

/// Subtract three single-precision components using the live x87 stack.
/// Control.dll +0x5bb0, Effect.dll +0x1ed0, AniMesh.dll +0x12c80 and
/// Terrain.dll +0x12bd0 load and subtract Z, Y, X before storing X, Y, Z.
#[must_use]
pub fn subtract_vector_m32(left: [u32; 3], right: [u32; 3], stack: &mut X87Stack) -> [u32; 3] {
    for i in (0..3).rev() {
        stack.fld_m32(left[i]);
        stack.fsub_m32(right[i]);
    }
    std::array::from_fn(|_| stack.fstp_m32())
}

#[cfg(test)]
mod tests;
