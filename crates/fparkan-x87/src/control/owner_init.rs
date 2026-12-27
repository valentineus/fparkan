//! Control owner initialization at the message 4, null-argument boundary.

use super::device_binding::bind_device_21990;
use std::num::NonZeroU32;

/// The part of the owner addressed by the initialization prefix.
pub type ControlInitImage = [u32; 0x5c4 / 4];

/// Native calls made while establishing the owner's interfaces. Addresses
/// identify objects in the host's 32-bit address space and may be zero.
pub trait ControlInitHost {
    type Error;

    fn query(
        &mut self,
        owner: &mut ControlInitImage,
        selector: u32,
        output_offset: u32,
    ) -> Result<(), Self::Error>;
    fn get_queue(&mut self, owner: &mut ControlInitImage) -> Result<u32, Self::Error>;
    fn get_world(&mut self, owner: &mut ControlInitImage) -> Result<u32, Self::Error>;
    fn device(&mut self, table: u32, index: u32) -> Result<&mut [u32; 18], Self::Error>;
}

/// The message 4, argument 0 prefix of Control.dll RVA 0x7830, through
/// +0x79ed. The three recalculations at +0x79f4 and later follow this prefix.
/// The World address is borrowed from GetWorld and is retained at +0x44.
pub fn initialize_interfaces_7830_4_0<H: ControlInitHost>(
    owner: &mut ControlInitImage,
    address: NonZeroU32,
    host: &mut H,
) -> Result<(), H::Error> {
    for (selector, offset) in [
        (6, 0x1c),
        (0xb, 0x20),
        (0x18, 0x24),
        (0x20, 0x28),
        (0x201, 0x2c),
        (0x10, 0x30),
        (0x28, 0x34),
        (0x204, 0x38),
        (0x13, 0x3c),
    ] {
        host.query(owner, selector, offset)?;
    }
    owner[0x40 / 4] = host.get_queue(owner)?;
    owner[0x44 / 4] = host.get_world(owner)?;
    host.query(owner, 0x29, 0x48)?;
    let secondary_value = owner[0x20 / 4];
    owner[0x1b8 / 4] = address.get();
    owner[0x1b4 / 4] = secondary_value;
    let mut index = 0;
    while index < owner[0x5c0 / 4] {
        let value = owner[0x20 / 4];
        let table = owner[0x5bc / 4];
        bind_device_21990(
            host.device(table, index)?,
            address.get(),
            address.get().wrapping_add(4),
            value,
        );
        index = index.wrapping_add(1);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
