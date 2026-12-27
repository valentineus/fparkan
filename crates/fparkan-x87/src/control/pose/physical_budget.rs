//! Control.dll's shared device-resource budget pass.

use crate::{control::owner_init::ControlInitImage, X87Stack};
use std::num::NonZeroU32;

const ZERO: u32 = 0;
const ONE: u32 = 0x3f80_0000;
const INVERSE_THRESHOLD: u32 = 0x38d1_b717;
const C0_C3: u16 = 0x4100;
const C3: u16 = 0x4000;

/// The live address space and virtual calls used by +0x2d340 and +0x2dca0.
/// The scratch words are the shared Control.dll cells at +0x486cc.
pub trait PhysicalBudgetHost {
    type Error;

    fn read_word(&mut self, owner: &ControlInitImage, address: u32) -> Result<u32, Self::Error>;
    fn write_word(
        &mut self,
        owner: &mut ControlInitImage,
        address: u32,
        value: u32,
    ) -> Result<(), Self::Error>;

    /// Device slot +0x14 leaves its extended result on the x87 stack.
    fn rate(
        &mut self,
        owner: &mut ControlInitImage,
        device: u32,
        seconds: u32,
        scratch: &mut [u32; 6],
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;

    /// Owner +0x0c slot +0x24 receives the ordinal in EDX.
    fn category(
        &mut self,
        owner: &mut ControlInitImage,
        ordinal: u32,
        scratch: &mut [u32; 6],
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error>;

    /// Device slot +0x18 receives seconds followed by allocation.
    fn apply(
        &mut self,
        owner: &mut ControlInitImage,
        device: u32,
        seconds: u32,
        allocation: u32,
        scratch: &mut [u32; 6],
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
}

#[derive(Debug, PartialEq, Eq)]
pub enum PhysicalBudgetError<E> {
    Host(E),
    /// The native category indexes a six-word table without a bounds check.
    Category(u32),
}

fn read<H: PhysicalBudgetHost>(
    owner: &ControlInitImage,
    base: NonZeroU32,
    host: &mut H,
    address: u32,
) -> Result<u32, PhysicalBudgetError<H::Error>> {
    let offset = address.wrapping_sub(base.get());
    if offset & 3 == 0 && (offset as usize) < std::mem::size_of::<ControlInitImage>() {
        Ok(owner[offset as usize / 4])
    } else {
        host.read_word(owner, address)
            .map_err(PhysicalBudgetError::Host)
    }
}

fn device<H: PhysicalBudgetHost>(
    owner: &ControlInitImage,
    base: NonZeroU32,
    host: &mut H,
    ordinal: u32,
) -> Result<u32, PhysicalBudgetError<H::Error>> {
    read(
        owner,
        base,
        host,
        owner[0x5bc / 4].wrapping_add(ordinal.wrapping_mul(4)),
    )
}

fn category<H: PhysicalBudgetHost>(
    owner: &mut ControlInitImage,
    ordinal: u32,
    scratch: &mut [u32; 6],
    stack: &mut X87Stack,
    host: &mut H,
) -> Result<usize, PhysicalBudgetError<H::Error>> {
    let index = host
        .category(owner, ordinal, scratch, stack)
        .map_err(PhysicalBudgetError::Host)?;
    if index < 6 {
        Ok(index as usize)
    } else {
        Err(PhysicalBudgetError::Category(index))
    }
}

// Control.dll +0x2dca0. The returned remainder stays in ST(0).
fn distribute<H: PhysicalBudgetHost>(
    owner: &mut ControlInitImage,
    base: NonZeroU32,
    mask: u32,
    budget: u32,
    seconds: u32,
    scratch: &mut [u32; 6],
    stack: &mut X87Stack,
    host: &mut H,
) -> Result<(), PhysicalBudgetError<H::Error>> {
    stack.fld_m32(ZERO);
    for (index, &value) in scratch.iter().enumerate() {
        if mask & (1 << index) != 0 {
            stack.fsub_m32(value);
        }
    }
    if stack.fcom_m32(ZERO) & C3 != 0 {
        stack.fstp_st0();
        stack.fld_m32(budget);
        return Ok(());
    }
    stack.fld_m32(budget);
    stack.fdiv_st0_st1();
    let ratio = stack.fstp_m32();
    stack.fld_m32(ONE);
    let allocation = if stack.fcomp_m32(ratio) & 0x0100 != 0 {
        ONE
    } else {
        ratio
    };
    stack.fld_m32(allocation);
    stack.fmul_st0_st1();
    let spent = stack.fstp_m32();
    stack.fstp_st0();
    for (index, value) in scratch.iter_mut().enumerate() {
        if mask & (1 << index) != 0 {
            stack.fld_m32(allocation);
            stack.fmul_m32(*value);
            *value = stack.fstp_m32();
        }
    }
    let mut ordinal = 0;
    while ordinal < owner[0x5c0 / 4] {
        let index = category(owner, ordinal, scratch, stack, host)?;
        if mask & (1 << index) != 0 {
            let address = device(owner, base, host, ordinal)?;
            host.apply(owner, address, seconds, allocation, scratch, stack)
                .map_err(PhysicalBudgetError::Host)?;
        }
        ordinal = ordinal.wrapping_add(1);
    }
    stack.fld_m32(budget);
    stack.fsub_m32(spent);
    Ok(())
}

/// Control.dll RVA 0x2d340. `base` identifies the same owner as the addresses
/// returned by the device table. `scratch` is shared across owners and calls.
///
/// # Errors
/// A failed access or callback preserves the writes and x87 effects already made.
#[allow(clippy::too_many_arguments)]
pub fn update_physical_budget_2d340<H: PhysicalBudgetHost>(
    owner: &mut ControlInitImage,
    base: NonZeroU32,
    seconds: u32,
    scratch: &mut [u32; 6],
    stack: &mut X87Stack,
    host: &mut H,
) -> Result<(), PhysicalBudgetError<H::Error>> {
    scratch.fill(0);
    let mut positive = ZERO;
    let mut ordinal = 0;
    while ordinal < owner[0x5c0 / 4] {
        let address = device(owner, base, host, ordinal)?;
        host.rate(owner, address, seconds, scratch, stack)
            .map_err(PhysicalBudgetError::Host)?;
        let rate = stack.fst_m32();
        if stack.fcomp_m32(ZERO) & C0_C3 == 0 {
            stack.fld_m32(rate);
            stack.fadd_m32(positive);
            positive = stack.fstp_m32();
        }
        let index = category(owner, ordinal, scratch, stack, host)?;
        stack.fld_m32(rate);
        stack.fadd_m32(scratch[index]);
        scratch[index] = stack.fstp_m32();
        ordinal = ordinal.wrapping_add(1);
    }
    let mut budget = positive;
    for mask in [8, 1, 0x24, 0x10] {
        distribute(owner, base, mask, budget, seconds, scratch, stack, host)?;
        if mask == 0x10 {
            stack.fsub_m32(positive);
        }
        budget = stack.fstp_m32();
    }
    distribute(owner, base, 2, budget, seconds, scratch, stack, host)?;
    stack.fstp_st0();
    stack.fld_m32(ZERO);
    stack.fld_m32(seconds);
    if stack.fcomp_m32(INVERSE_THRESHOLD) & C0_C3 == 0 {
        stack.fstp_st0();
        stack.fld_m32(ONE);
        stack.fdiv_m32(seconds);
    }
    for (offset, a, b) in [(0x5dc_u32, 2, 5), (0x5e0, 4, 3)] {
        stack.fld_m32(scratch[a]);
        stack.fadd_m32(scratch[b]);
        stack.fadd_m32(scratch[0]);
        stack.fmul_st0_st1();
        stack.fchs();
        let value = stack.fstp_m32();
        host.write_word(owner, base.get().wrapping_add(offset), value)
            .map_err(PhysicalBudgetError::Host)?;
    }
    stack.fstp_st0();
    Ok(())
}

#[cfg(test)]
mod tests;
