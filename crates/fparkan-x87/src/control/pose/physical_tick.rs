//! Scheduling at the end of Control.dll's physical tick.

use super::{body_step::advance_control_rng, clock::BodyClock};
use crate::X87Stack;

const C0: u16 = 0x0100;
const QUARTER: u32 = 0x3e80_0000;
const HALF: u32 = 0x3f00_0000;
const RNG_UNIT: u32 = 0x3780_0000;
const CLOCK_TO_SECONDS: u32 = 0x3a83_126f;

/// Calls made when the next scheduled update falls before the current clock,
/// or the owner's outstanding-update count is nonzero.
pub trait PhysicalScheduleHost {
    type Error;

    fn update_devices_12a40(
        &mut self,
        seconds: u32,
        clock: &mut BodyClock,
        rng: &mut [u32; 3],
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;

    fn update_contacts_2d340(
        &mut self,
        seconds: u32,
        clock: &mut BodyClock,
        rng: &mut [u32; 3],
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
}

/// Control.dll RVA 0xc74a..0xc80e. `interval` is the shared word at +0x42480,
/// initialized to 250 by +0x6350. `outstanding` is owner +0xd4 after the
/// preceding physical-tick work. The RNG advances even when neither call runs.
///
/// # Errors
/// A failed callback leaves the RNG and any preceding writes visible.
pub fn schedule_physical_tick_c74a<H: PhysicalScheduleHost>(
    clock: &mut BodyClock,
    outstanding: u32,
    interval: u32,
    rng: &mut [u32; 3],
    stack: &mut X87Stack,
    host: &mut H,
) -> Result<(), H::Error> {
    stack.fld_m32(interval);
    stack.fmul_m32(QUARTER);
    let high = advance_control_rng(rng);
    stack.fld_st(0);
    stack.fmul_m32(RNG_UNIT);
    rng[1] = stack.fstp_m32();
    stack.fild_m32(i32::from(high));
    stack.fmul_m32(rng[1]);
    stack.fxch(1);
    stack.fmul_m32(HALF);
    stack.fsubp_st1();
    stack.fadd_m32(interval);
    stack.fadd_m32(clock.baseline);
    if stack.fcomp_m32(clock.now) & C0 != 0 || outstanding != 0 {
        stack.fld_m32(clock.now);
        stack.fsub_m32(clock.baseline);
        stack.fmul_m32(CLOCK_TO_SECONDS);
        let seconds = stack.fstp_m32();
        host.update_devices_12a40(seconds, clock, rng, stack)?;
        host.update_contacts_2d340(seconds, clock, rng, stack)?;
        clock.baseline = clock.now;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
