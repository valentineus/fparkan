//! Control.dll device update at RVA 0x20900.

use super::secondary_motion::{secondary_motion_20d90, SecondaryMotionHost};
use crate::X87Stack;

const ZERO: u32 = 0;
const ONE: u32 = 0x3f80_0000;
const MIN_STEP: u32 = 0x3089_705f;
const INPUT_SCALE: u32 = 0x3ee6_6666;
const CLOCK_STEP: u32 = 0x42c8_0000;
const C0: u16 = 0x0100;
const C3: u16 = 0x4000;

/// Live addresses use the original 32-bit layout. Reads and writes can fail
/// after earlier writes or x87 operations have taken place. Calls may change
/// the device, its descriptor, its owner, and the floating-point state.
pub trait SecondaryUpdateHost {
    type Error;

    fn read_u8(&mut self, address: u32) -> Result<u8, Self::Error>;
    fn read_u32(&mut self, address: u32) -> Result<u32, Self::Error>;
    fn write_u8(&mut self, address: u32, value: u8) -> Result<(), Self::Error>;
    fn write_u32(&mut self, address: u32, value: u32) -> Result<(), Self::Error>;
    fn virtual_8(&mut self, device: u32, stack: &mut X87Stack) -> Result<u32, Self::Error>;
    fn effect_221e0(
        &mut self,
        device: u32,
        group: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
    fn extend_22120(
        &mut self,
        device: u32,
        row: u32,
        multiplier: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
}

struct Motion<'a, H> {
    host: &'a mut H,
    device: u32,
}

impl<H: SecondaryUpdateHost> SecondaryMotionHost for Motion<'_, H> {
    type Error = H::Error;
    type Owner = u32;
    type Profile = u32;

    fn owner(&mut self) -> Result<u32, H::Error> {
        self.host.read_u32(self.device.wrapping_add(0x3c))
    }

    fn owner_word(&mut self, owner: &u32, offset: u32) -> Result<u32, H::Error> {
        self.host.read_u32(owner.wrapping_add(offset))
    }

    fn profile(&mut self, owner: &u32) -> Result<u32, H::Error> {
        self.host.read_u32(owner.wrapping_add(0x46c))
    }

    fn profile_word(&mut self, profile: &u32, offset: u32) -> Result<u32, H::Error> {
        self.host.read_u32(profile.wrapping_add(offset))
    }
}

fn motion<H: SecondaryUpdateHost>(
    host: &mut H,
    device: u32,
    stack: &mut X87Stack,
    selector: u32,
    fallback: u32,
) -> Result<(), H::Error> {
    secondary_motion_20d90(&mut Motion { host, device }, stack, selector, fallback)
}

fn clock_tail<H: SecondaryUpdateHost>(
    host: &mut H,
    device: u32,
    stack: &mut X87Stack,
) -> Result<(), H::Error> {
    stack.fld_m32(host.read_u32(device.wrapping_add(0x10))?);
    stack.fsub_m32(host.read_u32(device.wrapping_add(0x0c))?);
    if stack.fcomp_m32(ONE) & C0 != 0 {
        stack.fld_m32(host.read_u32(device.wrapping_add(0x0c))?);
        stack.fadd_m32(CLOCK_STEP);
        host.write_u32(device.wrapping_add(0x10), stack.fstp_m32())?;
    }
    Ok(())
}

fn clamp_position<H: SecondaryUpdateHost>(
    host: &mut H,
    position: u32,
    stack: &mut X87Stack,
) -> Result<u32, H::Error> {
    stack.fld_m32(ZERO);
    let lower = if stack.fcomp_m32(host.read_u32(position)?) & (C0 | C3) != 0 {
        host.read_u32(position)?
    } else {
        ZERO
    };
    stack.fld_m32(ONE);
    host.write_u32(position, lower)?;
    Ok(if stack.fcomp_m32(host.read_u32(position)?) & C0 != 0 {
        ONE
    } else {
        host.read_u32(position)?
    })
}

