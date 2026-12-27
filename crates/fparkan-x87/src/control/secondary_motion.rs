//! Control.dll secondary device motion queries. Values retain their binary32 bits.

use crate::X87Stack;

/// Reads from the device's +0x3c owner and that owner's +0x46c profile.
/// A failed read leaves the preceding x87 operations in place.
pub trait SecondaryMotionHost {
    type Error;
    type Owner;
    type Profile;

    fn owner(&mut self) -> Result<Self::Owner, Self::Error>;
    fn owner_word(&mut self, owner: &Self::Owner, offset: u32) -> Result<u32, Self::Error>;
    fn profile(&mut self, owner: &Self::Owner) -> Result<Self::Profile, Self::Error>;
    fn profile_word(&mut self, profile: &Self::Profile, offset: u32) -> Result<u32, Self::Error>;
}

// The instruction order retains the original live x87 values and empty slots.
fn load_length_prefix<H: SecondaryMotionHost>(
    host: &mut H,
    stack: &mut X87Stack,
    owner: &H::Owner,
    base: u32,
) -> Result<(), H::Error> {
    stack.fld_m32(host.owner_word(owner, base.wrapping_add(8))?);
    stack.fld_m32(host.owner_word(owner, base.wrapping_add(4))?);
    stack.fld_m32(host.owner_word(owner, base)?);
    stack.fld_st(0);
    stack.fmul_st0_st1();
    stack.fld_st(2);
    stack.fmul_st0_st3();
    Ok(())
}

fn finish_length(stack: &mut X87Stack) {
    stack.faddp_st1();
    stack.fld_st(3);
    stack.fmul_st0_st4();
    stack.faddp_st1();
    stack.fsqrt();
    stack.fstp_st3();
    stack.fstp_st0();
    stack.fstp_st0();
}

fn ratio_length<H: SecondaryMotionHost>(
    host: &mut H,
    stack: &mut X87Stack,
    owner: &H::Owner,
    owner_base: u32,
    profile_base: u32,
) -> Result<(), H::Error> {
    load_length_prefix(host, stack, owner, owner_base)?;
    let profile = host.profile(owner)?;
    let z = host.profile_word(&profile, profile_base + 8)?;
    stack.faddp_st1();
    stack.fld_st(3);
    stack.fmul_st0_st4();
    let y = host.profile_word(&profile, profile_base + 4)?;
    let x = host.profile_word(&profile, profile_base)?;
    stack.faddp_st1();
    stack.fsqrt();
    stack.fstp_st3();
    stack.fstp_st0();
    stack.fstp_st0();
    stack.fld_m32(x);
    stack.fmul_m32(x);
    stack.fld_m32(y);
    stack.fmul_m32(y);
    stack.faddp_st1();
    stack.fld_m32(z);
    stack.fmul_m32(z);
    stack.faddp_st1();
    stack.fsqrt();
    stack.fxch(1);
    stack.fxch(1);
    stack.fdivp_st1();
    Ok(())
}

/// Control.dll RVA 0x20ea0. Leaves the result in ST(0).
/// `kind` and `axis` are the two raw stack arguments. The -1 axis selects
/// a vector length. Other axes use wrapping native address arithmetic.
pub fn secondary_motion_20ea0<H: SecondaryMotionHost>(
    host: &mut H,
    stack: &mut X87Stack,
    kind: u32,
    axis: u32,
) -> Result<(), H::Error> {
    if kind > 3 {
        stack.fld_m32(0x3f80_0000);
        return Ok(());
    }
    let owner_base = match kind {
        0 | 1 => 0x1d4_u32,
        2 => 0x254,
        3 => 0x1c8,
        _ => unreachable!(),
    };
    let profile_base = if kind == 2 { 0x3c } else { 0x18 };
    let owner = host.owner()?;
    if axis == u32::MAX {
        if kind < 2 {
            load_length_prefix(host, stack, &owner, owner_base)?;
            finish_length(stack);
            if kind == 1 {
                stack.fsubr_m32(0x3f80_0000);
            }
        } else {
            ratio_length(host, stack, &owner, owner_base, profile_base)?;
        }
    } else {
        let offset = axis.wrapping_mul(4);
        if kind >= 2 {
            let profile = host.profile(&owner)?;
            stack.fld_m32(host.owner_word(&owner, owner_base.wrapping_add(offset))?);
            stack.fdiv_m32(host.profile_word(&profile, profile_base.wrapping_add(offset))?);
        } else {
            stack.fld_m32(host.owner_word(&owner, owner_base.wrapping_add(offset))?);
            if kind == 1 {
                stack.fchs();
            }
        }
    }
    Ok(())
}

/// Control.dll RVA 0x20d90. The low byte selects the route. Even a routed
/// call first loads the fallback onto the x87 stack and then pops it.
pub fn secondary_motion_20d90<H: SecondaryMotionHost>(
    host: &mut H,
    stack: &mut X87Stack,
    selector: u32,
    fallback: u32,
) -> Result<(), H::Error> {
    stack.fld_m32(fallback);
    match selector as u8 {
        2..=13 => {
            let route = u32::from(selector as u8) - 2;
            stack.fstp_st0();
            secondary_motion_20ea0(host, stack, route / 3, route % 3)
        }
        14 => {
            stack.fstp_st0();
            secondary_motion_20ea0(host, stack, 3, u32::MAX)
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests;
