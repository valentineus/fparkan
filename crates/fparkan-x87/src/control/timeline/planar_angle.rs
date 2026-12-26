//! Control.dll angle between two projected directions.

use super::{C0, C3, MINUS_ONE, ONE, ZERO};
use crate::{
    control::camera_motion::{divide_vector_23bc0, scale_vector_13a60},
    crt::ci_acos,
    ngi32::normal::normalize_1d7b0,
    X87Stack,
};

// Control.dll 0x05bb0. Compute Z, Y, X live, then store X, Y, Z.
fn subtract_5bb0(left: [u32; 3], right: [u32; 3], stack: &mut X87Stack) -> [u32; 3] {
    for i in [2, 1, 0] {
        stack.fld_m32(left[i]);
        stack.fsub_m32(right[i]);
    }
    std::array::from_fn(|_| stack.fstp_m32())
}

// Control.dll 0x15fe0. The caller consumes the live result in ST(0).
fn dot_15fe0(left: [u32; 3], right: [u32; 3], stack: &mut X87Stack) {
    stack.fld_m32(left[2]);
    stack.fmul_m32(right[2]);
    stack.fld_m32(left[1]);
    stack.fmul_m32(right[1]);
    stack.faddp_st1();
    stack.fld_m32(left[0]);
    stack.fmul_m32(right[0]);
    stack.faddp_st1();
}

// Keep the three loaded normal components below the squared sum, as in
// Control.dll 0x26e20. Their discarded registers retain their native values.
fn normal_squared(normal: [u32; 3], stack: &mut X87Stack) -> u32 {
    stack.fld_m32(normal[2]);
    stack.fld_m32(normal[1]);
    stack.fld_m32(normal[0]);
    stack.fld_st(0);
    stack.fmul_st0_st1();
    stack.fld_st(2);
    stack.fmul_st0_st3();
    stack.faddp_st1();
    stack.fld_st(3);
    stack.fmul_st0_st4();
    stack.faddp_st1();
    let squared = stack.fstp_m32();
    for _ in 0..3 {
        stack.fstp_st0();
    }
    squared
}

fn projected_direction(
    normal: [u32; 3],
    origin: [u32; 3],
    endpoint: [u32; 3],
    stack: &mut X87Stack,
    mxcsr: &mut u32,
) -> [u32; 3] {
    let squared = normal_squared(normal, stack);
    let displacement = subtract_5bb0(endpoint, origin, stack);
    dot_15fe0(normal, displacement, stack);
    let scalar = stack.fstp_m32();

    let product = scale_vector_13a60(stack, normal, scalar);
    let projection = divide_vector_23bc0(stack, product, squared);
    let projected = subtract_5bb0(endpoint, projection, stack);
    let mut direction = [0; 3];
    for i in 0..3 {
        stack.fld_m32(projected[i]);
        stack.fsub_m32(origin[i]);
        direction[i] = stack.fstp_m32();
    }
    let mut scratch = 0;
    normalize_1d7b0(&mut direction, &mut scratch, &[0; 128], mxcsr);
    direction
}

/// Control.dll RVA 0x26e20. Uses the original SSE 0x1d7b0 normalizer and
/// leaves the signed planar angle live in ST(0).
pub fn planar_angle_26e20(
    normal: [u32; 3],
    origin: [u32; 3],
    from: [u32; 3],
    to: [u32; 3],
    stack: &mut X87Stack,
    mxcsr: &mut u32,
    errno: &mut u32,
) {
    let from = projected_direction(normal, origin, from, stack, mxcsr);
    let to = projected_direction(normal, origin, to, stack, mxcsr);

    // The saved cosine starts with the destination direction as left operand.
    dot_15fe0(to, from, stack);
    let cosine = stack.fstp_m32();

    stack.fld_m32(to[2]);
    stack.fmul_m32(from[1]);
    stack.fld_m32(to[1]);
    stack.fmul_m32(from[2]);
    stack.fsubp_st1();
    stack.fld_m32(from[2]);
    stack.fmul_m32(to[0]);
    stack.fld_m32(to[2]);
    stack.fmul_m32(from[0]);
    stack.fsubp_st1();
    stack.fld_m32(to[1]);
    stack.fmul_m32(from[0]);
    stack.fld_m32(from[1]);
    stack.fmul_m32(to[0]);
    stack.fsubp_st1();
    stack.fxch(2);
    stack.fmul_m32(normal[0]);
    stack.fxch(2);
    stack.fmul_m32(normal[2]);
    stack.faddp_st2();
    stack.fmul_m32(normal[1]);
    stack.faddp_st1();

    stack.fld_m32(MINUS_ONE);
    let low = stack.fcomp_m32(cosine);
    let mut clamped = if low & (C0 | C3) == 0 {
        MINUS_ONE
    } else {
        cosine
    };
    stack.fld_m32(ONE);
    if stack.fcomp_m32(clamped) & C0 != 0 {
        clamped = ONE;
    }
    let negative = stack.fcomp_m32(ZERO) & C0 != 0;
    stack.fld_m32(clamped);
    ci_acos(stack, errno);
    if negative {
        stack.fchs();
    }
}

#[cfg(test)]
mod tests;
