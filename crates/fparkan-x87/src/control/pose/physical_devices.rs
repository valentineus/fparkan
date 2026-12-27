//! Control.dll +0x12a40, the physical tick's device budget pass.

use crate::{control::owner_init::ControlInitImage, X87Stack};
use std::num::NonZeroU32;

const ZERO: u32 = 0;
const ONE: u32 = 0x3f80_0000;
const HALF: u32 = 0x3f00_0000;
// Control.dll +0x424b0 is initialized to this value by +0x63d9.
const DAMAGE_RATE: u32 = 0x3dcc_cccd;
const C0: u16 = 0x0100;
const C0_C3: u16 = 0x4100;

/// Calls to other Control routines made by +0x12a40. The receiver is the same
/// live owner, and a call may change its fields, backing rows and x87 state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhysicalDeviceCall {
    Distribute {
        delta: u32,
        mode: u32,
        accumulate: u32,
    },
    Clear {
        selector: u32,
    },
    Cascade {
        ordinal: u32,
        effects: u32,
    },
    Recalculate,
}

/// External address space and calls used by the device budget pass.
pub trait PhysicalDeviceHost {
    type Error;

    fn read_byte(&mut self, owner: &ControlInitImage, address: u32) -> Result<u8, Self::Error>;
    fn read_word(&mut self, owner: &ControlInitImage, address: u32) -> Result<u32, Self::Error>;

