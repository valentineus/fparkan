//! Control.dll body rotation and auxiliary orientation update.

use crate::{
    control::{
        camera::{axis_angle_141c0, quaternion_product_16980},
        camera_motion::scale_vector_13a60,
        vector::vector_3600,
    },
    crt::floor::floor_583b3,
    ngi32::{
        fast::{matrix_product_1c540, quaternion_matrix_17d70},
        ngi_get_sin_cos,
    },
    X87Stack,
};

const ZERO: u32 = 0;
const HALF: u32 = 0x3f00_0000;
const ONE: u32 = 0x3f80_0000;
const NEG_ONE: u32 = 0xbf80_0000;
const TURN: u32 = 0x40c9_0fdb;
const INVERSE_TURN: u32 = 0x3e22_f983;
const POSITIVE_YAW_LIMIT: u32 = 0x3f33_3333;
const NEGATIVE_YAW_LIMIT: u32 = 0xbf33_3333;
const C0: u16 = 0x0100;
const C3: u16 = 0x4000;

/// Fields accessed by Control.dll RVA 0x14780. Offsets refer to owner + 0x1b4.
/// All floating-point fields retain their binary32 representation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodyRotationState {
    pub requested: [u32; 3],          // +0x08
    pub velocity: [u32; 3],           // +0x14
    pub angular_input: [u32; 3],      // +0x20
    pub phase: [u32; 3],              // +0x2c
    pub yaw_phase: u32,               // +0x38
    pub yaw_step: u32,                // +0x3c
    pub target_angles: [u32; 3],      // +0x40
    pub rotation: [u32; 4],           // +0x58
    pub terrain_angles: [u32; 3],     // +0x68
    pub previous_auxiliary: [u32; 4], // +0x80
    pub auxiliary: [u32; 4],          // +0x90
    pub auxiliary_angles: [u32; 3],   // +0xa0
    pub current: [u32; 16],           // +0xb0
    pub prior: [u32; 16],             // +0xf0
    pub velocity_delta: [u32; 3],     // +0x170
    pub angle_cache: [u32; 3],        // +0x17c
    pub angle_delta: [u32; 3],        // +0x188
    pub device_group_20_ratio: u32,   // +0x1a0
    pub device_group_40_ratio: u32,   // +0x1a4
    pub use_velocity_scale: u8,       // +0x1a8
    pub phase_drive: u8,              // +0x1a9
}

/// The two words read from the owner's command block at +0x100.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodyRotationCommands {
    pub flags: u32,     // +0x04
    pub selectors: u32, // +0x08
}

fn multiply(left: u32, right: u32, stack: &mut X87Stack) -> u32 {
    stack.fld_m32(left);
    stack.fmul_m32(right);
    stack.fstp_m32()
}

fn add(left: u32, right: u32, stack: &mut X87Stack) -> u32 {
    stack.fld_m32(left);
    stack.fadd_m32(right);
    stack.fstp_m32()
}

fn subtract(left: u32, right: u32, stack: &mut X87Stack) -> u32 {
    stack.fld_m32(left);
    stack.fsub_m32(right);
    stack.fstp_m32()
}

fn yaw_phase_input(state: &mut BodyRotationState, limit: u32, stack: &mut X87Stack) {
    stack.fld_m32(state.yaw_phase);
    stack.fsub_m32(HALF);
    stack.fmul_m32(TURN);
    stack.fdiv_m32(limit);
    stack.fchs();
    let proposed = stack.fstp_m32();
    stack.fld_m32(NEGATIVE_YAW_LIMIT);
    let lower = if stack.fcomp_m32(proposed) & (C0 | C3) == 0 {
        NEGATIVE_YAW_LIMIT
    } else {
        proposed
    };
    stack.fld_m32(POSITIVE_YAW_LIMIT);
    state.angular_input[2] = if stack.fcomp_m32(lower) & C0 != 0 {
        POSITIVE_YAW_LIMIT
    } else {
        lower
    };
}

// The lower and upper comparisons use FCOMP, including unordered operands.
fn limit_unit(mut vector: [u32; 3], stack: &mut X87Stack) -> [u32; 3] {
    for _ in 0..3 {
        stack.fld_m32(NEG_ONE);
        stack.fst_m32();
    }
    for i in (0..3).rev() {
        if stack.fcomp_m32(vector[i]) & (C0 | C3) == 0 {
            vector[i] = NEG_ONE;
        }
    }
    for i in (0..3).rev() {
        stack.fld_m32(ONE);
        if stack.fcomp_m32(vector[i]) & C0 != 0 {
            vector[i] = ONE;
        }
    }
    vector
}

