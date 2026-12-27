//! Control.dll 0x27470 timeline phase and clock updates.
//!
//! The caller supplies the outcome of the pose lookup and the angle provider.
//! The common tail uses the live world, terrain and auxiliary devices.

use super::{
    binding_at, limited_target::limit_target_289f0, TimelineBinding, TimelineClock, TimelineError,
    TimelineTrack, C0, C3, ONE, ZERO,
};
use crate::{control::vector::subtract_5bb0, X87Stack};

mod complete;
pub mod tail;
pub use complete::*;

const SECONDS_PER_MS: u32 = 0x3a83_126f;
const CACHE_INTERVAL: u32 = 0x437a_0000;

/// Mutable words used by the phase portion of 0x27470. Floating-point values
/// retain their binary32 representations. The scheduler owns its ready byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimelinePoseState {
    pub clock: TimelineClock,
    pub flags: u32,            // +0x34
    pub mode: u32,             // +0x50
    pub raw: [u32; 3],         // +0x9c
    pub cache: [u32; 3],       // +0xb8
    pub cache_elapsed_ms: u32, // +0xe4
    pub validity: u32,         // +0xec
    pub readiness: u32,        // +0xf0
}

/// Owner fields and authored spans read by the phase update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimelinePoseInput {
    pub owner_start_ms: u32, // owner +0xd8
    pub owner_end_ms: u32,   // owner +0xdc
    pub hold_end: bool,      // owner +0x46c, bit 0 of +0x60
    pub complement: bool,    // device +0x48, bit 0x04000000 of +8
    pub mode_400_accepted: bool,
    pub spans: [u32; 2], // authored +0x1c
    pub delta_ms: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimelinePoseError<E> {
    Timeline(TimelineError),
    Angle(E),
}

impl<E> From<TimelineError> for TimelinePoseError<E> {
    fn from(error: TimelineError) -> Self {
        Self::Timeline(error)
    }
}

fn binding_for_axis(
    bindings: &[TimelineBinding],
    rows: &[TimelineTrack],
    axis: usize,
) -> Result<TimelineBinding, TimelineError> {
    let row = rows.get(axis).ok_or(TimelineError::MissingRow {
        row_position: axis as u32,
    })?;
    binding_at(bindings, row, axis).copied()
}

fn set_phase(
    rows: &mut [TimelineTrack],
    axis: usize,
    phase: u32,
    stack: &mut X87Stack,
) -> Result<(), TimelineError> {
    rows.get_mut(axis)
        .ok_or(TimelineError::MissingRow {
            row_position: axis as u32,
        })?
        .set_target_2b370(phase, stack);
    Ok(())
}

fn clock_is_equal(clock: TimelineClock, stack: &mut X87Stack) -> bool {
    stack.fld_m32(clock.end_ms);
    stack.fcomp_m32(clock.start_ms) & C3 != 0
}

fn clock_seconds(clock: TimelineClock, stack: &mut X87Stack) -> u32 {
    stack.fld_m32(clock.end_ms);
    stack.fsub_m32(clock.start_ms);
    stack.fmul_m32(SECONDS_PER_MS);
    stack.fstp_m32()
}

fn update_cache(state: &mut TimelinePoseState, delta_ms: u32, stack: &mut X87Stack) {
    // Retain X, Y and Z differences until the native sum has been compared.
    for axis in 0..3 {
        stack.fld_m32(state.cache[axis]);
        stack.fsub_m32(state.raw[axis]);
    }
    stack.fld_st(2);
    stack.fmul_st0_st3();
    stack.fld_st(1);
    stack.fmul_st0_st2();
    stack.faddp_st1();
    stack.fld_st(2);
    stack.fmul_st0_st3();
    stack.faddp_st1();
    stack.fcomp_m32(ZERO);
    stack.fstp_st0();
    let status = stack.status;
    stack.fstp_st0();
    stack.fstp_st0();
    if status & (C0 | C3) != 0 {
        return;
    }

    stack.fld_m32(delta_ms);
    stack.fadd_m32(state.cache_elapsed_ms);
    state.cache_elapsed_ms = stack.fst_m32();
    if stack.fcomp_m32(CACHE_INTERVAL) & (C0 | C3) == 0 {
        state.cache = state.raw;
        state.cache_elapsed_ms = ZERO;
        state.flags |= 0x80000;
    }
}