fn update_position<H: SecondaryUpdateHost>(
    host: &mut H,
    device: u32,
    sum: u32,
    stack: &mut X87Stack,
) -> Result<(), H::Error> {
    let position = device.wrapping_add(0x94);
    stack.fld_m32(host.read_u32(position)?);
    let inside = if stack.fcomp_m32(ZERO) & (C0 | C3) != 0 {
        false
    } else {
        stack.fld_m32(host.read_u32(position)?);
        stack.fcomp_m32(ONE) & C0 != 0
    };
    let flags = host.read_u32(device.wrapping_add(0x50))?;
    match flags & 3 {
        1 | 2 => {
            stack.fld_m32(sum);
            stack.fmul_m32(INPUT_SCALE);
            if flags & 3 == 2 {
                stack.fsubr_m32(host.read_u32(position)?);
            } else {
                stack.fadd_m32(host.read_u32(position)?);
            }
            host.write_u32(position, stack.fstp_m32())?;
        }
        _ => {}
    }
    let mode = flags & 0x0c;
    stack.fld_m32(host.read_u32(position)?);
    let below = stack.fcomp_m32(ZERO) & C0 != 0;
    if mode == 4 {
        stack.fld_m32(host.read_u32(position)?);
        if below {
            stack.fadd_m32(ONE);
            host.write_u32(position, stack.fstp_m32())?;
        } else if stack.fcomp_m32(ONE) & (C0 | C3) == 0 {
            stack.fld_m32(host.read_u32(position)?);
            stack.fsub_m32(ONE);
            host.write_u32(position, stack.fstp_m32())?;
        }
        return Ok(());
    }
    let outside = if below {
        true
    } else {
        stack.fld_m32(host.read_u32(position)?);
        stack.fcomp_m32(ONE) & (C0 | C3) == 0
    };
    if outside {
        let upper = clamp_position(host, position, stack)?;
        if mode == 8 {
            host.write_u32(position, upper)?;
            if !inside {
                host.write_u8(device.wrapping_add(0x98), 0)?;
            }
            let next = if flags & 1 != 0 {
                (flags & !1) | 2
            } else {
                (flags & !2) | 1
            };
            host.write_u32(device.wrapping_add(0x50), next)?;
        } else {
            host.write_u8(device.wrapping_add(0x98), 0)?;
            host.write_u32(position, upper)?;
            host.write_u32(device.wrapping_add(0x9c), 0)?;
            host.write_u32(device.wrapping_add(0xa0), 0)?;
            host.write_u32(device.wrapping_add(0x50), 0)?;
        }
    }
    Ok(())
}

fn track_value<H: SecondaryUpdateHost>(
    host: &mut H,
    device: u32,
    offset: u32,
    stack: &mut X87Stack,
) -> Result<(), H::Error> {
    let descriptor = host.read_u32(device.wrapping_add(0x48))?;
    stack.fld_m32(host.read_u32(device.wrapping_add(0x94))?);
    let selector = host.read_u32(descriptor.wrapping_add(8))?;
    match selector as u8 {
        0 => {}
        1 => {
            stack.fstp_st0();
            let bindings = host.read_u32(device.wrapping_add(0x1c))?;
            let header = host.read_u32(device.wrapping_add(0x28))?;
            let owner = host.read_u32(device.wrapping_add(0x3c))?;
            let index = host.read_u32(bindings.wrapping_add(offset))?;
            let rows = host.read_u32(header.wrapping_add(4))?;
            let key_count = host.read_u32(owner.wrapping_add(0x38c))?;
            let row_entry = rows.wrapping_add(index.wrapping_mul(20));
            let row = host.read_u32(row_entry)?;
            stack.fld_m32(host.read_u32(row.wrapping_add(0x0c))?);
            if key_count != 0 {
                let key = host.read_u32(row_entry.wrapping_add(8))?;
                let keys = host.read_u32(owner.wrapping_add(0xc4))?;
                let mut ordinal = 0u32;
                while ordinal < key_count {
                    let entry = keys.wrapping_add(ordinal.wrapping_mul(0x5c));
                    if host.read_u32(entry.wrapping_add(0x24))? == key {
                        break;
                    }
                    ordinal = ordinal.wrapping_add(1);
                }
                if ordinal < key_count {
                    let entry = keys.wrapping_add(ordinal.wrapping_mul(0x5c));
                    stack.fld_m32(host.read_u32(entry.wrapping_add(0x54))?);
                    stack.fdiv_m32(host.read_u32(row.wrapping_add(0x1c))?);
                    stack.faddp_st1();
                }
            }
        }
        _ => {
            stack.fstp_st0();
            stack.fld_m32(host.read_u32(device.wrapping_add(0x94))?);
            let bindings = host.read_u32(device.wrapping_add(0x1c))?;
            let index = host.read_u32(bindings.wrapping_add(offset))?;
            let header = host.read_u32(device.wrapping_add(0x28))?;
            let rows = host.read_u32(header.wrapping_add(4))?;
            let row = host.read_u32(rows.wrapping_add(index.wrapping_mul(20)))?;
            stack.fdiv_m32(host.read_u32(row.wrapping_add(0x1c))?);
            if selector & 0x8000_0000 == 0 {
                stack.fadd_m32(host.read_u32(row.wrapping_add(0x0c))?);
            } else {
                let below = stack.fcomp_m32(host.read_u32(row.wrapping_add(0x0c))?) & C0 != 0;
                stack.fld_m32(if below { ZERO } else { ONE });
            }
        }
    }
    let binding = host
        .read_u32(device.wrapping_add(0x1c))?
        .wrapping_add(offset);
    let current = host.read_u32(binding.wrapping_add(4))?;
    let wrap = host.read_u8(binding.wrapping_add(0x10))?;
    host.write_u32(binding.wrapping_add(0x0c), stack.fst_m32())?;
    host.write_u32(binding.wrapping_add(8), current)?;
    let target = binding.wrapping_add(0x0c);
    if wrap != 0 {
        if stack.fcom_m32(ONE) & (C0 | C3) == 0 {
            stack.fsub_m32(ONE);
            host.write_u32(target, stack.fstp_m32())?;
        } else {
            stack.fstp_st0();
        }
        stack.fld_m32(host.read_u32(target)?);
        if stack.fcomp_m32(ZERO) & C0 != 0 {
            stack.fld_m32(host.read_u32(target)?);
            stack.fadd_m32(ONE);
            host.write_u32(target, stack.fstp_m32())?;
        }
    } else {
        stack.fstp_st0();
        stack.fld_m32(ONE);
        let upper = if stack.fcomp_m32(host.read_u32(target)?) & C0 != 0 {
            ONE
        } else {
            host.read_u32(target)?
        };
        stack.fld_m32(ZERO);
        let result = if stack.fcomp_m32(upper) & (C0 | C3) != 0 {
            upper
        } else {
            ZERO
        };
        host.write_u32(target, result)?;
    }
    Ok(())
}

