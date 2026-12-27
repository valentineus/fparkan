//! Control.dll +0x10ba0, distribution across physical provider rows.

use crate::{control::owner_init::ControlInitImage, X87Stack};
use std::num::NonZeroU32;

const ZERO: u32 = 0;
const C0: u16 = 0x0100;
const C3: u16 = 0x4000;

/// Live memory and calls used by the distribution pass. Addresses are in the
/// owner's 32-bit address space. A call may change the owner, rows or x87.
pub trait PhysicalDistributionHost {
    type Error;

    fn read_byte(&mut self, owner: &ControlInitImage, address: u32) -> Result<u8, Self::Error>;
    fn read_word(&mut self, owner: &ControlInitImage, address: u32) -> Result<u32, Self::Error>;

    /// Owner +0x04, slot +0x0c, selector 3 and the row ordinal.
    fn maximum(
        &mut self,
        owner: &mut ControlInitImage,
        ordinal: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<u32, Self::Error>;
    /// Control +0x10f30 on this owner, with accumulation enabled.
    fn apply_delta(
        &mut self,
        owner: &mut ControlInitImage,
        ordinal: u32,
        delta: u32,
        accumulate: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<(), Self::Error>;
    /// Control +0x11130 on this owner.
    fn cascade(
        &mut self,
        owner: &mut ControlInitImage,
        ordinal: u32,
        effects: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<(), Self::Error>;
}

fn owner_offset(base: NonZeroU32, address: u32) -> Option<usize> {
    let offset = address.wrapping_sub(base.get()) as usize;
    (offset < std::mem::size_of::<ControlInitImage>()).then_some(offset)
}

fn read_byte<H: PhysicalDistributionHost>(
    owner: &ControlInitImage,
    base: NonZeroU32,
    host: &mut H,
    address: u32,
) -> Result<u8, H::Error> {
    match owner_offset(base, address) {
        Some(offset) => Ok((owner[offset / 4] >> ((offset & 3) * 8)) as u8),
        None => host.read_byte(owner, address),
    }
}

fn read_word<H: PhysicalDistributionHost>(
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

fn row_address(owner: &ControlInitImage, offset: u32) -> u32 {
    owner[0x55c / 4].wrapping_add(offset)
}

/// Control.dll RVA 0x10ba0. The low bytes of `mode` and `revive` select the
/// sequential pass and replenishment of exhausted rows respectively.
///
/// # Errors
/// A failed host access or callback retains all preceding effects.
pub fn distribute_physical_amount_10ba0<H: PhysicalDistributionHost>(
    owner: &mut ControlInitImage,
    base: NonZeroU32,
    delta: u32,
    mode: u32,
    revive: u32,
    host: &mut H,
    stack: &mut X87Stack,
    errno: &mut u32,
) -> Result<(), H::Error> {
    if read_byte(owner, base, host, base.get().wrapping_add(0x618))? != 0 {
        return Ok(());
    }
    stack.fld_m32(delta);
    if stack.fcomp_m32(ZERO) & C3 != 0 {
        return Ok(());
    }
    stack.fld_m32(delta);
    let direction = stack.fcomp_m32(ZERO);
    let aggregate = owner[0x590 / 4];
    let mut capacity = ZERO;
    let bounded = if direction & (C0 | C3) == 0 {
        if revive as u8 != 0 {
            stack.fld_m32(owner[0x58c / 4]);
            stack.fsub_m32(owner[0x590 / 4]);
            capacity = stack.fstp_m32();
        } else {
            let mut ordinal = 0_u32;
            let mut offset = 0_u32;
            while ordinal < owner[0x560 / 4] {
                let row = row_address(owner, offset);
                if read_byte(owner, base, host, row.wrapping_add(0x28))? & 0x10 == 0 {
                    let maximum = host.maximum(owner, ordinal, stack, errno)?;
                    let amount = read_word(owner, base, host, row.wrapping_add(8))?;
                    stack.fld_m32(maximum);
                    stack.fsub_m32(amount);
                    stack.fadd_m32(capacity);
                    capacity = stack.fstp_m32();
                }
                ordinal = ordinal.wrapping_add(1);
                offset = offset.wrapping_add(0x2c);
            }
        }
        stack.fld_m32(capacity);
        if stack.fcomp_m32(delta) & C0 != 0 {
            capacity
        } else {
            delta
        }
    } else {
        stack.fld_m32(owner[0x590 / 4]);
        stack.fchs();
        capacity = stack.fst_m32();
        if stack.fcomp_m32(delta) & (C0 | C3) == 0 {
            capacity
        } else {
            delta
        }
    };

    // Keep the adjusted aggregate on the x87 stack until the native subtraction.
    stack.fld_m32(aggregate);
    stack.fadd_m32(bounded);
    stack.fld_m32(capacity);
    if stack.fcomp_m32(ZERO) & C3 != 0 {
        stack.fstp_st0();
        return Ok(());
    }

    if mode as u8 == 0 {
        stack.fsub_m32(aggregate);
        stack.fdiv_m32(capacity);
        let ratio = stack.fstp_m32();
        stack.fld_m32(delta);
        let positive = stack.fcomp_m32(ZERO) & (C0 | C3) == 0;
        let mut ordinal = 0_u32;
        let mut offset = 0_u32;
        while ordinal < owner[0x560 / 4] {
            let row = row_address(owner, offset);
            if !positive
                || revive as u8 != 0
                || read_byte(owner, base, host, row.wrapping_add(0x28))? & 0x10 == 0
            {
                if positive {
                    let maximum = host.maximum(owner, ordinal, stack, errno)?;
                    let amount = read_word(owner, base, host, row.wrapping_add(8))?;
                    stack.fld_m32(maximum);
                    stack.fsub_m32(amount);
                    stack.fmul_m32(ratio);
                } else {
                    let amount = read_word(owner, base, host, row.wrapping_add(8))?;
                    stack.fld_m32(ratio);
                    stack.fmul_m32(amount);
                    stack.fchs();
                }
                let change = stack.fstp_m32();
                host.apply_delta(owner, ordinal, change, 1, stack, errno)?;
            }
            ordinal = ordinal.wrapping_add(1);
            offset = offset.wrapping_add(0x2c);
        }
    } else {
        stack.fstp_st0();
        stack.fld_m32(delta);
        let positive = stack.fcomp_m32(ZERO) & (C0 | C3) == 0;
        let mut remaining = delta;
        if positive {
            let mut ordinal = 0_u32;
            let mut offset = 0_u32;
            while ordinal < owner[0x560 / 4] {
                stack.fld_m32(remaining);
                if stack.fcomp_m32(ZERO) & (C0 | C3) != 0 {
                    break;
                }
                let row = row_address(owner, offset);
                if revive as u8 != 0
                    || read_byte(owner, base, host, row.wrapping_add(0x28))? & 0x10 == 0
                {
                    let maximum = host.maximum(owner, ordinal, stack, errno)?;
                    let amount = read_word(owner, base, host, row.wrapping_add(8))?;
                    stack.fld_m32(maximum);
                    stack.fsub_m32(amount);
                    let free = stack.fst_m32();
                    let selected = if stack.fcomp_m32(remaining) & C0 != 0 {
                        free
                    } else {
                        remaining
                    };
                    host.apply_delta(owner, ordinal, selected, 1, stack, errno)?;
                    stack.fld_m32(remaining);
                    stack.fsub_m32(selected);
                    remaining = stack.fstp_m32();
                }
                ordinal = ordinal.wrapping_add(1);
                offset = offset.wrapping_add(0x2c);
            }
        } else {
            let mut ordinal = owner[0x560 / 4].wrapping_sub(1);
            let mut offset = ordinal.wrapping_mul(0x2c);
            while ordinal != u32::MAX {
                stack.fld_m32(remaining);
                if stack.fcomp_m32(ZERO) & C0 == 0 {
                    break;
                }
                stack.fld_m32(remaining);
                stack.fchs();
                let requested = stack.fstp_m32();
                let row = row_address(owner, offset);
                let amount = read_word(owner, base, host, row.wrapping_add(8))?;
                stack.fld_m32(amount);
                let selected = if stack.fcomp_m32(requested) & C0 != 0 {
                    amount
                } else {
                    requested
                };
                stack.fld_m32(selected);
                stack.fchs();
                let change = stack.fstp_m32();
                host.apply_delta(owner, ordinal, change, 1, stack, errno)?;
                stack.fld_m32(selected);
                stack.fadd_m32(remaining);
                remaining = stack.fstp_m32();
                ordinal = ordinal.wrapping_sub(1);
                offset = offset.wrapping_sub(0x2c);
            }
        }
    }
    host.cascade(owner, 0, 1, stack, errno)
}

#[cfg(test)]
#[path = "physical_distribution/tests.rs"]
mod tests;
