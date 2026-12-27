//! Control.dll +0xff00, the shield part of a damage record.

use crate::X87Stack;

const C0: u16 = 0x0100;
const C3: u16 = 0x4000;

/// Live owner, record and receiver operations used by +0xff00.
/// Addresses are 32-bit tokens. Callbacks may change the addressed storage.
pub trait ShieldAbsorbHost {
    type Error;

    fn read_word(&mut self, address: u32) -> Result<u32, Self::Error>;
    fn write_word(&mut self, address: u32, value: u32) -> Result<(), Self::Error>;

    /// Scene slot +0x24.
    fn scene_id(&mut self, receiver: u32, stack: &mut X87Stack) -> Result<u32, Self::Error>;
    /// Shield slot +0x30, selector 2, writes the four-word position.
    fn position(
        &mut self,
        receiver: u32,
        selector: u32,
        output: &mut [u32; 4],
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
    /// Shield slot +0x34, selector 0.
    fn sector(
        &mut self,
        receiver: u32,
        selector: u32,
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error>;
    /// Shield slot +0x38 leaves the capacity in ST(0).
    fn capacity(
        &mut self,
        receiver: u32,
        sector: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
    /// Shield slot +0x3c receives the sector in EDX and unused capacity on the stack.
    fn adjust(
        &mut self,
        receiver: u32,
        sector: u32,
        unused: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
}

/// Control.dll RVA 0xff00. `owner` is the primary interface, four bytes before
/// the `+0xebc0` receiver. The record is the caller's 0x3c-byte local.
///
/// # Errors
/// Returns the first failed memory access or receiver call, after earlier effects.
pub fn absorb_shield_damage_ff00<H: ShieldAbsorbHost>(
    host: &mut H,
    owner: u32,
    record: u32,
    stack: &mut X87Stack,
) -> Result<(), H::Error> {
    if host.read_word(owner.wrapping_add(0x38))? == 0 {
        return Ok(());
    }

    let scene = host.read_word(owner.wrapping_add(0x1c))?;
    let record_id = host.read_word(record.wrapping_add(0x0c))?;
    let scene_id = host.scene_id(scene, stack)?;
    let direct = if record_id == scene_id {
        let ordinal = host.read_word(record.wrapping_add(0x10))?;
        ordinal >= host.read_word(owner.wrapping_add(0x560))?
    } else {
        false
    };
    let sector = if direct {
        host.read_word(record.wrapping_add(0x14))?
    } else {
        let mut position = [0; 4];
        let shield = host.read_word(owner.wrapping_add(0x38))?;
        host.position(shield, 2, &mut position, stack)?;

        for (axis, origin) in position[..3].iter().enumerate() {
            stack.fld_m32(host.read_word(record.wrapping_add(0x1c + 4 * axis as u32))?);
            stack.fsub_m32(*origin);
        }
        // The original sums Z² + Y², then X², and retains the distance in ST(3).
        stack.fld_st(0);
        stack.fmul_st0_st1();
        stack.fld_st(2);
        stack.fmul_st0_st3();
        stack.faddp_st1();
        stack.fld_st(3);
        stack.fmul_st0_st4();
        stack.faddp_st1();
        stack.fsqrt();
        stack.fstp_st3();
        stack.fstp_st0();
        stack.fstp_st0();

        stack.fld_m32(position[3]);
        stack.fadd_m32(host.read_word(record.wrapping_add(0x38))?);
        stack.fld_st(1);
        if stack.fcompp() & C0 == 0 {
            stack.fstp_st0();
            return Ok(());
        }
        if stack.fcomp_m32(position[3]) & (C0 | C3) != 0 {
            return Ok(());
        }
        let shield = host.read_word(owner.wrapping_add(0x38))?;
        host.sector(shield, 0, stack)?
    };
    if sector == u32::MAX {
        return Ok(());
    }

    let shield = host.read_word(owner.wrapping_add(0x38))?;
    host.capacity(shield, sector, stack)?;
    let capacity = stack.fstp_m32();
    let remaining = host.read_word(record.wrapping_add(0x34))?;
    stack.fld_m32(remaining);
    let selected = if stack.fcomp_m32(capacity) & C0 != 0 {
        host.read_word(record.wrapping_add(0x34))?
    } else {
        capacity
    };
    stack.fld_m32(selected);
    stack.fld_m32(host.read_word(record.wrapping_add(0x34))?);
    stack.fsub_st0_st(1);
    let remaining = stack.fstp_m32();
    host.write_word(record.wrapping_add(0x34), remaining)?;
    stack.fld_m32(capacity);
    let shield = host.read_word(owner.wrapping_add(0x38))?;
    stack.fsub_st0_st(1);
    let unused = stack.fstp_m32();
    stack.fstp_st0();
    host.adjust(shield, sector, unused, stack)
}

#[cfg(test)]
mod tests;
