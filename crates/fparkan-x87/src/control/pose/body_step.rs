//! Control.dll body step and its velocity limit helpers.

use super::{
    displacement::{
        apply_local_displacement_15990, apply_world_displacement_15920,
        prepare_body_direction_14610,
    },
    phase_leaves::save_pose_history_145b0,
    rotation::{update_body_rotation_14780, BodyRotationCommands, BodyRotationState},
    transition::{update_owner_phase_59a0, OwnerPhaseState, PosePhaseHost},
    velocity::{update_body_velocity_153c0, BodyVelocityHost, BodyVelocityState},
};
use crate::{control::vector::subtract_5bb0, ngi32::fast::rotate_vector_1ca00, X87Stack};

const ZERO: u32 = 0;
const ONE: u32 = 0x3f80_0000;
const HALF: u32 = 0x3f00_0000;
const C0: u16 = 0x0100;
const C3: u16 = 0x4000;
const MILLISECONDS: u32 = 0x3a83_126f;
const SECOND_TO_CLOCK: u32 = 0x447a_0000;
const MIN_SECONDS: u32 = 0x3c23_d70a;
const MAX_SECONDS: u32 = 0x40a0_0000;
const RATE_THRESHOLD: u32 = 0x3089_705f;

/// Control.dll RVA 0x62e0. The input is read Z, Y, X and the output is
/// stored X, Y, Z. Unordered comparisons also select FCHS.
pub fn absolute_vector_62e0(vector: [u32; 3], stack: &mut X87Stack) -> [u32; 3] {
    for word in vector.into_iter().rev() {
        stack.fld_m32(word);
        stack.fcomp_m32(ZERO);
        stack.fld_m32(word);
        if stack.status & C0 != 0 {
            stack.fchs();
        }
    }
    std::array::from_fn(|_| stack.fstp_m32())
}

/// Control.dll RVA 0x1af0. Leaves the selected component in ST(0).
pub fn maximum_component_1af0(vector: [u32; 3], stack: &mut X87Stack) {
    stack.fld_m32(vector[0]);
    if stack.fcom_m32(vector[1]) & C0 != 0 {
        stack.fstp_st0();
        stack.fld_m32(vector[1]);
    }
    if stack.fcom_m32(vector[2]) & C0 != 0 {
        stack.fstp_st0();
        stack.fld_m32(vector[2]);
    }
}

/// Body fields at owner + 0x1b4 that do not belong to the pose matrices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodyStepMotion {
    pub requested: [u32; 3],
    pub velocity: [u32; 3],
    pub angular_input: [u32; 3],
    pub phase: [u32; 3],
    pub target_angles: [u32; 3],
    pub terrain_angles: [u32; 3],
    pub auxiliary_angles: [u32; 3],
    pub velocity_delta: [u32; 3],
    pub slope: [u32; 3],
    pub device_group_20_ratio: u32,
    pub device_group_40_ratio: u32,
    pub use_velocity_scale: u8,
    pub slope_enabled: u8,
}

/// Owner fields used by Control.dll RVA 0x5370. Pose fields have one
/// authoritative copy in `phase.pose`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodyStepState {
    pub phase: OwnerPhaseState,
    pub motion: BodyStepMotion,
    pub clock: u32,                      // owner +0xdc
    pub blend: u32,                      // owner +0x11c
    pub elapsed: u32,                    // owner +0x120
    pub lower: [u32; 3],                 // owner +0x124
    pub upper: [u32; 3],                 // owner +0x130
    pub first_direction: [u32; 3],       // owner +0x158
    pub first_duration: u32,             // owner +0x164
    pub second_direction: [u32; 3],      // owner +0x174
    pub second_duration: u32,            // owner +0x180
    pub selectors: u32,                  // owner +0x108
    pub mesh_rotation_first: [u32; 2],   // owner +0x10c
    pub mesh_rotation_second: [u32; 2],  // owner +0x114
    pub displacement_velocity: [u32; 3], // owner +0x200
    pub owner_mode: u32,                 // owner +0x50
    pub scene_enabled: u8,               // owner +0x618
    /// Alignment of the three pointers passed to Ngi32 RVA 0x1c540 in 0x14780.
    pub matrix_aligned: bool,
}