// The positive branch in 0x14c5a copies raw bits. The auxiliary clamp at
// 0x15242 instead reloads the limit through x87, like 0x16810.
fn limit_symmetric(value: &mut u32, limit: u32, stack: &mut X87Stack) {
    stack.fld_m32(*value);
    let negative = stack.fcomp_m32(ZERO) & C0 != 0;
    stack.fld_m32(*value);
    if negative {
        stack.fchs();
    }
    if stack.fcomp_m32(limit) & (C0 | C3) == 0 {
        stack.fld_m32(*value);
        let negative = stack.fcomp_m32(ZERO) & C0 != 0;
        if negative {
            stack.fld_m32(limit);
            stack.fchs();
            *value = stack.fstp_m32();
        } else {
            *value = limit;
        }
    }
}

fn phase_rotation(
    state: &mut BodyRotationState,
    limits: [u32; 3],
    stack: &mut X87Stack,
    errno: &mut u32,
) {
    stack.fld_m32(state.phase[0]);
    stack.fsub_m32(HALF);
    let y = subtract(state.phase[1], HALF, stack);
    let z = subtract(state.phase[2], HALF, stack);
    stack.fmul_m32(TURN);
    let mut raw = [0; 3];
    raw[1] = multiply(y, TURN, stack);
    raw[2] = multiply(z, TURN, stack);
    stack.fchs();
    let mut normalized = [0; 3];
    stack.fld_m32(raw[1]);
    stack.fchs();
    let ny = stack.fstp_m32();
    stack.fld_m32(raw[2]);
    stack.fchs();
    let nz = stack.fstp_m32();
    stack.fdiv_m32(limits[0]);
    normalized[0] = stack.fstp_m32();
    for (i, value) in [(1, ny), (2, nz)] {
        stack.fld_m32(value);
        stack.fdiv_m32(limits[i]);
        normalized[i] = stack.fstp_m32();
    }
    let normalized = limit_unit(normalized, stack);
    let mut applied = [0; 3];
    let mut step = [0; 3];
    for i in (0..3).rev() {
        applied[i] = multiply(limits[i], normalized[i], stack);
    }
    for i in (0..3).rev() {
        step[i] = multiply(applied[i], INVERSE_TURN, stack);
    }
    for (phase, step) in state.phase.iter_mut().zip(step) {
        *phase = add(step, *phase, stack);
    }
    let mut floors = [0; 3];
    for i in (0..3).rev() {
        stack.fld_m32(state.phase[i]);
        let bits = stack.fstp_m64();
        floor_583b3(stack, errno, bits);
        floors[i] = stack.fstp_m32();
    }
    for (i, floor) in floors.into_iter().enumerate() {
        state.phase[i] = subtract(state.phase[i], floor, stack);
    }
    // The normalized direction is the angular command before scaling.
    state.angular_input = normalized;
}

fn yaw_phase_rotation(
    state: &mut BodyRotationState,
    factor: u32,
    limit: u32,
    stack: &mut X87Stack,
    errno: &mut u32,
) {
    stack.fld_m32(factor);
    stack.fadd_m32(state.angular_input[2]);
    stack.fmul_m32(INVERSE_TURN);
    stack.fmul_m32(limit);
    stack.fadd_m32(state.yaw_phase);
    state.yaw_phase = stack.fst_m32();
    let bits = stack.fstp_m64();
    floor_583b3(stack, errno, bits);
    // FSUBR uses the rounded binary32 phase stored above.
    stack.fsubr_m32(state.yaw_phase);
    state.yaw_phase = stack.fstp_m32();
    stack.fld_m32(factor);
    stack.fadd_m32(state.angular_input[2]);
    stack.fmul_m32(INVERSE_TURN);
    stack.fmul_m32(limit);
    state.yaw_step = stack.fstp_m32();
}

