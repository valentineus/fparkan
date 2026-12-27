//! Control.dll +0xeb70, cancellation of the owner's current amount.

use crate::X87Stack;

/// Access to the same Control owner throughout the two recipient calls.
pub trait DamageCancelHost {
    type Error;

    /// The byte at owner +0x5b0.
    fn damage_blocked(&mut self) -> Result<u8, Self::Error>;
    /// The binary32 word at owner +0x590.
    fn node_amount(&mut self) -> Result<u32, Self::Error>;
    /// Control.dll +0x10f30 on this owner.
    fn apply_node_delta(
        &mut self,
        ordinal: u32,
        delta: u32,
        accumulate: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<(), Self::Error>;
    /// The byte at owner +0x598, reread after +0x10f30.
    fn stage_requested(&mut self) -> Result<u8, Self::Error>;
    /// Control.dll +0x11220 on this owner.
    fn update_node_stage(
        &mut self,
        ordinal: u32,
        effects: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<(), Self::Error>;
}

/// Control.dll RVA 0xeb70. The secondary interface is four bytes after the
/// primary owner. The amount is negated and stored as binary32 before the call.
///
/// # Errors
/// Returns the first failed access or recipient call after preceding effects.
pub fn cancel_damage_eb70<H: DamageCancelHost>(
    host: &mut H,
    stack: &mut X87Stack,
    errno: &mut u32,
) -> Result<(), H::Error> {
    if host.damage_blocked()? != 0 {
        return Ok(());
    }
    stack.fld_m32(host.node_amount()?);
    stack.fchs();
    let delta = stack.fstp_m32();
    host.apply_node_delta(0, delta, 1, stack, errno)?;
    if host.stage_requested()? != 0 {
        host.update_node_stage(0, 1, stack, errno)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
