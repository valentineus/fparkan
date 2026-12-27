//! Control.dll +0xe980 damage message selectors.

use super::damage_multiplier::{update_damage_multiplier_9f90, DamageMultiplierHost};
use crate::X87Stack;

pub mod amount;
pub mod dispatcher;
pub mod local;
pub mod notification;

/// The input pointer and optional notification interface of the same owner.
/// The input may alias an owner or provider word changed by +0x9f90.
pub trait DamageMessageHost: DamageMultiplierHost {
    fn read_input(&mut self) -> Result<u32, Self::Error>;
    fn notification_receiver(&mut self) -> Result<u32, Self::Error>;

    /// Owner +0x38, virtual slot +0x14, with selector 0x11. The word is a
    /// writable local copy of the input as reread after +0x9f90.
    fn notify(
        &mut self,
        receiver: u32,
        selector: u32,
        value: &mut u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
}

/// Control.dll +0xe980, selector 0xb4. A positive ordered input updates the
/// multiplier, then the optional receiver gets the reread input. All paths
/// return 1. The rest of the selector dispatch is outside this function.
///
/// # Errors
/// Propagates the first inaccessible word or failed notification.
pub fn damage_multiplier_b4_e980<H: DamageMessageHost>(
    host: &mut H,
    stack: &mut X87Stack,
) -> Result<u32, H::Error> {
    let input = host.read_input()?;
    stack.fld_m32(input);
    let argument = stack.fst_m32();
    if stack.fcomp_m32(0) & 0x4100 == 0 {
        update_damage_multiplier_9f90(host, argument, stack)?;
        let receiver = host.notification_receiver()?;
        if receiver != 0 {
            let mut value = host.read_input()?;
            host.notify(receiver, 0x11, &mut value, stack)?;
        }
    }
    Ok(1)
}

#[cfg(test)]
mod tests;