fn rotation_matrix(
    state: &mut BodyRotationState,
    aligned: bool,
    stack: &mut X87Stack,
    mxcsr: &mut u32,
) {
    let mut bytes = [0_u8; 212];
    const MATRIX: usize = 16;
    const PRIOR: usize = 80;
    for (slot, word) in bytes[..MATRIX].chunks_exact_mut(4).zip(state.rotation) {
        slot.copy_from_slice(&word.to_le_bytes());
    }
    quaternion_matrix_17d70(&mut bytes, 0, MATRIX as u32, stack);
    for (slot, word) in bytes[PRIOR..PRIOR + 64]
        .chunks_exact_mut(4)
        .zip(state.prior)
    {
        slot.copy_from_slice(&word.to_le_bytes());
    }
    // Preserve the alignment decision made for all three native pointers.
    let dst = if aligned { 144 } else { 148 };
    matrix_product_1c540(
        &mut bytes,
        dst as u32,
        PRIOR as u32,
        MATRIX as u32,
        mxcsr,
        stack,
    );
    for (word, slot) in state
        .current
        .iter_mut()
        .zip(bytes[dst..dst + 64].chunks_exact(4))
    {
        *word = u32::from_le_bytes(slot.try_into().unwrap());
    }
}

fn auxiliary_angles(
    state: &mut BodyRotationState,
    relative: [u32; 3],
    selectors: u32,
    base: &[u32; 27],
    active: &[u32; 27],
    dt: u32,
    stack: &mut X87Stack,
) {
    let mut target = [0; 3];
    for (i, selector) in selectors.to_le_bytes()[..3].iter().copied().enumerate() {
        let code = selector & 0x7f;
        let value = match code {
            1..=3 => {
                let j = usize::from(code - 1);
                stack.fld_m32(dt);
                stack.fmul_m32(base[9 + j]);
                stack.fdivr_m32(relative[j]);
                stack.fstp_m32()
            }
            4..=6 => {
                let j = usize::from(code - 4);
                stack.fld_m32(state.velocity[j]);
                stack.fdiv_m32(base[6 + j]);
                stack.fstp_m32()
            }
            8..=10 => {
                let j = usize::from(code - 8);
                stack.fld_m32(state.velocity_delta[j]);
                stack.fdiv_m32(base[j]);
                stack.fstp_m32()
            }
            _ => {
                state.auxiliary_angles[i] = ZERO;
                ZERO
            }
        };
        stack.fld_m32(active[15 + i]);
        stack.fmul_m32(value);
        if selector & 0x80 != 0 {
            stack.fchs();
        }
        target[i] = stack.fstp_m32();
    }
    let mut cap = [0; 3];
    let mut diff = [0; 3];
    for i in 0..3 {
        cap[i] = multiply(dt, active[9 + i], stack);
    }
    for i in (0..3).rev() {
        diff[i] = subtract(target[i], state.auxiliary_angles[i], stack);
    }
    for i in 0..3 {
        stack.fld_m32(diff[i]);
        let negative = stack.fcomp_m32(ZERO) & C0 != 0;
        stack.fld_m32(diff[i]);
        if negative {
            stack.fchs();
        }
        if stack.fcomp_m32(cap[i]) & (C0 | C3) != 0 {
            state.auxiliary_angles[i] = target[i];
        } else {
            stack.fld_m32(diff[i]);
            let sign = if stack.fcomp_m32(ZERO) & C3 != 0 {
                ZERO
            } else {
                stack.fld_m32(diff[i]);
                if stack.fcomp_m32(ZERO) & (C0 | C3) == 0 {
                    ONE
                } else {
                    NEG_ONE
                }
            };
            stack.fld_m32(sign);
            if i == 0 {
                stack.fmul_m32(cap[i]);
                stack.fadd_m32(state.auxiliary_angles[i]);
                state.auxiliary_angles[i] = stack.fstp_m32();
            } else {
                stack.fld_m32(cap[i]);
                stack.fmul_st0_st1();
                stack.fadd_m32(state.auxiliary_angles[i]);
                state.auxiliary_angles[i] = stack.fstp_m32();
                stack.fstp_st0();
            }
        }
    }
    super::velocity::clamp_symmetric_16810(
        &mut state.auxiliary_angles,
        [active[15], active[16], active[17]],
        stack,
    );
}

