//! Control.dll body velocity update.

use crate::{
    control::{
        camera_motion::scale_vector_13a60,
        vector::{add_13a10, dot_15fe0, multiply_15fb0, subtract_5bb0},
    },
    ngi32::{fast::rotate_1ca00, point::transform_240a0},
    X87Stack,
};

const ZERO: u32 = 0;
const ONE: u32 = 0x3f80_0000;
const NEG_ONE: u32 = 0xbf80_0000;
const C0: u16 = 0x0100;
const C3: u16 = 0x4000;

// The receiver occupies 80 bytes. The distinct XYZ destination follows it.
#[repr(align(16))]
struct DirectionFrame([u8; 92]);

/// Control.dll RVA 0x16000. The first word is the aligned matrix address,
/// represented as an offset within this receiver. Even an aligned receiver
/// skips the first sixteen bytes.
fn copy_matrix_16000<'a>(frame: &'a mut [u8; 92], matrix: &[u32; 16]) -> &'a mut [u8; 92] {
    let offset = 16 - (frame.as_ptr() as usize & 15);
    debug_assert!(offset.is_multiple_of(4));
    frame[..4].copy_from_slice(&(offset as u32).to_le_bytes());
    for (slot, word) in frame[offset..offset + 64].chunks_exact_mut(4).zip(*matrix) {
        slot.copy_from_slice(&word.to_le_bytes());
    }
    frame
}

/// Control.dll RVA 0x16020. Copy XYZ, then invoke the matrix's direction
/// transform. The native callers use separate input and output vectors.
fn transform_direction_16020(
    frame: &mut [u8; 92],
    mut vector: [u32; 3],
    stack: &mut X87Stack,
) -> [u32; 3] {
    for (slot, word) in frame[80..].chunks_exact_mut(4).zip(vector) {
        slot.copy_from_slice(&word.to_le_bytes());
    }
    let offset = u32::from_le_bytes(frame[..4].try_into().unwrap());
    transform_240a0(frame, offset, 80, stack);
    for (word, slot) in vector.iter_mut().zip(frame[80..].chunks_exact(4)) {
        *word = u32::from_le_bytes(slot.try_into().unwrap());
    }
    vector
}

// The same aligned copy and vector call are inlined in Control.dll at
// 0x1471d and 0x1599d. The matrix and vector there are also disjoint.
pub(in crate::control) fn transform_direction(
    matrix: &[u32; 16],
    vector: [u32; 3],
    stack: &mut X87Stack,
) -> [u32; 3] {
    let mut frame = DirectionFrame([0; 92]);
    transform_direction_16020(copy_matrix_16000(&mut frame.0, matrix), vector, stack)
}

/// Fields read or written by Control.dll RVA 0x153c0. Words retain their
/// binary32 representation. Only velocity and velocity_delta are written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodyVelocityState {
    pub requested: [u32; 3],      // this +0x08
    pub velocity: [u32; 3],       // this +0x14
    pub velocity_delta: [u32; 3], // this +0x170, temporarily holds old velocity
    pub current: [u32; 16],       // this +0xb0
    pub prior: [u32; 16],         // this +0xf0
    pub slope: [u32; 3],          // this +0x194
    pub skip_velocity_ramp: u8,   // this +0x1a8
    pub slope_enabled: u8,        // this +0x1aa
    pub scene_enabled: u8,        // [this +0x04] +0x618
}

/// The mode-3 provider at owner +0x44, vtable +0x10. An unavailable provider
/// leaves earlier writes and floating-point effects intact.
pub trait BodyVelocityHost {
    type Error;

    fn scalar(
        &mut self,
        state: &BodyVelocityState,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
    ) -> Result<u32, Self::Error>;
}

// Control.dll RVA 0x16750. The signs remain on the x87 stack until all
// three comparisons have completed.
fn signs_16750(vector: [u32; 3], stack: &mut X87Stack) -> [u32; 3] {
    for word in vector.into_iter().rev() {
        stack.fld_m32(word);
        if stack.fcomp_m32(ZERO) & C3 != 0 {
            stack.fld_m32(ZERO);
        } else {
            stack.fld_m32(word);
            let status = stack.fcomp_m32(ZERO);
            stack.fld_m32(if status & (C0 | C3) == 0 {
                ONE
            } else {
                NEG_ONE
            });
        }
    }
    std::array::from_fn(|_| stack.fstp_m32())
}