    /// +0x10ba0, +0x2800, +0x11130 or +0xfca0 on the same owner.
    fn owner_call(
        &mut self,
        owner: &mut ControlInitImage,
        call: PhysicalDeviceCall,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;

    /// The optional interface's +0x0c slot.
    fn interface_count(
        &mut self,
        owner: &mut ControlInitImage,
        receiver: u32,
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error>;
    /// The interface's +0x20 slot receives the index in EDX.
    fn interface_kind(
        &mut self,
        owner: &mut ControlInitImage,
        receiver: u32,
        index: u32,
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error>;
    /// The +0x1c slot receives EDX, 0x600 and a pointer to an initially zero word.
    fn interface_notify(
        &mut self,
        owner: &mut ControlInitImage,
        receiver: u32,
        index: u32,
        selector: u32,
        output: &mut u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
}

fn byte(owner: &ControlInitImage, offset: usize) -> u8 {
    (owner[offset / 4] >> ((offset & 3) * 8)) as u8
}

fn set_byte(owner: &mut ControlInitImage, offset: usize, value: u8) {
    let shift = (offset & 3) * 8;
    let word = &mut owner[offset / 4];
    *word = (*word & !(0xff << shift)) | (u32::from(value) << shift);
}

fn owner_offset(base: NonZeroU32, address: u32) -> Option<usize> {
    let offset = address.wrapping_sub(base.get()) as usize;
    (offset < std::mem::size_of::<ControlInitImage>()).then_some(offset)
}

fn read_byte<H: PhysicalDeviceHost>(
    owner: &ControlInitImage,
    base: NonZeroU32,
    host: &mut H,
    address: u32,
) -> Result<u8, H::Error> {
    match owner_offset(base, address) {
        Some(offset) => Ok(byte(owner, offset)),
        None => host.read_byte(owner, address),
    }
}

fn read_word<H: PhysicalDeviceHost>(
    owner: &ControlInitImage,
    base: NonZeroU32,
    host: &mut H,
    address: u32,
) -> Result<u32, H::Error> {
    match owner_offset(base, address) {
        Some(offset) if offset + 4 <= std::mem::size_of::<ControlInitImage>() => {
            let shift = (offset & 3) * 8;
            let word = owner[offset / 4];
            Ok(if shift == 0 {
                word
            } else {
                (word >> shift) | (owner[offset / 4 + 1] << (32 - shift))
            })
        }
        _ => host.read_word(owner, address),
    }
}

/// Control.dll RVA 0x12a40. `seconds` is the binary32 argument from +0xbcf0.
/// `base` identifies the owner in the same address space as its row pointers.
///
/// # Errors
/// A failed host access or call leaves earlier writes and x87 effects visible.
pub fn update_physical_devices_12a40<H: PhysicalDeviceHost>(
    owner: &mut ControlInitImage,
    base: NonZeroU32,
    seconds: u32,
    host: &mut H,
    stack: &mut X87Stack,
) -> Result<(), H::Error> {
    if byte(owner, 0x5b0) != 0 {
        return Ok(());
    }

    stack.fld_m32(owner[0x1a4 / 4]);
    if stack.fcomp_m32(ZERO) & C0_C3 == 0 && owner[0x50 / 4] == 4 {
        stack.fld_m32(seconds);
        stack.fmul_m32(owner[0x1a4 / 4]);
        stack.fchs();
        let delta = stack.fstp_m32();
        host.owner_call(
            owner,
            PhysicalDeviceCall::Distribute {
                delta,
                mode: 0,
                accumulate: 0,
            },
            stack,
        )?;
    }
    if byte(owner, 0x598) == 0 {
        return Ok(());
    }

    stack.fld_m32(ZERO);
    set_byte(owner, 0x598, 0);
    let count = owner[0x560 / 4];
    let mut selected = ZERO;
    let mut row = owner[0x55c / 4];
    for _ in 0..count {
        let device = read_word(owner, base, host, row)?;
        if read_byte(owner, base, host, device)? & 0x70 != 0 {
            stack.fadd_m32(read_word(owner, base, host, row.wrapping_add(0x14))?);
            stack.fld_m32(selected);
            stack.fadd_m32(ONE);
            selected = stack.fstp_m32();
        }
        row = row.wrapping_add(0x2c);
    }

    // ST(0) holds the unrounded sum of the selected rows.
    let have_selected = if count != 0 {
        stack.fld_m32(selected);
        stack.fcomp_m32(ONE) & C0_C3 == 0
    } else {
        false
    };
    let use_baseline = if have_selected {
        stack.fld_m32(selected);
        stack.fmul_m32(HALF);
        stack.fsub_m32(ONE);
        stack.fxch(1);
        stack.fcompp() & C0_C3 != 0
    } else {
        stack.fstp_st0();
        stack.fld_m32(owner[0x590 / 4]);
        stack.fcomp_m32(owner[0x594 / 4]) & C0 != 0
    };

    if use_baseline {
        if byte(owner, 0x386) == 0 {
            let selector = owner[0x4f4 / 4];
            host.owner_call(owner, PhysicalDeviceCall::Clear { selector }, stack)?;
            set_byte(owner, 0x386, 1);
            owner[0x594 / 4] = owner[0x590 / 4];
        }

        stack.fld_m32(DAMAGE_RATE);
        stack.fmul_m32(owner[0x594 / 4]);
        stack.fmul_m32(seconds);
        stack.fchs();
        let delta = stack.fstp_m32();
        host.owner_call(
            owner,
            PhysicalDeviceCall::Distribute {
                delta,
                mode: 1,
                accumulate: 0,
            },
            stack,
        )?;
        if byte(owner, 0x598) != 0 {
            host.owner_call(
                owner,
                PhysicalDeviceCall::Cascade {
                    ordinal: 0,
                    effects: 1,
                },
                stack,
            )?;
        }
        let receiver = owner[0x38 / 4];
        if receiver != 0 {
            let mut index = host.interface_count(owner, receiver, stack)?;
            loop {
                index = index.wrapping_sub(1);
                if index == u32::MAX {
                    break;
                }
                let receiver = owner[0x38 / 4];
                if host.interface_kind(owner, receiver, index, stack)? == 15 {
                    let receiver = owner[0x38 / 4];
                    let mut output = ZERO;
                    host.interface_notify(owner, receiver, index, 0x600, &mut output, stack)?;
                }
            }
        }
    } else if byte(owner, 0x386) != 0 {
        let selector = owner[0x4f8 / 4];
        host.owner_call(owner, PhysicalDeviceCall::Clear { selector }, stack)?;
        set_byte(owner, 0x386, 0);
    }

    stack.fld_m32(owner[0x590 / 4]);
    stack.fdiv_m32(owner[0x58c / 4]);
    owner[0x588 / 4] = stack.fstp_m32();

    stack.fld_m32(selected);
    if stack.fcomp_m32(ZERO) & C0_C3 == 0 {
        // These four accumulators stay on the x87 stack until the native stores.
        stack.fld_m32(ZERO);
        stack.fld_m32(ZERO);
        let count = owner[0x560 / 4];
        if count != 0 {
            stack.fld_m32(ZERO);
            stack.fld_m32(ZERO);
            let mut row = owner[0x55c / 4];
            for _ in 0..count {
                let device = read_word(owner, base, host, row)?;
                let flags = read_word(owner, base, host, device)?;
                if flags & 0x20 != 0 {
                    stack.fxch(1);
                    stack.fadd_m32(read_word(owner, base, host, row.wrapping_add(0x14))?);
                    stack.fxch(1);
                    stack.fadd_m32(ONE);
                }
                if flags & 0x40 != 0 {
                    stack.fxch(2);
                    stack.fadd_m32(read_word(owner, base, host, row.wrapping_add(0x14))?);
                    stack.fxch(2);
                    stack.fxch(3);
                    stack.fadd_m32(ONE);
                    stack.fxch(3);
                }
                row = row.wrapping_add(0x2c);
            }

            if stack.fcom_m32(ZERO) & C0_C3 == 0 {
                stack.fxch(1);
                stack.fdiv_st0_st1();
                owner[0x354 / 4] = stack.fstp_m32();
            } else {
                stack.fstp_st0();
            }
            stack.fstp_st0();
            stack.fld_st(1);
            if stack.fcomp_m32(ZERO) & C0_C3 == 0 {
                stack.fdiv_st0_st1();
                owner[0x358 / 4] = stack.fstp_m32();
                stack.fstp_st0();
                return host.owner_call(owner, PhysicalDeviceCall::Recalculate, stack);
            }
        }
        stack.fstp_st0();
        stack.fstp_st0();
    }
    host.owner_call(owner, PhysicalDeviceCall::Recalculate, stack)
}

#[cfg(test)]
mod tests;
