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

/// AniMesh.dll RVA 0x0e3b0. The Z, Y and X products remain live until the stores.
pub(crate) fn scale_vector_m32(stack: &mut X87Stack, vector: [u32; 3], factor: u32) -> [u32; 3] {
    let mut out = [0; 3];
    x87!(@stack stack;
        "fld dword ptr [{factor}]",
        "fmul dword ptr [{v} + 8]",
        "fld dword ptr [{factor}]",
        "fmul dword ptr [{v} + 4]",
        "fld dword ptr [{factor}]",
        "fmul dword ptr [{v}]",
        "fstp dword ptr [{out}]",
        "fstp dword ptr [{out} + 4]",
        "fstp dword ptr [{out} + 8]";
        factor = in(reg) &raw const factor, v = in(reg) vector.as_ptr(),
        out = in(reg) out.as_mut_ptr()
    );
    out
}

/// AniMesh.dll RVA 0x152b0 and Control.dll RVA 0x15fe0. The product remains in ST(0).
pub(crate) fn dot_m32(stack: &mut X87Stack, left: [u32; 3], right: [u32; 3]) {
    stack.fld_m32(left[2]);
    stack.fmul_m32(right[2]);
    stack.fld_m32(left[1]);
    stack.fmul_m32(right[1]);
    stack.faddp_st1();
    stack.fld_m32(left[0]);
    stack.fmul_m32(right[0]);
    stack.faddp_st1();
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
