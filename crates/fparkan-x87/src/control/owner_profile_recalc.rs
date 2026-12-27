//! Control.dll owner profile recalculation, using the same owner and rows as
//! the message 4 initialization and subsequent updates.

use super::owner_init::ControlInitImage;
use crate::X87Stack;

#[cfg(test)]
#[path = "owner_profile_recalc/tests.rs"]
mod tests;

/// The external 32-bit address space and the owner's virtual interfaces.
/// Calls may change the owner, the address space, and the x87 state. The
/// output slice represents the caller's local storage and may be left alone.
pub trait ControlProfileHost {
    type Error;

    fn read_word(
        &mut self,
        owner: &ControlInitImage,
        address: u32,
        offset: u32,
    ) -> Result<u32, Self::Error>;
    fn write_word(
        &mut self,
        owner: &mut ControlInitImage,
        address: u32,
        offset: u32,
        value: u32,
    ) -> Result<(), Self::Error>;
    fn call(
        &mut self,
        owner: &mut ControlInitImage,
        receiver: u32,
        slot: u32,
        arguments: &[u32],
        output: &mut [u32],
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error>;
}

fn add(stack: &mut X87Stack, left: u32, right: u32) -> u32 {
    stack.fld_m32(left);
    stack.fadd_m32(right);
    stack.fstp_m32()
}

fn row_address(owner: &ControlInitImage, byte_offset: u32) -> u32 {
    owner[0x55c / 4].wrapping_add(byte_offset)
}

/// Control.dll RVA 0xf940. The row address is captured before the virtual
/// calls. The row count and interface are read again at the native boundaries.
pub fn initialize_rows_f940<H: ControlProfileHost>(
    owner: &mut ControlInitImage,
    owner_address: u32,
    host: &mut H,
    stack: &mut X87Stack,
) -> Result<(), H::Error> {
    owner[0x590 / 4] = 0;
    let mut index = 0_u32;
    let mut offset = 0_u32;
    while index < owner[0x560 / 4] {
        let row = row_address(owner, offset);
        let mut pointer = [0];
        host.call(
            owner,
            owner[0x20 / 4],
            0xc,
            &[index, 0xd],
            &mut pointer,
            stack,
        )?;
        let value = host.read_word(owner, pointer[0], 0)?;
        host.write_word(owner, row, 4, value)?;

        let mut flags_pointer = [0];
        let mut sample = [0];
        host.call(
            owner,
            owner[0x20 / 4],
            0xc,
            &[index, 0xe],
            &mut flags_pointer,
            stack,
        )?;
        for (mask, bit) in [(0x200, 1), (0x100, 2), (0x400, 4), (1, 8)] {
            let flags = host.read_word(owner, flags_pointer[0], 0)?;
            if flags & mask != 0 && (mask != 1 || flags & 0x80 == 0) {
                let previous = host.read_word(owner, row, 0x28)?;
                host.write_word(owner, row, 0x28, previous | bit)?;
            }
        }
        host.write_word(owner, row, 0x18, 0)?;
        let result = host.call(owner, owner[0x20 / 4], 0x48, &[index], &mut [], stack)?;
        host.write_word(owner, row, 0x1c, if result == 0 { 1 } else { result })?;

        host.call(
            owner,
            owner_address.wrapping_add(4),
            0xc,
            &[index, 3],
            &mut sample,
            stack,
        )?;
        host.write_word(owner, row, 8, sample[0])?;
        host.write_word(owner, row, 0xc, sample[0])?;
        host.write_word(owner, row, 0x14, 0x3f80_0000)?;
        owner[0x590 / 4] = add(stack, sample[0], owner[0x590 / 4]);
        host.call(
            owner,
            owner[0x20 / 4],
            0x34,
            &[index, 0x200, 0x3f80_0000],
            &mut [],
            stack,
        )?;
        index = index.wrapping_add(1);
        offset = offset.wrapping_add(0x2c);
    }
    owner[0x58c / 4] = owner[0x590 / 4];
    stack.fld_m32(owner[0x590 / 4]);
    owner[0x594 / 4] = stack.fst_m32();
    stack.fmul_m32(if owner[0x50 / 4] == 10 {
        0x3e99_999a
    } else {
        0x3e4c_cccd
    });
    owner[0x594 / 4] = stack.fstp_m32();
    Ok(())
}

/// Control.dll RVA 0xfac0. The provider supplies the active row range before
/// the row walk and the optional auxiliary contributions afterward.
pub fn distribute_rows_fac0<H: ControlProfileHost>(
    owner: &mut ControlInitImage,
    host: &mut H,
    stack: &mut X87Stack,
) -> Result<(), H::Error> {
    owner[0x530 / 4] = 0;
    owner[0x534 / 4] = 0;
    owner[0x538 / 4] = 0;
    owner[0x4d8 / 4] = host.read_word(owner, owner[0x46c / 4], 0x68)?;
    if owner[0x20 / 4] == 0 {
        return Ok(());
    }
    let start = host.call(owner, owner[0x20 / 4], 0x38, &[0], &mut [], stack)?;
    let count = host.call(owner, owner[0x20 / 4], 0x3c, &[0], &mut [], stack)?;
    let mut index = 0_u32;
    let mut offset = 0_u32;
    while index < owner[0x560 / 4] {
        let row = row_address(owner, offset);
        let mut pointer = [0];
        host.call(
            owner,
            owner[0x20 / 4],
            0xc,
            &[index, 0x10],
            &mut pointer,
            stack,
        )?;
        let value = host.read_word(owner, pointer[0], 0)?;
        owner[0x534 / 4] = add(stack, value, owner[0x534 / 4]);
        let source = host.read_word(owner, row, 0)?;
        let source_value = host.read_word(owner, source, 8)?;
        stack.fld_m32(source_value);
        stack.fmul_m32(value);
        let product = stack.fstp_m32();
        host.write_word(owner, row, 0x20, product)?;
        if count != 0 && index >= start && index < start.wrapping_add(count) {
            owner[0x4d8 / 4] = add(stack, product, owner[0x4d8 / 4]);
        }
        host.call(
            owner,
            owner[0x20 / 4],
            0xc,
            &[index, 0xf],
            &mut pointer,
            stack,
        )?;
        let value = host.read_word(owner, pointer[0], 0)?;
        owner[0x530 / 4] = add(stack, value, owner[0x530 / 4]);
        let adjustment = owner[0x5b4 / 4];
        if adjustment != 0 {
            let factor = host.read_word(owner, adjustment, 0xc)?;
            let previous = host.read_word(owner, row, 0x20)?;
            stack.fld_m32(factor);
            stack.fmul_m32(value);
            stack.fadd_m32(previous);
            let adjusted = stack.fstp_m32();
            host.write_word(owner, row, 0x20, adjusted)?;
        }
        let adjusted = host.read_word(owner, row, 0x20)?;
        owner[0x538 / 4] = add(stack, adjusted, owner[0x538 / 4]);
        index = index.wrapping_add(1);
        offset = offset.wrapping_add(0x2c);
    }
    if owner[0x38 / 4] != 0 {
        let mut index = host.call(owner, owner[0x38 / 4], 0xc, &[], &mut [], stack)?;
        while index != 0 {
            index = index.wrapping_sub(1);
            let mut row_index = [0];
            let found = host.call(
                owner,
                owner[0x38 / 4],
                0x18,
                &[index, 0x200],
                &mut row_index,
                stack,
            )?;
            if found as u8 != 0 {
                let mut value = [0];
                let found = host.call(
                    owner,
                    owner[0x38 / 4],
                    0x18,
                    &[index, 0x100],
                    &mut value,
                    stack,
                )?;
                if found as u8 != 0 {
                    let row = row_address(owner, row_index[0].wrapping_mul(0x2c));
                    let previous = host.read_word(owner, row, 0x20)?;
                    let adjusted = add(stack, value[0], previous);
                    host.write_word(owner, row, 0x20, adjusted)?;
                    owner[0x538 / 4] = add(stack, value[0], owner[0x538 / 4]);
                }
            }
        }
    }
    stack.fld_m32(owner[0x4d8 / 4]);
    stack.fsub_m32(owner[0x538 / 4]);
    let difference = stack.fstp_m32();
    stack.fld_m32(0);
    let status = stack.fcomp_m32(difference);
    owner[0x4d8 / 4] = if status & 0x4100 != 0 { difference } else { 0 };
    Ok(())
}

/// Control.dll RVA 0xfca0. The source profile is read through owner +0x46c.
/// The calculated profile occupies owner +0x470..+0x4d8.
pub fn scale_profile_fca0<H: ControlProfileHost>(
    owner: &mut ControlInitImage,
    host: &mut H,
    stack: &mut X87Stack,
) -> Result<(), H::Error> {
    if owner[0x50 / 4] == 9 {
        return Ok(());
    }
    let mut sum = 0;
    if owner[0x38 / 4] != 0 {
        let mut index = host.call(owner, owner[0x38 / 4], 0xc, &[], &mut [], stack)?;
        let mut output = [0];
        loop {
            index = index.wrapping_sub(1);
            if index == u32::MAX {
                break;
            }
            let kind = host.call(owner, owner[0x38 / 4], 0x20, &[index], &mut [], stack)?;
            if kind == 5 {
                let found = host.call(
                    owner,
                    owner[0x38 / 4],
                    0x18,
                    &[index, 0xe00],
                    &mut output,
                    stack,
                )?;
                if found as u8 != 0 {
                    sum = add(stack, output[0], sum);
                }
            }
        }
    }

    let profile = owner[0x46c / 4];
    stack.fld_m32(owner[0x358 / 4]);
    stack.fadd_m32(owner[0x354 / 4]);
    stack.fmul_m32(0x3f00_0000);
    stack.fmul_m32(sum);
    stack.fld_m32(owner[0x4d8 / 4]);
    stack.fdiv_m32(host.read_word(owner, profile, 0x68)?);
    stack.fld_st(0);
    stack.fadd_m32(0x3f80_0000);
    stack.fmul_m32(0x3f00_0000);
    let factor_a = stack.fstp_m32();
    stack.fmul_m32(0x3f40_0000);
    stack.fadd_m32(0x3e80_0000);
    let factor_b = stack.fstp_m32();

    stack.fld_m32(owner[0x1a8 / 4]);
    stack.fld_st(0);
    stack.fmul_m32(host.read_word(owner, profile, 0x18)?);
    let first = stack.fstp_m32();
    stack.fld_st(0);
    stack.fmul_m32(host.read_word(owner, profile, 0x1c)?);
    let second = stack.fstp_m32();
    stack.fmul_m32(host.read_word(owner, profile, 0x20)?);
    stack.fld_m32(first);
    stack.fmul_st0_st2();
    let first = stack.fstp_m32();
    stack.fld_m32(second);
    stack.fmul_st0_st2();
    let second = stack.fstp_m32();
    stack.fmul_st0_st1();
    stack.fld_m32(first);
    stack.fmul_m32(factor_a);
    let first = stack.fstp_m32();
    stack.fld_m32(second);
    stack.fmul_m32(factor_a);
    owner[0x488 / 4] = first;
    let second = stack.fstp_m32();
    owner[0x48c / 4] = second;
    stack.fmul_m32(factor_a);
    owner[0x490 / 4] = stack.fstp_m32();

    stack.fld_st(0);
    stack.fmul_m32(host.read_word(owner, profile, 0x24)?);
    let first = stack.fstp_m32();
    stack.fld_st(0);
    stack.fmul_m32(host.read_word(owner, profile, 0x28)?);
    let second = stack.fstp_m32();
    stack.fmul_m32(host.read_word(owner, profile, 0x2c)?);
    stack.fld_m32(first);
    stack.fmul_m32(factor_b);
    let first = stack.fstp_m32();
    stack.fld_m32(second);
    stack.fmul_m32(factor_b);
    let second = stack.fstp_m32();
    stack.fmul_m32(factor_b);
    stack.fld_m32(first);
    stack.fadd_st0_st(0);
    let first = stack.fstp_m32();
    stack.fld_m32(second);
    stack.fadd_st0_st(0);
    owner[0x494 / 4] = first;
    let second = stack.fstp_m32();
    stack.fadd_st0_st(0);
    owner[0x498 / 4] = second;
    owner[0x49c / 4] = stack.fstp_m32();

    for index in 0..3 {
        stack.fld_m32(host.read_word(owner, profile, index * 4)?);
        stack.fadd_st0_st(0);
        let value = stack.fstp_m32();
        owner[(0x470 / 4 + index) as usize] = value;
    }
    for index in 0..3 {
        let slot = (0x488 / 4 + index) as usize;
        let candidate = owner[slot];
        stack.fld_m32(candidate);
        stack.fcomp_m32(0);
        stack.fld_m32(candidate);
        if stack.status & 0x0100 != 0 {
            stack.fchs();
        }
        let cap = host.read_word(owner, profile, 0x18 + index * 4)?;
        let status = stack.fcomp_m32(cap);
        if status & 0x4100 == 0 {
            stack.fld_m32(candidate);
            let sign = stack.fcomp_m32(0);
            stack.fld_m32(cap);
            if sign & 0x0100 != 0 {
                stack.fchs();
            }
            owner[slot] = stack.fstp_m32();
        }
    }
    Ok(())
}
