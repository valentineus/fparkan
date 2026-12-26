//! Control.dll turret target adjustment.

use super::{TimelineBinding, TimelineClock, TimelineTrack};
use crate::{
    crt::ci_acos,
    ngi32::normal::{normalize_1d7b0, rsqrt_1d690_stack},
    X87Stack,
};

const ZERO: u32 = 0;
const ONE: u32 = 0x3f80_0000;
const HALF: u32 = 0x3f00_0000;
const QUARTER: u32 = 0x3e80_0000;
const FOUR: u32 = 0x4080_0000;
const C0: u16 = 0x0100;
const C3: u16 = 0x4000;

/// Resolved inputs to Control.dll RVA 0x28200. Floating-point values are
/// binary32 words. The parent and child flags belong to their own bindings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GunAlignmentInput {
    pub parent_target: u32,
    pub parent_flags: u32,
    pub child_binding: TimelineBinding,
    pub span: u32,
    pub displacement: [u32; 3],
    pub tracking: u8,
    pub axis_scale: u32,
    pub coefficient: u32,
    pub velocity: u32,
    pub weight: u32,
}

// Keep s live while the discriminant is formed. Only the A and D stores
// round to binary32, and the D comparison uses the live value.
fn time_squared(
    stack: &mut X87Stack,
    displacement: [u32; 3],
    coefficient: u32,
    velocity: u32,
) -> Option<u32> {
    stack.fld_m32(coefficient);
    stack.fmul_m32(coefficient);
    stack.fmul_m32(QUARTER);

    stack.fld_m32(velocity);
    stack.fmul_m32(velocity);
    stack.fld_m32(coefficient);
    stack.fmul_m32(displacement[2]);
    stack.fsubp_st1();
    let a = stack.fstp_m32();

    for &component in displacement.iter().rev() {
        stack.fld_m32(component);
    }
    stack.fld_m32(a);
    stack.fmul_m32(a);
    stack.fld_st(1);
    x87!(@stack stack; "fmul st(0), st(2)";);
    stack.fld_st(3);
    stack.fmul_st0_st4();
    stack.faddp_st1();
    stack.fld_st(4);
    x87!(@stack stack; "fmul st(0), st(5)";);
    stack.faddp_st1();
    // The original s stays beneath the vector components.
    x87!(@stack stack; "fmul st(0), st(5)";);
    stack.fmul_m32(FOUR);
    stack.fsubp_st1();
    let d = stack.fst_m32();
    stack.fstp_st3();
    stack.fstp_st0();
    stack.fstp_st0();
    let status = stack.fcomp_m32(ZERO);
    if status & (C0 | C3) != 0 {
        stack.fstp_st0();
        return None;
    }

    stack.fdivr_m32(HALF);
    // ST(0) holds 0.5 / s.
    stack.fld_st(0);
    stack.fmul_m32(a);
    let p = stack.fstp_m32();
    stack.fld_m32(d);
    stack.fsqrt();
    stack.fmulp_st(1);
    // Compare the rounded p with the live q.
    stack.fld_m32(p);
    let time = if stack.fcomp_st1() & C0 != 0 {
        stack.fadd_m32(p);
        stack.fstp_m32()
    } else {
        stack.fld_m32(p);
        stack.fsub_st0_st(1);
        let time = stack.fstp_m32();
        stack.fstp_st0();
        time
    };
    stack.fld_m32(time);
    if stack.fcomp_m32(ZERO) & (C0 | C3) != 0 {
        None
    } else {
        Some(time)
    }
}

fn compensate(
    child: &mut TimelineTrack,
    input: &GunAlignmentInput,
    stack: &mut X87Stack,
    mxcsr: &mut u32,
    scratch: &mut u32,
    errno: &mut u32,
) -> u8 {
    stack.fld_m32(input.axis_scale);
    if stack.fcomp_m32(ZERO) & C3 != 0 {
        return 1;
    }
    stack.fld_m32(input.coefficient);
    if stack.fcomp_m32(ZERO) & C3 != 0 || input.tracking == 0 {
        return 1;
    }
    let Some(time) = time_squared(stack, input.displacement, input.coefficient, input.velocity)
    else {
        return 0;
    };

    rsqrt_1d690_stack(stack, time, scratch, mxcsr);
    stack.fld_m32(time);
    stack.fmul_m32(input.coefficient);
    stack.fmul_m32(HALF);
    stack.fld_m32(input.displacement[0]);
    let x = stack.fstp_m32();
    stack.fld_m32(input.displacement[1]);
    let y = stack.fstp_m32();
    stack.fadd_m32(input.displacement[2]);
    let mut adjusted = [0; 3];
    for (i, component) in [x, y].into_iter().enumerate() {
        stack.fld_m32(component);
        x87!(@stack stack; "fdiv st(0), st(2)";);
        adjusted[i] = stack.fstp_m32();
    }
    stack.fdiv_st0_st1();
    adjusted[2] = stack.fstp_m32();
    stack.fstp_st0();

    let mut original = input.displacement;
    let table = [0; 128];
    normalize_1d7b0(&mut adjusted, scratch, &table, mxcsr);
    normalize_1d7b0(&mut original, scratch, &table, mxcsr);

    stack.fld_m32(original[2]);
    stack.fmul_m32(adjusted[2]);
    for i in [1, 0] {
        stack.fld_m32(original[i]);
        stack.fmul_m32(adjusted[i]);
        stack.faddp_st1();
    }
    ci_acos(stack, errno);
    stack.fmul_m32(0x3f54_7ae1);
    stack.fdiv_m32(input.span);
    stack.fmul_m32(input.axis_scale);
    stack.fadd_m32(child.target);
    let target = stack.fstp_m32();
    child.set_target_2b370(target, stack);
    1
}

/// Control.dll RVA 0x28200. The child target is copied and normalized before
/// tracking. A nonzero tracking request also extends the shared deadline,
/// including when the ballistic calculation fails. Returns the native AL.
pub fn gun_alignment_28200(
    clock: &mut TimelineClock,
    child: &mut TimelineTrack,
    input: &GunAlignmentInput,
    stack: &mut X87Stack,
    mxcsr: &mut u32,
    scratch: &mut u32,
    errno: &mut u32,
) -> u8 {
    stack.fld_m32(input.weight);
    if stack.fcomp_m32(ONE) & C0 != 0 {
        stack.fld_m32(ONE);
        stack.fsub_m32(input.weight);
        stack.fmul_m32(input.child_binding.initial);
        stack.fld_m32(input.weight);
        stack.fmul_m32(input.parent_target);
        stack.faddp_st1();
        let target = stack.fstp_m32();
        child.set_target_2b370(target, stack);
        return 0;
    }

    child.set_target_2b370(input.parent_target, stack);
    if input.parent_flags & 2 != 0 {
        for value in [&mut child.current, &mut child.previous, &mut child.target] {
            stack.fld_m32(ONE);
            stack.fsub_m32(*value);
            *value = stack.fstp_m32();
        }
    }

    let result = compensate(child, input, stack, mxcsr, scratch, errno);
    if input.tracking != 0 {
        let row = TimelineTrack {
            binding: 0,
            ..*child
        };
        clock
            .extend_end_22120(&[input.child_binding], &[row], 0, ONE, stack)
            .expect("Control.dll RVA 0x28200: resolved child binding");
    }
    result
}

#[cfg(test)]
mod tests;