/// The two mesh calls after the body solvers. Earlier owner-phase calls
/// use PosePhaseHost and the velocity provider uses BodyVelocityHost.
pub trait BodyStepHost:
    PosePhaseHost + BodyVelocityHost<Error = <Self as PosePhaseHost>::Error>
{
    fn body_mesh_rotation(
        &mut self,
        previous: [u32; 2],
        current: [u32; 2],
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
        errno: &mut u32,
    ) -> Result<(), <Self as PosePhaseHost>::Error>;

    fn body_mesh_blend(
        &mut self,
        alpha: u32,
        weight: u32,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
        errno: &mut u32,
    ) -> Result<(), <Self as PosePhaseHost>::Error>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyStepStage {
    Entry,
    RotationIn,
    VelocityIn,
    VelocityOut,
    DisplacementIn,
    Return,
}

pub struct BodyStepCheckpoint<'a> {
    pub stage: BodyStepStage,
    pub state: &'a BodyStepState,
    pub rng: &'a [u32; 3],
    pub stack: &'a X87Stack,
    pub mxcsr: u32,
    pub cell: u32,
    pub errno: u32,
    pub dt: Option<u32>,
    pub bypass: u8,
    pub direction: Option<[u32; 3]>,
}

fn rotation_state(state: &BodyStepState) -> BodyRotationState {
    let m = state.motion;
    let p = state.phase.pose;
    BodyRotationState {
        requested: m.requested,
        velocity: m.velocity,
        angular_input: m.angular_input,
        phase: m.phase,
        yaw_phase: state.phase.phase_base,
        yaw_step: state.phase.phase_scale,
        target_angles: m.target_angles,
        rotation: p.relative,
        terrain_angles: m.terrain_angles,
        previous_auxiliary: p.previous,
        auxiliary: p.current,
        auxiliary_angles: m.auxiliary_angles,
        current: p.prior,
        prior: p.base,
        velocity_delta: m.velocity_delta,
        angle_cache: state.phase.last_offset,
        angle_delta: state.phase.cached_delta,
        device_group_20_ratio: m.device_group_20_ratio,
        device_group_40_ratio: m.device_group_40_ratio,
        use_velocity_scale: m.use_velocity_scale,
        phase_drive: state.phase.phase_blocked,
    }
}

fn store_rotation(state: &mut BodyStepState, r: BodyRotationState) {
    let m = &mut state.motion;
    m.angular_input = r.angular_input;
    m.phase = r.phase;
    state.phase.phase_base = r.yaw_phase;
    state.phase.phase_scale = r.yaw_step;
    m.auxiliary_angles = r.auxiliary_angles;
    state.phase.last_offset = r.angle_cache;
    state.phase.cached_delta = r.angle_delta;
    let p = &mut state.phase.pose;
    p.relative = r.rotation;
    p.previous = r.previous_auxiliary;
    p.current = r.auxiliary;
    p.prior = r.current;
}

fn velocity_state(state: &BodyStepState) -> BodyVelocityState {
    BodyVelocityState {
        requested: state.motion.requested,
        velocity: state.motion.velocity,
        velocity_delta: state.motion.velocity_delta,
        current: state.phase.pose.prior,
        prior: state.phase.pose.base,
        slope: state.motion.slope,
        skip_velocity_ramp: state.motion.use_velocity_scale,
        slope_enabled: state.motion.slope_enabled,
        scene_enabled: state.scene_enabled,
    }
}

// Control.dll 0x5461..0x54d0. Keep the three absolute values on the
// x87 stack until the native binary32 maximum stores.
fn direction_rate(direction: [u32; 3], stack: &mut X87Stack) -> u32 {
    for value in direction.into_iter().rev() {
        stack.fld_m32(value);
        stack.fcomp_m32(ZERO);
        stack.fld_m32(value);
        if stack.status & C0 != 0 {
            stack.fchs();
        }
    }
    let mut maximum = stack.fst_m32();
    if stack.fcomp_st1() & C0 != 0 {
        maximum = stack.fstp_m32();
    } else {
        stack.fstp_st0();
    }
    stack.fld_m32(maximum);
    if stack.fcomp_st1() & C0 != 0 {
        maximum = stack.fstp_m32();
    } else {
        stack.fstp_st0();
    }
    maximum
}

fn bound_maximum(values: [u32; 3], stack: &mut X87Stack) -> u32 {
    maximum_component_1af0(values, stack);
    stack.fstp_m32()
}