fn update_readiness(
    state: &mut TimelinePoseState,
    rows: &[TimelineTrack],
    yaw: TimelineBinding,
    phases: [u32; 2],
    stack: &mut X87Stack,
) {
    // Y is stored and popped. X is stored without popping before comparison.
    stack.fld_m32(rows[1].current);
    stack.fsub_m32(phases[1]);
    if stack.fcom_m32(ZERO) & C0 != 0 {
        stack.fchs();
    }
    let y = stack.fstp_m32();
    stack.fld_m32(rows[0].current);
    stack.fsub_m32(phases[0]);
    if stack.fcom_m32(ZERO) & C0 != 0 {
        stack.fchs();
    }
    let x = stack.fst_m32();
    let selected = if stack.fcomp_m32(y) & (C0 | C3) == 0 {
        x
    } else {
        y
    };
    if yaw.binding_flags & 1 != 0 {
        stack.fld_m32(selected);
        stack.fadd_st0_st(0);
        stack.fsubr_m32(ONE);
    } else {
        stack.fld_m32(ONE);
        stack.fsub_m32(selected);
    }
    let readiness = stack.fstp_m32();
    stack.fld_m32(ZERO);
    let selected = if stack.fcomp_m32(readiness) & (C0 | C3) != 0 {
        readiness
    } else {
        ZERO
    };
    stack.fld_m32(selected);
    state.readiness = stack.fst_m32();
    if state.validity == 1 {
        if stack.fcomp_m32(ONE) & C3 != 0 {
            state.validity = 0;
        }
    } else {
        stack.fstp_st0();
    }
}

/// Control.dll RVA 0x27470, phase and clock portion. The angle callback must
/// leave the requested angle in ST(0) and retain the caller's floating-point
/// state. It is invoked separately for each axis before that row is updated.
pub fn update_phases_27470<E>(
    state: &mut TimelinePoseState,
    input: TimelinePoseInput,
    bindings: &[TimelineBinding],
    rows: &mut [TimelineTrack],
    stack: &mut X87Stack,
    mxcsr: &mut u32,
    errno: &mut u32,
    mut angle: impl FnMut(usize, &mut X87Stack, &mut u32, &mut u32) -> Result<(), E>,
) -> Result<(), TimelinePoseError<E>> {
    let yaw = binding_for_axis(bindings, rows, 0)?;
    let pitch = binding_for_axis(bindings, rows, 1)?;
    let axes = [yaw, pitch];
    let accepted = state.mode == 0x400 && input.mode_400_accepted;
    let mode = if state.mode == 0x400 && !accepted {
        0x100
    } else {
        state.mode
    };

    if state.mode == 0x400 && !accepted {
        state.raw = [yaw.initial, pitch.initial, ZERO];
        if input.complement {
            state.raw = subtract_5bb0([ONE; 3], state.raw, stack);
        }
    }

    if accepted {
        if !input.hold_end {
            state.clock.end_ms = input.owner_end_ms;
        }
        let mut phases = [ZERO; 2];
        for axis in 0..2 {
            let binding = axes[axis];
            angle(axis, stack, mxcsr, errno).map_err(TimelinePoseError::Angle)?;
            stack.fdiv_m32(input.spans[axis]);
            stack.fadd_m32(binding.initial);
            phases[axis] = stack.fstp_m32();
            if clock_is_equal(state.clock, stack) {
                set_phase(rows, axis, phases[axis], stack)?;
                state
                    .clock
                    .extend_end_22120(bindings, rows, axis as u32, ONE, stack)?;
            } else {
                let seconds = clock_seconds(state.clock, stack);
                limit_target_289f0(bindings, rows, axis as u32, phases[axis], seconds, stack)?;
            }
        }
        update_readiness(state, rows, yaw, phases, stack);
    } else if mode == 0x100 || mode == 0x200 {
        let mut phases = state.raw;
        if input.complement {
            for phase in &mut phases {
                stack.fld_m32(ONE);
                stack.fsub_m32(*phase);
                *phase = stack.fstp_m32();
            }
        }
        if mode == 0x100 && !clock_is_equal(state.clock, stack) {
            state.clock.start_ms = input.owner_start_ms;
            stack.fld_m32(input.owner_end_ms);
            state.clock.end_ms = stack.fst_m32();
            stack.fsub_m32(state.clock.start_ms);
            stack.fmul_m32(SECONDS_PER_MS);
            let seconds = stack.fstp_m32();
            for axis in 0..2 {
                limit_target_289f0(bindings, rows, axis as u32, phases[axis], seconds, stack)?;
            }
        } else {
            for axis in 0..2 {
                set_phase(rows, axis, phases[axis], stack)?;
            }
            if mode == 0x100 {
                for axis in 0..2 {
                    state
                        .clock
                        .extend_end_22120(bindings, rows, axis as u32, ONE, stack)?;
                }
            }
        }
        update_cache(state, input.delta_ms, stack);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
