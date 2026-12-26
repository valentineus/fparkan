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

/// Terrain.dll RVA 0x2910 and AniMesh.dll RVA 0x11530.
/// The oriented area of the projected triangle remains in ST(0).
pub fn projected_cross_m32(a: [u32; 2], b: [u32; 2], point: [u32; 2], stack: &mut X87Stack) {
    stack.fld_m32(point[1]);
    stack.fsub_m32(a[1]);
    stack.fld_m32(b[0]);
    stack.fsub_m32(a[0]);
    stack.fmulp_st(1);
    stack.fld_m32(b[1]);
    stack.fsub_m32(a[1]);
    stack.fld_m32(point[0]);
    stack.fsub_m32(a[0]);
    stack.fmulp_st(1);
    stack.fsubp_st1();
}

#[cfg(test)]
mod tests;
