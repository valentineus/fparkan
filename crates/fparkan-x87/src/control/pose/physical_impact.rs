//! Control.dll +0x10030, applying a physical record to a provider row.

use crate::{control::owner_init::ControlInitImage, X87Stack};
use std::num::NonZeroU32;

const ZERO: u32 = 0;
const ONE: u32 = 0x3f80_0000;
const HALF: u32 = 0x3f00_0000;
const C0: u16 = 0x0100;
const C3: u16 = 0x4000;

/// Memory and virtual calls used by +0x10030. All addresses refer to the
/// same live owner, provider rows, records and coefficient storage.
pub trait PhysicalImpactHost {
    type Error;

    fn read_byte(&mut self, owner: &ControlInitImage, address: u32) -> Result<u8, Self::Error>;
    fn read_word(&mut self, owner: &ControlInitImage, address: u32) -> Result<u32, Self::Error>;

    /// Owner +0x1c, virtual slot +0x24.
    fn identity(
        &mut self,
        owner: &mut ControlInitImage,
        receiver: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<u32, Self::Error>;

    /// Owner +0x28, virtual slot +0x0c. EDX points to [scene_id, ordinal],
    /// and the stack carries selector 2, the sphere and Control +0x436e0.
    fn query_sphere(
        &mut self,
        owner: &mut ControlInitImage,
        receiver: u32,
        scene_id: u32,
        ordinal: u32,
        sphere: &mut [u32; 4],
        filter_rva: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<(), Self::Error>;

    /// Control +0x10f30 with the supplied accumulation flag.
    fn apply_delta(
        &mut self,
        owner: &mut ControlInitImage,
        ordinal: u32,
        delta: u32,
        accumulate: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<(), Self::Error>;
}

fn owner_offset(base: NonZeroU32, address: u32) -> Option<usize> {
    let offset = address.wrapping_sub(base.get()) as usize;
    (offset < std::mem::size_of::<ControlInitImage>()).then_some(offset)
}

fn byte<H: PhysicalImpactHost>(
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

fn word<H: PhysicalImpactHost>(
    owner: &ControlInitImage,
    base: NonZeroU32,
    host: &mut H,
    address: u32,
) -> Result<u32, H::Error> {
    match owner_offset(base, address) {
        Some(offset) if offset + 4 <= std::mem::size_of::<ControlInitImage>() => {
            let shift = (offset & 3) * 8;
            let low = owner[offset / 4];
            Ok(if shift == 0 {
                low
            } else {
                (low >> shift) | (owner[offset / 4 + 1] << (32 - shift))
            })
        }
        _ => host.read_word(owner, address),
    }
}

fn kind<H: PhysicalImpactHost>(
    owner: &ControlInitImage,
    base: NonZeroU32,
    host: &mut H,
    record: u32,
) -> Result<u32, H::Error> {
    let pointer = word(owner, base, host, record)?;
    word(owner, base, host, pointer)
}

/// Control.dll +0x10218..0x1026c. Read the coefficients in instruction order,
/// keeping the intermediate products on the caller's x87 stack.
///
/// # Errors
/// Returns a failed coefficient read with preceding x87 effects intact.
pub fn adjust_physical_impact_10218<E>(
    delta: u32,
    stack: &mut X87Stack,
    mut coefficient: impl FnMut(u32) -> Result<u32, E>,
) -> Result<u32, E> {
    stack.fld_m32(delta);
    stack.fmul_m32(coefficient(8)?);
    stack.fadd_m32(coefficient(4)?);
    stack.fmul_m32(delta);
    let adjusted = stack.fstp_m32();
    stack.fld_m32(delta);
    let candidate = if stack.fcomp_m32(adjusted) & C0 != 0 {
        delta
    } else {
        adjusted
    };
    stack.fld_m32(ZERO);
    Ok(if stack.fcomp_m32(candidate) & (C0 | C3) != 0 {
        candidate
    } else {
        ZERO
    })
}

/// Control.dll RVA 0x10030. The record address points to a 0x48-byte
/// physical record. Callbacks may change the owner and its backing storage.
///
/// # Errors
/// Returns the first failed memory access or callback, preserving prior effects.
pub fn apply_physical_impact_10030<H: PhysicalImpactHost>(
    owner: &mut ControlInitImage,
    base: NonZeroU32,
    ordinal: u32,
    record: u32,
    host: &mut H,
    stack: &mut X87Stack,
    errno: &mut u32,
) -> Result<(), H::Error> {
    let row = owner[0x55c / 4].wrapping_add(ordinal.wrapping_mul(0x2c));
    if byte(owner, base, host, row.wrapping_add(0x28))? & 0x10 != 0 {
        return Ok(());
    }
    let receiver = owner[0x1c / 4];
    let scene_id = host.identity(owner, receiver, stack, errno)?;
    if word(owner, base, host, record.wrapping_add(4))? == scene_id
        && word(owner, base, host, record.wrapping_add(8))? == ordinal
    {
        return Ok(());
    }
    let parent = word(owner, base, host, row.wrapping_add(4))?;
    if parent != u32::MAX {
        let parent_row = owner[0x55c / 4].wrapping_add(parent.wrapping_mul(0x2c));
        if byte(owner, base, host, parent_row.wrapping_add(0x28))? & 0x10 != 0 {
            return Ok(());
        }
    }

    let kind_pointer = word(owner, base, host, record)?;
    let mut delta = word(owner, base, host, record.wrapping_add(0x34))?;
    if word(owner, base, host, kind_pointer)? != 2 {
        let mut sphere = [0; 4];
        let receiver = owner[0x1c / 4];
        let scene_id = host.identity(owner, receiver, stack, errno)?;
        let receiver = owner[0x28 / 4];
        host.query_sphere(
            owner,
            receiver,
            scene_id,
            ordinal,
            &mut sphere,
            0x436e0,
            stack,
            errno,
        )?;

        match kind(owner, base, host, record)? {
            3 => {
                let radius = word(owner, base, host, record.wrapping_add(0x38))?;
                stack.fld_m32(radius);
                let radius = stack.fstp_m32();
                stack.fld_m32(sphere[3]);
                let empty = stack.fcomp_m32(ZERO) & C3 != 0;
                let position = [
                    word(owner, base, host, record.wrapping_add(0x1c))?,
                    word(owner, base, host, record.wrapping_add(0x20))?,
                    word(owner, base, host, record.wrapping_add(0x24))?,
                ];
                if empty {
                    stack.fld_m32(ZERO);
                    stack.fmul_m32(delta);
                    delta = stack.fstp_m32();
                } else {
                    // +0x3600 copies the three rounded differences into a vector.
                    let mut difference = [0; 3];
                    for index in (0..3).rev() {
                        stack.fld_m32(position[index]);
                        stack.fsub_m32(sphere[index]);
                        difference[index] = stack.fstp_m32();
                    }
                    stack.fld_m32(difference[2]);
                    stack.fmul_m32(difference[2]);
                    stack.fld_m32(difference[1]);
                    stack.fmul_m32(difference[1]);
                    stack.faddp_st1();
                    stack.fld_m32(difference[0]);
                    stack.fmul_m32(difference[0]);
                    stack.faddp_st1();
                    stack.fsqrt();
                    let distance = stack.fstp_m32();

                    stack.fld_m32(radius);
                    stack.fadd_m32(sphere[3]);
                    let sum = stack.fst_m32();
                    if stack.fcomp_m32(distance) & (C0 | C3) != 0 {
                        stack.fld_m32(ZERO);
                        stack.fmul_m32(delta);
                        delta = stack.fstp_m32();
                    } else {
                        stack.fld_m32(sphere[3]);
                        stack.fsub_m32(radius);
                        let outside = stack.fcomp_m32(distance) & (C0 | C3) == 0;
                        let contained = if outside {
                            true
                        } else {
                            stack.fld_m32(radius);
                            stack.fsub_m32(sphere[3]);
                            stack.fcomp_m32(distance) & (C0 | C3) == 0
                        };
                        if contained {
                            stack.fld_m32(ONE);
                            stack.fmul_m32(delta);
                            delta = stack.fstp_m32();
                        } else {
                            stack.fld_m32(sum);
                            stack.fsub_m32(distance);
                            stack.fmul_m32(HALF);
                            stack.fdiv_m32(radius);
                            stack.fld_st(0);
                            stack.fmul_st0_st1();
                            stack.fmulp_st(1);
                            stack.fmul_m32(delta);
                            delta = stack.fstp_m32();
                        }
                    }
                }
            }
            4 => delta = ZERO,
            _ => {}
        }
    }

    let coefficients = owner[0x5b4 / 4];
    if coefficients != 0 {
        delta = adjust_physical_impact_10218(delta, stack, |offset| {
            word(owner, base, host, coefficients.wrapping_add(offset))
        })?;
    }

    stack.fld_m32(delta);
    if stack.fcomp_m32(ZERO) & C3 == 0 {
        stack.fld_m32(delta);
        stack.fchs();
        let delta = stack.fstp_m32();
        host.apply_delta(owner, ordinal, delta, 1, stack, errno)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "physical_impact/tests.rs"]
mod tests;
