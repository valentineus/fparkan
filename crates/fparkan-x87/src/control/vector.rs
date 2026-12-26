//! Vector operations shared by Control devices and body physics.

use crate::X87Stack;

// Control.dll RVA 0x3600. The constructor passes all three words through unchanged.
pub(super) const fn vector_3600(x: u32, y: u32, z: u32) -> [u32; 3] {
    [x, y, z]
}

// Control.dll RVA 0x05bb0. All differences are live before the stores.
pub(super) fn subtract_5bb0(left: [u32; 3], right: [u32; 3], stack: &mut X87Stack) -> [u32; 3] {
    for i in (0..3).rev() {
        stack.fld_m32(left[i]);
        stack.fsub_m32(right[i]);
    }
    std::array::from_fn(|_| stack.fstp_m32())
}

// Control.dll RVA 0x13a10. Each component is added and stored in order.
pub(super) fn add_13a10(vector: &mut [u32; 3], addend: [u32; 3], stack: &mut X87Stack) {
    for i in 0..3 {
        stack.fld_m32(addend[i]);
        stack.fadd_m32(vector[i]);
        vector[i] = stack.fstp_m32();
    }
}

// Control.dll RVA 0x13a40. Load all components before writing the result.
pub(super) fn negate_13a40(vector: [u32; 3], stack: &mut X87Stack) -> [u32; 3] {
    for component in vector.into_iter().rev() {
        stack.fld_m32(component);
        stack.fchs();
    }
    std::array::from_fn(|_| stack.fstp_m32())
}

// Control.dll RVA 0x15fb0. Preserve the live Z, Y, X products.
pub(super) fn multiply_15fb0(left: [u32; 3], right: [u32; 3], stack: &mut X87Stack) -> [u32; 3] {
    for i in (0..3).rev() {
        stack.fld_m32(left[i]);
        stack.fmul_m32(right[i]);
    }
    std::array::from_fn(|_| stack.fstp_m32())
}

// Control.dll RVA 0x15fe0 leaves the dot product in ST(0).
pub(super) fn dot_15fe0(left: [u32; 3], right: [u32; 3], stack: &mut X87Stack) {
    stack.fld_m32(left[2]);
    stack.fmul_m32(right[2]);
    stack.fld_m32(left[1]);
    stack.fmul_m32(right[1]);
    stack.faddp_st1();
    stack.fld_m32(left[0]);
    stack.fmul_m32(right[0]);
    stack.faddp_st1();
}