// Control.dll RVA 0x16810. Preserve the comparisons and conditional loads
// for each axis, including unordered values and signed zero.
pub(super) fn clamp_symmetric_16810(vector: &mut [u32; 3], limits: [u32; 3], stack: &mut X87Stack) {
    for i in 0..3 {
        stack.fld_m32(vector[i]);
        let negative = stack.fcomp_m32(ZERO) & C0 != 0;
        stack.fld_m32(vector[i]);
        if negative {
            stack.fchs();
        }
        if stack.fcomp_m32(limits[i]) & (C0 | C3) == 0 {
            stack.fld_m32(vector[i]);
            let negative = stack.fcomp_m32(ZERO) & C0 != 0;
            stack.fld_m32(limits[i]);
            if negative {
                stack.fchs();
            }
            vector[i] = stack.fstp_m32();
        }
    }
}

// Control.dll RVA 0x168b0. A raw target word is copied only after the
// directional comparisons select it.
fn clamp_overshoot_168b0(
    vector: &mut [u32; 3],
    target: [u32; 3],
    direction: [u32; 3],
    stack: &mut X87Stack,
) {
    for i in 0..3 {
        let mut replace = false;
        stack.fld_m32(direction[i]);
        if stack.fcomp_m32(ZERO) & C0 != 0 {
            stack.fld_m32(vector[i]);
            replace = stack.fcomp_m32(target[i]) & C0 != 0;
        }
        if !replace {
            stack.fld_m32(direction[i]);
            if stack.fcomp_m32(ZERO) & (C0 | C3) == 0 {
                stack.fld_m32(vector[i]);
                replace = stack.fcomp_m32(target[i]) & (C0 | C3) == 0;
            }
        }
        if replace {
            vector[i] = target[i];
        }
    }
}

// Control.dll RVA 0x14540. Rotate a copied vector with the prior matrix.
fn rotate_prior_14540(matrix: &[u32; 16], vector: [u32; 3], mxcsr: &mut u32) -> [u32; 3] {
    rotate_vector_1ca00(matrix, vector, mxcsr)
}

// Ngi32.dll RVA 0x1ca00. The fourth SIMD lane participates in the operation
// even though only the first three words are stored to the vector.
pub(super) fn rotate_vector_1ca00(
    matrix: &[u32; 16],
    mut vector: [u32; 3],
    mxcsr: &mut u32,
) -> [u32; 3] {
    let mut memory = [0_u8; 80];
    for (slot, value) in memory[..64].chunks_exact_mut(4).zip(*matrix) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
    for (slot, value) in memory[64..76].chunks_exact_mut(4).zip(vector) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
    rotate_1ca00(&mut memory, 0, 64, mxcsr);
    for (value, slot) in vector.iter_mut().zip(memory[64..76].chunks_exact(4)) {
        *value = u32::from_le_bytes(slot.try_into().unwrap());
    }
    vector
}

fn ramp_requested(
    state: &mut BodyVelocityState,
    profile: &[u32; 27],
    dt: u32,
    stack: &mut X87Stack,
) {
    let mut target = [0; 3];
    for i in (0..3).rev() {
        stack.fld_m32(state.requested[i]);
        stack.fmul_m32(profile[6 + i]);
        target[i] = stack.fstp_m32();
    }
    let mut difference = [0; 3];
    for i in (0..3).rev() {
        stack.fld_m32(target[i]);
        stack.fsub_m32(state.velocity[i]);
        difference[i] = stack.fstp_m32();
    }
    // The first sign calculation stores the constants directly in memory.
    let mut signs = [0; 3];
    for i in (0..3).rev() {
        stack.fld_m32(difference[i]);
        if stack.fcomp_m32(ZERO) & C3 == 0 {
            stack.fld_m32(difference[i]);
            signs[i] = if stack.fcomp_m32(ZERO) & (C0 | C3) == 0 {
                ONE
            } else {
                NEG_ONE
            };
        }
    }
    let mut acceleration = [0; 3];
    for i in (0..3).rev() {
        stack.fld_m32(signs[i]);
        stack.fmul_m32(profile[i]);
        acceleration[i] = stack.fstp_m32();
    }
    let mut step = [0; 3];
    for i in (0..3).rev() {
        stack.fld_m32(acceleration[i]);
        stack.fmul_m32(dt);
        step[i] = stack.fstp_m32();
    }
    add_13a10(&mut state.velocity, step, stack);
    clamp_overshoot_168b0(&mut state.velocity, target, signs, stack);
}