// Control.dll 0x555b..0x57d2. The two duration values are command words
// at +0x164 and +0x180. Preserve the intermediate binary32 stores.
fn automatic_duration(
    state: &mut BodyStepState,
    rate: u32,
    flags: u32,
    stack: &mut X87Stack,
) -> u32 {
    if flags & 0x1_0000 == 0 {
        let lower = absolute_vector_62e0(state.lower, stack);
        let upper = absolute_vector_62e0(state.upper, stack);
        let differences = subtract_5bb0(upper, lower, stack);
        let differences = absolute_vector_62e0(differences, stack);
        maximum_component_1af0(differences, stack);
        let has_range = stack.fcom_m32(ZERO) & (C0 | C3) == 0;
        let range = stack.fstp_m32();
        if has_range {
            let upper_max = bound_maximum(upper, stack);
            let lower_max = bound_maximum(lower, stack);
            stack.fld_m32(lower_max);
            let minimum = if stack.fcomp_m32(upper_max) & C0 != 0 {
                lower_max
            } else {
                upper_max
            };
            stack.fld_m32(minimum);
            stack.fsubr_m32(rate);
            stack.fdiv_m32(range);
            let ratio = stack.fstp_m32();
            stack.fld_m32(ZERO);
            let lower_clamp = if stack.fcomp_m32(ratio) & (C0 | C3) != 0 {
                ratio
            } else {
                ZERO
            };
            stack.fld_m32(ONE);
            let ratio = if stack.fcomp_m32(lower_clamp) & C0 != 0 {
                ONE
            } else {
                lower_clamp
            };
            stack.fld_m32(ratio);
            stack.fld_m32(ONE);
            stack.fsub_st0_st(1);
            stack.fmul_m32(state.blend);
            stack.fadd_st0_st(1);
            state.phase.new_weight = stack.fstp_m32();
            stack.fstp_st0();
        }
    }
    stack.fld_m32(state.phase.new_weight);
    stack.fld_m32(ONE);
    stack.fsub_st0_st(1);
    stack.fmul_m32(state.first_duration);
    stack.fxch(1);
    stack.fmul_m32(state.second_duration);
    stack.faddp_st1();
    stack.fdiv_m32(rate);
    stack.fstp_m32()
}

/// The shared integer step of Control.dll +0x57de and +0xc74a. The caller
/// writes the floating scale to cell 1 using its own x87 operations.
pub fn advance_control_rng(rng: &mut [u32; 3]) -> u16 {
    let word = rng[0];
    let low = (word as u16).wrapping_shl(1) ^ (word >> 16) as u16;
    let high = ((word >> 17) as u16) ^ low;
    rng[0] = u32::from(low) | (u32::from(high) << 16);
    rng[2] = 0;
    high
}

// Control.dll 0x57de..0x584b. The width stays extended while the scale
// is stored to the shared RNG cell.
fn jitter_duration(seconds: u32, rng: &mut [u32; 3], stack: &mut X87Stack) -> u32 {
    let high = advance_control_rng(rng);
    stack.fld_m32(seconds);
    stack.fmul_m32(0x3e80_0000);
    stack.fld_st(0);
    stack.fmul_m32(0x3780_0000);
    rng[1] = stack.fstp_m32();
    stack.fild_m32(i32::from(high));
    stack.fmul_m32(rng[1]);
    stack.fxch(1);
    stack.fmul_m32(HALF);
    stack.fsubp_st1();
    stack.fadd_m32(seconds);
    stack.fstp_m32()
}

fn clamp_seconds(seconds: u32, stack: &mut X87Stack) -> u32 {
    stack.fld_m32(MIN_SECONDS);
    let lower = if stack.fcomp_m32(seconds) & (C0 | C3) == 0 {
        MIN_SECONDS
    } else {
        seconds
    };
    stack.fld_m32(MAX_SECONDS);
    if stack.fcomp_m32(lower) & C0 != 0 {
        MAX_SECONDS
    } else {
        lower
    }
}

