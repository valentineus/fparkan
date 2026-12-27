//! Control.dll message 4 with a nonzero argument.

use super::owner_init::ControlInitImage;
use crate::X87Stack;
use std::num::NonZeroU32;

#[cfg(test)]
#[path = "owner_refresh/tests.rs"]
mod tests;

/// External objects, calls, and allocation used by Control.dll +0x7a10.
/// All addresses belong to the same 32-bit address space as the owner.
pub trait ControlRefreshHost {
    type Error;

    fn read_word(&mut self, owner: &ControlInitImage, address: u32) -> Result<u32, Self::Error>;
    fn write_word(
        &mut self,
        owner: &mut ControlInitImage,
        address: u32,
        value: u32,
    ) -> Result<(), Self::Error>;
    /// Invoke the scene's +0x20 selector 2 and return its matrix address.
    fn scene_matrix(
        &mut self,
        owner: &mut ControlInitImage,
        receiver: u32,
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error>;
    /// Dispatch a native owner call. The argument is present for +0x2dbd0
    /// and +0x2800. The callback may change the owner or x87 state.
    fn call_owner(
        &mut self,
        owner: &mut ControlInitImage,
        rva: u32,
        argument: Option<u32>,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
    fn allocate(
        &mut self,
        owner: &ControlInitImage,
        bytes: u32,
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error>;
    fn release(
        &mut self,
        owner: &ControlInitImage,
        address: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
    fn notify_flags(
        &mut self,
        owner: &mut ControlInitImage,
        receiver: u32,
        flags: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
}

fn owner_word(address: u32, base: u32) -> Option<usize> {
    let offset = address.wrapping_sub(base) as usize;
    (offset < 0x5c4 && offset & 3 == 0).then_some(offset / 4)
}

fn read<H: ControlRefreshHost>(
    owner: &ControlInitImage,
    base: u32,
    host: &mut H,
    address: u32,
) -> Result<u32, H::Error> {
    match owner_word(address, base) {
        Some(index) => Ok(owner[index]),
        None => host.read_word(owner, address),
    }
}

fn write<H: ControlRefreshHost>(
    owner: &mut ControlInitImage,
    base: u32,
    host: &mut H,
    address: u32,
    value: u32,
) -> Result<(), H::Error> {
    match owner_word(address, base) {
        Some(index) => {
            owner[index] = value;
            Ok(())
        }
        None => host.write_word(owner, address, value),
    }
}

/// Control.dll +0x7830, message 4 with a nonzero argument, from +0x7a10
/// through +0x7bd9. The three matrix copies and history copy use forward
/// word order, including when a host address aliases the owner.
///
/// # Errors
/// A failed host operation leaves earlier stores and calls visible.
pub fn refresh_owner_7830_4_nonzero<H: ControlRefreshHost>(
    owner: &mut ControlInitImage,
    address: NonZeroU32,
    argument: NonZeroU32,
    host: &mut H,
    stack: &mut X87Stack,
) -> Result<(), H::Error> {
    let base = address.get();
    stack.fld_m32(owner[0xe4 / 4]);
    let initialize = stack.fcomp_m32(0) & 0x4000 != 0;
    let enabled = u32::from(owner[0x50 / 4] != 0);
    owner[0xe0 / 4] = (owner[0xe0 / 4] & !0xff) | enabled;
    let scene = owner[0x1c / 4];
    let matrix = host.scene_matrix(owner, scene, stack)?;
    for destination in [0x2e4, 0x2a4] {
        for index in 0..16_u32 {
            let value = read(owner, base, host, matrix.wrapping_add(index * 4))?;
            owner[((destination / 4) + index) as usize] = value;
        }
    }
    stack.fild_m64(i64::from(argument.get()));
    for index in 0..16_u32 {
        let value = read(owner, base, host, matrix.wrapping_add(index * 4))?;
        owner[(0x264 / 4 + index) as usize] = value;
    }
    stack.fld_st(0);
    stack.fsub_m32(0x42c8_0000);
    owner[0xe4 / 4] = stack.fst_m32();
    let adjusted = stack.fst_m32();
    owner[0xec / 4] = stack.fstp_m32();
    owner[0xd8 / 4] = stack.fst_m32();
    owner[0xdc / 4] = stack.fstp_m32();

    host.call_owner(owner, 0x2dbd0, Some(adjusted), stack)?;
    host.call_owner(owner, 0x2dc20, None, stack)?;
    host.call_owner(owner, 0x9ee0, None, stack)?;
    if initialize {
        let length = owner[0x370 / 4];
        let next = length.wrapping_add(1);
        let capacity = (next & !7).wrapping_add(8);
        if capacity > owner[0x374 / 4] {
            let allocated = host.allocate(owner, capacity.wrapping_mul(4), stack)?;
            if allocated != 0 {
                let previous = owner[0x36c / 4];
                if previous != 0 {
                    for index in 0..length {
                        let value = read(
                            owner,
                            base,
                            host,
                            previous.wrapping_add(index.wrapping_mul(4)),
                        )?;
                        write(
                            owner,
                            base,
                            host,
                            allocated.wrapping_add(index.wrapping_mul(4)),
                            value,
                        )?;
                    }
                    host.release(owner, previous, stack)?;
                }
                owner[0x374 / 4] = capacity;
                owner[0x36c / 4] = allocated;
            }
        }
        owner[0x370 / 4] = next;
        let slot = owner[0x36c / 4].wrapping_add(length.wrapping_mul(4));
        let state_index = owner[0xfc / 4];
        write(owner, base, host, slot, state_index)?;
        let index = owner[0xfc / 4];
        let source = if index < owner[0x394 / 4] {
            owner[0x39c / 4].wrapping_add(index.wrapping_mul(0xa0))
        } else {
            base.wrapping_add(0x3ac)
        };
        for word in 0..40_u32 {
            let value = read(owner, base, host, source.wrapping_add(word * 4))?;
            owner[(0x100 / 4 + word) as usize] = value;
        }
        host.call_owner(owner, 0x19df0, None, stack)?;
        host.call_owner(owner, 0x9950, None, stack)?;
        let effects = owner[0x4dc / 4];
        host.call_owner(owner, 0x2800, Some(effects), stack)?;
    } else {
        host.call_owner(owner, 0x19df0, None, stack)?;
    }
    let receiver = owner[0x34 / 4];
    if receiver != 0 {
        let flags = owner[0x104 / 4];
        host.notify_flags(owner, receiver, flags, stack)?;
    }
    Ok(())
}
