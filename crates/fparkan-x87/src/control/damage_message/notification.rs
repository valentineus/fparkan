//! Control.dll +0xe980 selector 0x7f, the target override notification.

use crate::X87Stack;

/// The input, owner and interface addressed by the same Control object.
pub trait TargetNotificationHost {
    type Error;

    fn read_target_input(&mut self) -> Result<u32, Self::Error>;
    /// Read owner +0x34 before the store to +0x54c.
    fn target_receiver(&mut self) -> Result<u32, Self::Error>;
    fn write_target_override(&mut self, value: u32) -> Result<(), Self::Error>;

    /// Call slot +0x18 on the captured receiver. EDX still holds the input
    /// word at the call boundary. The native caller ignores the return value.
    fn notify_target(
        &mut self,
        receiver: u32,
        edx: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
}

/// Control.dll +0xe980 selector 0x7f. Store the raw input before notifying
/// the captured receiver. A null receiver skips the call. The result is 1.
///
/// # Errors
/// Propagates the first inaccessible word or failed notification.
pub fn damage_target_7f_e980<H: TargetNotificationHost>(
    host: &mut H,
    stack: &mut X87Stack,
) -> Result<u32, H::Error> {
    let value = host.read_target_input()?;
    let receiver = host.target_receiver()?;
    host.write_target_override(value)?;
    if receiver != 0 {
        host.notify_target(receiver, value, stack)?;
    }
    Ok(1)
}