/// Control.dll RVA 0x14780. `matrix_aligned` describes the three pointers
/// passed to Ngi32.dll RVA 0x1c540. `errno` is the Control CRT cell.
pub fn update_body_rotation_14780(
    state: &mut BodyRotationState,
    commands: BodyRotationCommands,
    base: &[u32; 27],
    active: &[u32; 27],
    dt: u32,
    bypass: u8,
    owner_phase_enabled: u8,
    matrix_aligned: bool,
    stack: &mut X87Stack,
    mxcsr: &mut u32,
    errno: &mut u32,
) {
    stack.fld_m32(state.device_group_40_ratio);
    stack.fsub_m32(state.device_group_20_ratio);
    let mut factor = stack.fst_m32();
    if stack.fcomp_m32(ZERO) & C3 == 0 {
        if state.use_velocity_scale != 0 {
            stack.fld_m32(state.velocity[1]);
            stack.fdiv_m32(base[7]);
            stack.fmul_m32(factor);
        } else {
            stack.fld_m32(factor);
            stack.fmul_m32(state.requested[1]);
        }
        factor = stack.fstp_m32();
    }
    let mut limits = [0; 3];
    for i in 0..3 {
        limits[i] = multiply(dt, active[9 + i], stack);
    }
    if state.phase_drive != 0 {
        phase_rotation(state, limits, stack, errno);
    } else {
        state.phase = [HALF; 3];
        if owner_phase_enabled != 0 {
            yaw_phase_input(state, limits[2], stack);
        }
    }
    if commands.flags & 0x50 != 0 {
        state.angular_input[0] = ZERO;
    }
    if commands.flags & 0xa0 != 0 {
        state.angular_input[1] = ZERO;
    }
    let mut terrain = [0; 3];
    for i in (0..3).rev() {
        terrain[i] = multiply(state.terrain_angles[i], active[12 + i], stack);
    }
    let mut input = state.angular_input;
    input[2] = add(factor, input[2], stack);
    let mut relative = [0; 3];
    for i in (0..3).rev() {
        relative[i] = multiply(input[i], limits[i], stack);
    }
    for i in (0..3).rev() {
        relative[i] = add(terrain[i], relative[i], stack);
    }
    if state.phase_drive == 0 && owner_phase_enabled != 0 {
        yaw_phase_rotation(state, factor, limits[2], stack, errno);
    }
    if bypass == 0 && state.use_velocity_scale == 0 {
        for i in 0..3 {
            limit_symmetric(&mut relative[i], limits[i], stack);
        }
    }
    for i in (0..3).rev() {
        state.angle_delta[i] = subtract(state.target_angles[i], state.angle_cache[i], stack);
    }
    state.angle_cache = state.target_angles;
    let mut quaternion_angles = [0; 3];
    for i in (0..3).rev() {
        quaternion_angles[i] = add(relative[i], state.angle_delta[i], stack);
    }
    let y = axis_angle_141c0(quaternion_angles[1], vector_3600(ZERO, ONE, ZERO), stack);
    let x = axis_angle_141c0(quaternion_angles[0], vector_3600(ONE, ZERO, ZERO), stack);
    let z = axis_angle_141c0(quaternion_angles[2], vector_3600(ZERO, ZERO, ONE), stack);
    let zx = quaternion_product_16980(z, x, stack);
    state.rotation = quaternion_product_16980(zx, y, stack);
    rotation_matrix(state, matrix_aligned, stack, mxcsr);
    auxiliary_angles(state, relative, commands.selectors, base, active, dt, stack);
    state.previous_auxiliary = state.auxiliary;
    // The native Y quaternion uses the sine/cosine provider directly.
    stack.fld_m32(state.auxiliary_angles[1]);
    stack.fmul_m32(HALF);
    let half = stack.fstp_m64();
    let mut pair = [0.0; 2];
    ngi_get_sin_cos(stack, f64::from_bits(half), &mut pair);
    let axis = scale_vector_13a60(stack, [ZERO, ONE, ZERO], pair[0].to_bits());
    let y = [pair[1].to_bits(), axis[0], axis[1], axis[2]];
    let x = axis_angle_141c0(state.auxiliary_angles[0], [ONE, ZERO, ZERO], stack);
    let z = axis_angle_141c0(
        state.auxiliary_angles[2],
        vector_3600(ZERO, ZERO, ONE),
        stack,
    );
    let zx = quaternion_product_16980(z, x, stack);
    state.auxiliary = quaternion_product_16980(zx, y, stack);
}

#[cfg(test)]
mod tests;