/// Control.dll RVA 0x20900. The stack argument is unused by the original.
pub fn secondary_update_20900<H: SecondaryUpdateHost>(
    host: &mut H,
    device: u32,
    _argument: u32,
    stack: &mut X87Stack,
) -> Result<(), H::Error> {
    let flags = host.read_u32(device.wrapping_add(0x50))?;
    let inactive = flags == 0 || host.virtual_8(device, stack)? == 1;
    if inactive {
        if host.read_u8(device.wrapping_add(0x99))? != 0 {
            let descriptor = host.read_u32(device.wrapping_add(0x48))?;
            let group = host.read_u32(descriptor.wrapping_add(0x14))?;
            host.effect_221e0(device, group, stack)?;
            host.write_u8(device.wrapping_add(0x99), 0)?;
        }
        return Ok(());
    }
    if host.read_u8(device.wrapping_add(0x99))? == 0 {
        let descriptor = host.read_u32(device.wrapping_add(0x48))?;
        let group = host.read_u32(descriptor.wrapping_add(0x10))?;
        host.effect_221e0(device, group, stack)?;
        host.write_u8(device.wrapping_add(0x99), 1)?;
    }
    if host.read_u32(device.wrapping_add(0x20))? == 0 {
        return clock_tail(host, device, stack);
    }
    let first_descriptor = host.read_u32(device.wrapping_add(0x48))?;
    host.write_u32(device.wrapping_add(0x9c), 1)?;
    let first = host.read_u32(first_descriptor.wrapping_add(8))? >> 8;
    motion(host, device, stack, first, ONE)?;
    stack.fmul_m32(host.read_u32(first_descriptor.wrapping_add(0x24))?);
    let descriptor = host.read_u32(device.wrapping_add(0x48))?;
    let second = host.read_u32(descriptor.wrapping_add(8))? >> 16;
    let product = stack.fstp_m32();
    motion(host, device, stack, second, ZERO)?;
    stack.fmul_m32(host.read_u32(descriptor.wrapping_add(0x28))?);
    stack.fadd_m32(product);
    let sum = stack.fst_m32();
    stack.fcomp_m32(ZERO);
    stack.fld_m32(sum);
    if stack.status & C0 != 0 {
        stack.fchs();
    }
    if stack.fcomp_m32(MIN_STEP) & C0 != 0 {
        return Ok(());
    }
    let selector = host.read_u32(descriptor.wrapping_add(8))?;
    if selector as u8 != 0 {
        let fallback = host.read_u32(device.wrapping_add(0x94))?;
        motion(host, device, stack, selector, fallback)?;
        host.write_u32(device.wrapping_add(0x94), stack.fstp_m32())?;
    } else {
        update_position(host, device, sum, stack)?;
    }
    stack.fld_m32(sum);
    if stack.fcomp_m32(ZERO) & C3 != 0 {
        return Ok(());
    }
    if host.read_u32(device.wrapping_add(0x20))? == 0 {
        return clock_tail(host, device, stack);
    }
    let mut row = 0u32;
    let mut offset = 0u32;
    loop {
        track_value(host, device, offset, stack)?;
        stack.fld_m32(sum);
        let magnitude = if stack.fcomp_m32(ZERO) & C0 != 0 {
            stack.fld_m32(sum);
            stack.fchs();
            stack.fstp_m32()
        } else {
            sum
        };
        host.extend_22120(device, row, magnitude, stack)?;
        row = row.wrapping_add(1);
        offset = offset.wrapping_add(0x14);
        if row >= host.read_u32(device.wrapping_add(0x20))? {
            break;
        }
    }
    clock_tail(host, device, stack)
}

#[cfg(test)]
mod tests;
