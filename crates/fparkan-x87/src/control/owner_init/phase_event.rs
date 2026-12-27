//! Control.dll notifications for the physical owner's current phase.

use crate::{control::pose::clock::BodyClock, X87Stack};

/// Control.dll RVA 0x7830, message 0x15, branch +0x7d0f.
///
/// `world_clock` is the owner's World3D slot +0x38. `update_phase` is the
/// direct +0x59a0 call and returns its EAX. Both calls can change the owner
/// clock and x87 state. The incoming clock word is captured before the first
/// call, and the enable byte is read after it.
pub fn phase_event_7830_15<E>(
    kind: u32,
    clock: &mut BodyClock,
    stack: &mut X87Stack,
    world_clock: impl FnOnce(&mut BodyClock, &mut X87Stack) -> Result<u32, E>,
    update_phase: impl FnOnce(&mut BodyClock, u32, &mut X87Stack) -> Result<u32, E>,
) -> Result<u32, E> {
    if kind != 5 {
        return Ok(1);
    }
    let captured = clock.now;
    let world = world_clock(clock, stack)?;
    stack.fld_m32(captured);
    let converted = stack.fistp_m64() as u32;
    if converted != world {
        return Ok(world);
    }
    if clock.enabled == 0 {
        return Ok(world & 0xffff_ff00);
    }
    update_phase(clock, captured, stack)
}

#[cfg(test)]
mod tests;