#[allow(clippy::too_many_arguments)]
fn checkpoint(
    trace: &mut impl FnMut(BodyStepCheckpoint<'_>),
    stage: BodyStepStage,
    state: &BodyStepState,
    rng: &[u32; 3],
    stack: &X87Stack,
    mxcsr: u32,
    cell: u32,
    errno: u32,
    dt: Option<u32>,
    bypass: u8,
    direction: Option<[u32; 3]>,
) {
    trace(BodyStepCheckpoint {
        stage,
        state,
        rng,
        stack,
        mxcsr,
        cell,
        errno,
        dt,
        bypass,
        direction,
    });
}

/// Control.dll RVA 0x5370. Checkpoints expose the native call boundaries
/// while all callbacks share the live arithmetic and provider state.
#[allow(clippy::too_many_arguments)]
pub fn update_body_step_with_trace_5370<H: BodyStepHost>(
    state: &mut BodyStepState,
    base: &[u32; 27],
    active: &[u32; 27],
    rng: &mut [u32; 3],
    stack: &mut X87Stack,
    mxcsr: &mut u32,
    cell: &mut u32,
    errno: &mut u32,
    host: &mut H,
    mut trace: impl FnMut(BodyStepCheckpoint<'_>),
) -> Result<(), <H as PosePhaseHost>::Error> {
    checkpoint(
        &mut trace,
        BodyStepStage::Entry,
        state,
        rng,
        stack,
        *mxcsr,
        *cell,
        *errno,
        None,
        0,
        None,
    );
    let clock = state.clock;
    update_owner_phase_59a0(&mut state.phase, clock, stack, mxcsr, cell, host)?;
    save_pose_history_145b0(
        &state.phase.pose.prior,
        &mut state.phase.pose.base,
        &mut state.phase.cached_delta,
    );
    state.phase.start = clock;
    state.phase.old_weight = state.phase.new_weight;
    state.phase.new_weight = ONE;
    let flags = state.phase.pose.flags;
    if flags & 0x10_0000 != 0 {
        stack.fld_m32(state.elapsed);
        state.phase.duration = stack.fst_m32();
        stack.fadd_m32(clock);
        state.clock = stack.fstp_m32();
        checkpoint(
            &mut trace,
            BodyStepStage::Return,
            state,
            rng,
            stack,
            *mxcsr,
            *cell,
            *errno,
            None,
            0,
            None,
        );
        return Ok(());
    }
    let bypass = ((flags >> 18) & 1) as u8;
    let caps = [active[6], active[7], active[8]];
    let direction = prepare_body_direction_14610(
        &mut state.motion.velocity,
        caps,
        state.lower,
        state.upper,
        &state.phase.pose.base,
        bypass,
        state.motion.use_velocity_scale,
        state.scene_enabled,
        stack,
    );
    stack.fld_m32(MILLISECONDS);
    stack.fmul_m32(state.elapsed);
    let mut seconds = stack.fstp_m32();
    let world_direction = rotate_vector_1ca00(&state.phase.pose.published, direction, mxcsr);
    let rate = direction_rate(world_direction, stack);

    let automatic = if flags & 0x1_0000 != 0 && state.owner_mode != 9 {
        stack.fld_m32(seconds);
        if stack.fcomp_m32(ZERO) & C3 != 0 {
            true
        } else {
            stack.fld_m32(rate);
            if stack.fcomp_m32(RATE_THRESHOLD) & (C0 | C3) == 0 {
                stack.fld_m32(rate);
                stack.fmul_m32(seconds);
                if stack.fcomp_m32(MAX_SECONDS) & (C0 | C3) == 0 {
                    stack.fld_m32(MAX_SECONDS);
                    stack.fdiv_m32(rate);
                    seconds = stack.fstp_m32();
                }
            }
            stack.fld_m32(seconds);
            stack.fcomp_m32(ZERO) & C3 != 0
        }
    } else {
        stack.fld_m32(seconds);
        stack.fcomp_m32(ZERO) & C3 != 0
    };
    if automatic {
        stack.fld_m32(rate);
        if stack.fcomp_m32(RATE_THRESHOLD) & (C0 | C3) == 0 {
            seconds = automatic_duration(state, rate, flags, stack);
        }
    }
    if flags & 0x100_0000 != 0 {
        seconds = jitter_duration(seconds, rng, stack);
    }
    seconds = clamp_seconds(seconds, stack);
    stack.fld_m32(SECOND_TO_CLOCK);
    stack.fmul_m32(seconds);
    state.phase.duration = stack.fst_m32();
    stack.fadd_m32(clock);
    state.clock = stack.fstp_m32();

    checkpoint(
        &mut trace,
        BodyStepStage::RotationIn,
        state,
        rng,
        stack,
        *mxcsr,
        *cell,
        *errno,
        Some(seconds),
        bypass,
        Some(direction),
    );
    let mut rotation = rotation_state(state);
    update_body_rotation_14780(
        &mut rotation,
        BodyRotationCommands {
            flags,
            selectors: state.selectors,
        },
        base,
        active,
        seconds,
        bypass,
        state.phase.phase_enabled,
        state.matrix_aligned,
        stack,
        mxcsr,
        errno,
    );
    store_rotation(state, rotation);
    checkpoint(
        &mut trace,
        BodyStepStage::VelocityIn,
        state,
        rng,
        stack,
        *mxcsr,
        *cell,
        *errno,
        Some(seconds),
        bypass,
        Some(direction),
    );
    let mut velocity = velocity_state(state);
    let result =
        update_body_velocity_153c0(&mut velocity, active, seconds, bypass, stack, mxcsr, host);
    state.motion.velocity = velocity.velocity;
    state.motion.velocity_delta = velocity.velocity_delta;
    result?;
    checkpoint(
        &mut trace,
        BodyStepStage::VelocityOut,
        state,
        rng,
        stack,
        *mxcsr,
        *cell,
        *errno,
        Some(seconds),
        bypass,
        Some(direction),
    );
    if state.phase.mesh_attached {
        host.body_mesh_rotation(
            state.mesh_rotation_first,
            state.mesh_rotation_second,
            stack,
            mxcsr,
            cell,
            errno,
        )?;
        host.body_mesh_blend(ZERO, state.phase.old_weight, stack, mxcsr, cell, errno)?;
    }
    if flags & 0x1_0000 != 0 {
        checkpoint(
            &mut trace,
            BodyStepStage::DisplacementIn,
            state,
            rng,
            stack,
            *mxcsr,
            *cell,
            *errno,
            Some(seconds),
            bypass,
            Some(direction),
        );
        apply_world_displacement_15920(
            &mut state.phase.pose.prior,
            &mut state.displacement_velocity,
            direction,
            seconds,
            stack,
        );
    } else {
        let weight = state.phase.new_weight;
        stack.fld_m32(weight);
        stack.fld_m32(ONE);
        stack.fsub_st0_st(1);
        let mut displacement = [0; 3];
        for i in 0..2 {
            stack.fld_st(0);
            stack.fmul_m32(state.first_direction[i]);
            displacement[i] = stack.fstp_m32();
        }
        stack.fmul_m32(state.first_direction[2]);
        displacement[2] = stack.fstp_m32();
        let mut right = [0; 2];
        for i in 0..2 {
            stack.fld_st(0);
            stack.fmul_m32(state.second_direction[i]);
            right[i] = stack.fstp_m32();
        }
        stack.fmul_m32(state.second_direction[2]);
        for i in 0..2 {
            stack.fld_m32(right[i]);
            stack.fadd_m32(displacement[i]);
            displacement[i] = stack.fstp_m32();
        }
        stack.fadd_m32(displacement[2]);
        displacement[2] = stack.fstp_m32();
        checkpoint(
            &mut trace,
            BodyStepStage::DisplacementIn,
            state,
            rng,
            stack,
            *mxcsr,
            *cell,
            *errno,
            Some(seconds),
            bypass,
            Some(displacement),
        );
        apply_local_displacement_15990(
            &mut state.phase.pose.prior,
            &mut state.displacement_velocity,
            displacement,
            seconds,
            stack,
        );
    }
    checkpoint(
        &mut trace,
        BodyStepStage::Return,
        state,
        rng,
        stack,
        *mxcsr,
        *cell,
        *errno,
        Some(seconds),
        bypass,
        Some(direction),
    );
    Ok(())
}

/// Control.dll RVA 0x5370 without a boundary observer.
#[allow(clippy::too_many_arguments)]
pub fn update_body_step_5370<H: BodyStepHost>(
    state: &mut BodyStepState,
    base: &[u32; 27],
    active: &[u32; 27],
    rng: &mut [u32; 3],
    stack: &mut X87Stack,
    mxcsr: &mut u32,
    cell: &mut u32,
    errno: &mut u32,
    host: &mut H,
) -> Result<(), <H as PosePhaseHost>::Error> {
    update_body_step_with_trace_5370(
        state,
        base,
        active,
        rng,
        stack,
        mxcsr,
        cell,
        errno,
        host,
        |_| {},
    )
}

#[cfg(test)]
mod tests;
