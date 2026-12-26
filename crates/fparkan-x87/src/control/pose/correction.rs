//! Physical position correction before publishing the owner transform.

use crate::X87Stack;

/// The owner fields accessed by Control.dll RVA 0x15d60.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PoseCorrectionState {
    pub accumulator: u32,         // owner +0x260
    pub saved_fallback: [u32; 3], // owner +0x348
    pub prior: [u32; 16],         // owner +0x2a4
    pub current: [u32; 16],       // owner +0x264
    pub published: [u32; 16],     // owner +0x2e4
}

/// Binary32 words and low gate bytes supplied to Control.dll RVA 0x15d60.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct PoseCorrectionInput {
    pub requested: [u32; 3],
    pub fallback: [u32; 3],
    pub dt: u32,
    pub gate_a: u8,
    pub gate_b: u8,
    pub normal: [u32; 3],
}

/// Control.dll RVA 0x15d60. Query the coefficient only when both gates are
/// set, then correct the three matrices and publish the last one with selector 2.
pub fn correct_owner_pose_15d60(
    state: &mut PoseCorrectionState,
    stack: &mut X87Stack,
    input: PoseCorrectionInput,
    query_coefficient: impl FnOnce(&mut X87Stack) -> u32,
    publish: impl FnOnce(&[u32; 16], &mut X87Stack),
) {
    let candidate = if input.gate_a != 0 && input.gate_b != 0 {
        let coefficient = query_coefficient(stack);
        stack.fld_m32(input.dt);
        stack.fmul_m32(coefficient);
        stack.fld_st(0);
        stack.fmul_m32(0x3f00_0000);
        stack.fsubr_m32(state.accumulator);
        stack.fmul_m32(input.dt);

        let mut candidate = [0; 3];
        for (component, normal) in candidate.iter_mut().zip(input.normal) {
            stack.fld_m32(normal);
            stack.fmul_st0_st1();
            *component = stack.fstp_m32();
        }
        stack.fstp_st0();
        stack.fld_m32(state.accumulator);
        stack.fsub_st0_st(1);
        state.accumulator = stack.fstp_m32();
        stack.fstp_st0();

        // The supplied vector is summed Y, Z, X. The candidate is summed Z, Y, X.
        stack.fld_m32(input.normal[1]);
        stack.fmul_m32(input.requested[1]);
        stack.fld_m32(input.normal[2]);
        stack.fmul_m32(input.requested[2]);
        stack.faddp_st1();
        stack.fld_m32(input.normal[0]);
        stack.fmul_m32(input.requested[0]);
        stack.faddp_st1();
        stack.fld_m32(input.normal[2]);
        stack.fmul_m32(candidate[2]);
        for i in [1, 0] {
            stack.fld_m32(input.normal[i]);
            stack.fmul_m32(candidate[i]);
            stack.faddp_st1();
        }
        let comparison = stack.fcomp_st1();
        stack.fstp_st0();
        (comparison & 0x0100 == 0).then_some(candidate)
    } else {
        None
    };

    let delta = if let Some(candidate) = candidate {
        candidate
    } else {
        state.accumulator = 0;
        state.saved_fallback = input.fallback;
        input.requested
    };
    for matrix in [&mut state.prior, &mut state.current, &mut state.published] {
        for (index, component) in [3, 7, 11].into_iter().zip(delta) {
            stack.fld_m32(component);
            stack.fadd_m32(matrix[index]);
            matrix[index] = stack.fstp_m32();
        }
    }
    publish(&state.published, stack);
}

#[cfg(test)]
mod tests;
