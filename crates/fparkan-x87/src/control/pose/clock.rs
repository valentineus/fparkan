//! Control.dll body attachment and physical-step clocks.

use super::body_step::BodyStepState;
use crate::{control::timeline::TimelineClock, X87Stack};
use std::num::NonZeroU32;

const ZERO: u32 = 0;
const ONE: u32 = 0x3f80_0000;
const C0: u16 = 0x0100;
const C3: u16 = 0x4000;

/// The clock fields owned by the controller at +0xe0, +0xe4, +0xe8 and +0xec.
/// The other clock words belong to the body step's phase and state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodyClock {
    pub enabled: u8,
    pub now: u32,
    /// Owner +0xe8 receives the backdated stamp on attachment and the delta on a tick.
    pub elapsed: u32,
    pub baseline: u32,
}

impl BodyClock {
    /// Construct the controller with its initial enable byte.
    pub const fn new() -> Self {
        Self {
            enabled: 1,
            now: 0,
            elapsed: 0,
            baseline: 0,
        }
    }
}

/// Control.dll 0x31868. Return the old clock's zero/unordered condition for
/// the later attachment actions. The scene call follows this boundary.
pub fn begin_body_attachment_31868(
    clock: &mut BodyClock,
    owner_mode: u32,
    stack: &mut X87Stack,
) -> bool {
    stack.fld_m32(clock.now);
    let initialize = stack.fcomp_m32(ZERO) & C3 != 0;
    clock.enabled = u8::from(owner_mode != 0);
    initialize
}

/// Control.dll 0x318d9..0x31912. Return the rounded adjusted clock passed to
/// 0x2dbd0. Keep the unsigned timestamp extended until each native store.
pub fn attach_body_clocks_318d9(
    clock: &mut BodyClock,
    state: &mut BodyStepState,
    raw: NonZeroU32,
    stack: &mut X87Stack,
) -> u32 {
    stack.fild_m64(i64::from(raw.get()));
    stack.fld_st(0);
    stack.fsub_m32(0x42c8_0000);
    clock.now = stack.fst_m32();
    clock.elapsed = stack.fst_m32();
    let adjusted = stack.fst_m32();
    clock.baseline = stack.fstp_m32();
    state.phase.start = stack.fst_m32();
    state.clock = stack.fstp_m32();
    adjusted
}

/// Control.dll 0x7830, message 1. The rounded clock is passed to the
/// controller's +0x58 callback after the unsigned conversion.
pub fn convert_body_tick_7830(raw: u32, stack: &mut X87Stack) -> u32 {
    stack.fild_m64(i64::from(raw));
    stack.fstp_m32()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyTick {
    Rejected,
    TimingOnly,
    Ready,
}

/// Control.dll 0xbcf0 through the enable test. A rejected tick still writes
/// +0xe8. The active scene and physical calls follow the Ready result.
pub fn begin_physical_tick_bcf0(
    clock: &mut BodyClock,
    state: &mut BodyStepState,
    now: u32,
    stack: &mut X87Stack,
) -> BodyTick {
    stack.fld_m32(now);
    stack.fsub_m32(clock.now);
    clock.elapsed = stack.fst_m32();
    if stack.fcomp_m32(ONE) & C0 != 0 {
        return BodyTick::Rejected;
    }
    clock.now = now;
    if clock.enabled == 0 {
        clock.baseline = now;
        state.phase.start = now;
        state.clock = now;
        BodyTick::TimingOnly
    } else {
        BodyTick::Ready
    }
}

/// Control.dll 0xbcf0, physical checks at 0xc2a5 and 0xc717. The argument
/// remains the original tick even if a callback changes +0xe4.
pub fn physical_step_due_bcf0(state: &BodyStepState, now: u32, stack: &mut X87Stack) -> bool {
    stack.fld_m32(now);
    stack.fcomp_m32(state.clock) & C0 == 0
}

/// Control.dll 0x2dbd0. Seed both endpoints when either compares equal to
/// zero, including unordered comparisons. The inverse is left untouched.
pub fn seed_device_clocks_2dbd0(
    devices: &mut [TimelineClock],
    adjusted: u32,
    stack: &mut X87Stack,
) {
    for device in devices {
        stack.fld_m32(device.end_ms);
        let seed = stack.fcomp_m32(ZERO) & C3 != 0;
        if !seed {
            stack.fld_m32(device.start_ms);
        }
        let seed = seed || stack.fcomp_m32(ZERO) & C3 != 0;
        if seed {
            device.start_ms = adjusted;
            device.end_ms = adjusted;
        }
    }
}

#[cfg(test)]
mod tests;