// Compute W cross slope, with W initialized by Control.dll 0x16730.
fn slope_cross_w(slope: [u32; 3], stack: &mut X87Stack) -> [u32; 3] {
    let w = [ZERO, ZERO, ONE];
    let mut result = [0; 3];
    for (i, (a, b)) in [(1, 2), (2, 0), (0, 1)].into_iter().enumerate() {
        stack.fld_m32(w[a]);
        stack.fmul_m32(slope[b]);
        stack.fld_m32(w[b]);
        stack.fmul_m32(slope[a]);
        stack.fsubp_st1();
        result[i] = stack.fstp_m32();
    }
    result
}

// The three cross products remain extended until the native dot product.
fn slope_cross_dot(velocity: [u32; 3], slope_cross: [u32; 3], stack: &mut X87Stack) -> u16 {
    let w = [ZERO, ZERO, ONE];
    for (a, b) in [(1, 2), (2, 0), (0, 1)] {
        stack.fld_m32(velocity[a]);
        stack.fmul_m32(w[b]);
        stack.fld_m32(velocity[b]);
        stack.fmul_m32(w[a]);
        stack.fsubp_st1();
    }
    stack.fxch(2);
    stack.fmul_m32(slope_cross[0]);
    stack.fxch(2);
    stack.fmul_m32(slope_cross[2]);
    stack.faddp_st2();
    stack.fmul_m32(slope_cross[1]);
    stack.faddp_st1();
    stack.fcomp_m32(ZERO)
}

fn slope_ramp(state: &mut BodyVelocityState, profile: &[u32; 27], dt: u32, stack: &mut X87Stack) {
    let slope_cross = slope_cross_w(state.slope, stack);
    let rotated = transform_direction(&state.current, state.velocity, stack);
    if slope_cross_dot(rotated, slope_cross, stack) & C0 != 0 {
        return;
    }

    stack.fld_m32(profile[23]);
    stack.fcos();
    let cosine = stack.fstp_m32();
    dot_15fe0([ZERO, ZERO, ONE], state.slope, stack);
    if stack.fcom_m32(cosine) & (C0 | C3) != 0 {
        stack.fstp_st0();
        stack.fld_m32(ZERO);
    } else {
        stack.fsub_m32(cosine);
        stack.fld_m32(ONE);
        stack.fsub_m32(cosine);
        stack.fdivp_st1();
    }
    stack.fadd_st0_st(0);
    let mut ramp = stack.fst_m32();
    if stack.fcomp_m32(ONE) & (C0 | C3) == 0 {
        ramp = ONE;
    }
    let scaled = scale_vector_13a60(stack, state.velocity, ramp);
    let difference = subtract_5bb0(scaled, state.velocity, stack);
    let signs = signs_16750(difference, stack);
    let signed = multiply_15fb0([profile[0], profile[1], profile[2]], signs, stack);
    let acceleration = scale_vector_13a60(stack, signed, 0x3fc0_0000);
    let step = scale_vector_13a60(stack, acceleration, dt);
    add_13a10(&mut state.velocity, step, stack);
    clamp_overshoot_168b0(&mut state.velocity, scaled, acceleration, stack);
}

/// Control.dll RVA 0x153c0. The first native stack argument is never read.
/// `dt` is the raw second argument and `bypass` is the low byte of the third.
pub fn update_body_velocity_153c0<H: BodyVelocityHost>(
    state: &mut BodyVelocityState,
    profile: &[u32; 27],
    dt: u32,
    bypass: u8,
    stack: &mut X87Stack,
    mxcsr: &mut u32,
    host: &mut H,
) -> Result<(), H::Error> {
    state.velocity_delta = state.velocity;
    if state.skip_velocity_ramp == 0 {
        ramp_requested(state, profile, dt, stack);
    }
    if state.skip_velocity_ramp == 0 && bypass == 0 && state.slope_enabled != 0 && profile[21] == 2
    {
        slope_ramp(state, profile, dt, stack);
    }
    if profile[21] == 3 {
        let scalar = host.scalar(state, stack, mxcsr)?;
        stack.fld_m32(scalar);
        stack.fchs();
        let negative = stack.fstp_m32();
        let rotated = rotate_prior_14540(&state.prior, [ZERO, ZERO, negative], mxcsr);
        let step = scale_vector_13a60(stack, rotated, dt);
        add_13a10(&mut state.velocity, step, stack);
    }
    if bypass == 0 && (state.skip_velocity_ramp == 0 || state.scene_enabled == 0) {
        clamp_symmetric_16810(
            &mut state.velocity,
            [profile[6], profile[7], profile[8]],
            stack,
        );
    }
    state.velocity_delta = subtract_5bb0(state.velocity, state.velocity_delta, stack);
    Ok(())
}

#[cfg(test)]
mod tests;
