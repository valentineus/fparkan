//! Control.dll camera rotation at the mode selector and manual branch.

use crate::ngi32::fast::{matrix_product_1c540, quaternion_matrix_17d70};
use crate::ngi32::ngi_get_sin_cos;
use crate::X87Stack;

pub mod evaluation;
pub mod points;
pub mod receiver;

/// Control.dll RVA 0x141c0. Build a quaternion from an angle and an axis.
pub(super) fn axis_angle_141c0(angle: u32, axis: [u32; 3], stack: &mut X87Stack) -> [u32; 4] {
    stack.fld_m32(angle);
    stack.fmul_m32(0x3f00_0000);
    let half = stack.fstp_m64();
    let mut sin_cos = [0.0; 2];
    ngi_get_sin_cos(stack, f64::from_bits(half), &mut sin_cos);
    let sine = sin_cos[0].to_bits();
    let mut q = [sin_cos[1].to_bits(), 0, 0, 0];
    for (component, coordinate) in q[1..].iter_mut().zip(axis) {
        stack.fld_m32(sine);
        stack.fmul_m32(coordinate);
        *component = stack.fstp_m32();
    }
    q
}

fn load_product(stack: &mut X87Stack, first: u32, second: u32) {
    stack.fld_m32(first);
    stack.fmul_m32(second);
}

/// Control.dll RVA 0x16980. The four results remain on the x87 stack
/// until all products have been formed, then are stored in w, x, y, z order.
pub(super) fn quaternion_product_16980(
    lhs: [u32; 4],
    rhs: [u32; 4],
    stack: &mut X87Stack,
) -> [u32; 4] {
    load_product(stack, lhs[3], rhs[0]);
    load_product(stack, rhs[2], lhs[1]);
    stack.faddp_st1();
    load_product(stack, rhs[3], lhs[0]);
    stack.faddp_st1();
    load_product(stack, rhs[1], lhs[2]);
    stack.fsubp_st1();

    load_product(stack, rhs[2], lhs[0]);
    load_product(stack, lhs[3], rhs[1]);
    stack.faddp_st1();
    load_product(stack, lhs[2], rhs[0]);
    stack.faddp_st1();
    load_product(stack, rhs[3], lhs[1]);
    stack.fsubp_st1();

    load_product(stack, rhs[3], lhs[2]);
    load_product(stack, rhs[0], lhs[1]);
    stack.faddp_st1();
    load_product(stack, rhs[1], lhs[0]);
    stack.faddp_st1();
    load_product(stack, lhs[3], rhs[2]);
    stack.fsubp_st1();

    load_product(stack, lhs[0], rhs[0]);
    load_product(stack, rhs[1], lhs[1]);
    stack.fsubp_st1();
    load_product(stack, lhs[2], rhs[2]);
    stack.fsubp_st1();
    load_product(stack, rhs[3], lhs[3]);
    stack.fsubp_st1();

    std::array::from_fn(|_| stack.fstp_m32())
}

/// Control.dll RVA 0x2376e, including the manual rotation at 0x23788.
/// Returns the matrix sent to the camera, or None when no publication occurs.
pub fn camera_matrix_2376e(
    mode: u32,
    basis: [u32; 16],
    phase: [u32; 2],
    stack: &mut X87Stack,
    mxcsr: &mut u32,
) -> Option<[u32; 16]> {
    match mode {
        0x100 => return Some(basis),
        0x200 => {}
        _ => return None,
    }

    // The two angles are stored as binary32 before axis-angle construction.
    stack.fld_m32(0x3f00_0000);
    stack.fsub_m32(phase[1]);
    stack.fmul_m32(0x4049_0fdb);
    let pitch = stack.fstp_m32();
    stack.fld_m32(0x3f00_0000);
    stack.fsub_m32(phase[0]);
    stack.fmul_m32(0x40c9_0fdb);
    let yaw = stack.fstp_m32();

    let pitch = axis_angle_141c0(pitch, [0, 0x3f80_0000, 0], stack);
    let zero = axis_angle_141c0(0, [0x3f80_0000, 0, 0], stack);
    let yaw = axis_angle_141c0(yaw, [0, 0, 0x3f80_0000], stack);
    let combined = quaternion_product_16980(yaw, zero, stack);
    let combined = quaternion_product_16980(combined, pitch, stack);

    // The native stack uses separate quaternion, rotation, basis and result
    // slots. The offsets represent 16-byte-aligned addresses for Ngi32.
    let mut memory = [0_u8; 208];
    for (slot, word) in memory[..16].chunks_exact_mut(4).zip(combined) {
        slot.copy_from_slice(&word.to_le_bytes());
    }
    for (slot, word) in memory[80..144].chunks_exact_mut(4).zip(basis) {
        slot.copy_from_slice(&word.to_le_bytes());
    }
    quaternion_matrix_17d70(&mut memory, 0, 16, stack);
    matrix_product_1c540(&mut memory, 144, 80, 16, mxcsr, stack);
    Some(std::array::from_fn(|i| {
        u32::from_le_bytes(memory[144 + i * 4..148 + i * 4].try_into().unwrap())
    }))
}

#[cfg(test)]
mod tests;
