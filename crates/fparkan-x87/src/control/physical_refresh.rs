//! Control.dll +0x12ce0, the physical-record pass after a Control tick.
//!
//! Addresses are 32-bit addresses in the same space as the owner. A callback
//! may alter the owner, its backing allocations and the x87 stack. The pass
//! therefore reloads the fields that the native routine reloads.

use super::owner_init::ControlInitImage;
use crate::X87Stack;
use std::num::NonZeroU32;

const ZERO: u32 = 0;
const C0: u16 = 0x0100;
const C3: u16 = 0x4000;
const RECORD_BYTES: u32 = 0x48;
const PROVIDER_BYTES: u32 = 0x2c;
const QUERY_MASK: u32 = 0x61c;

/// Calls to the already separately implemented Control owner routines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhysicalOwnerCall {
    ApplyDelta { ordinal: u32, delta: u32 },
    ApplyRecord { ordinal: u32, record: u32 },
    Cascade { ordinal: u32 },
}

/// The address space, scene interfaces and owner operations used by +0x12ce0.
/// The owner image and every other address refer to the same live storage.
pub trait PhysicalRefreshHost {
    type Error;

    fn read_word(&mut self, owner: &ControlInitImage, address: u32) -> Result<u32, Self::Error>;
    fn write_word(
        &mut self,
        owner: &mut ControlInitImage,
        address: u32,
        value: u32,
    ) -> Result<(), Self::Error>;

    /// Terrain world at owner +0x44, slot +0x0c. The return is a count and a pointer to an
    /// array of object pointers. The sphere and mask are passed by address.
    fn collect(
        &mut self,
        owner: &mut ControlInitImage,
        terrain: u32,
        sphere: &mut [u32; 4],
        mask: &mut u32,
        stack: &mut X87Stack,
    ) -> Result<(u32, u32), Self::Error>;
    /// Queue at owner +0x40, slot +0x2c.
    fn find(
        &mut self,
        owner: &mut ControlInitImage,
        queue: u32,
        key: u32,
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error>;
    /// Slot +0x24 on the scene receiver or a collected object.
    fn identity(
        &mut self,
        owner: &mut ControlInitImage,
        receiver: u32,
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error>;
    /// Object slot 0, selector 0x16. Some retains the native output pointer.
    fn query_action(
        &mut self,
        owner: &mut ControlInitImage,
        object: u32,
        stack: &mut X87Stack,
    ) -> Result<Option<u32>, Self::Error>;
    /// Queried object slot +0x20, with the physical record as argument.
    fn apply_action(
        &mut self,
        owner: &mut ControlInitImage,
        object: u32,
        record: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
    /// Control +0x10030, +0x10f30 or +0x11130. These calls use the
    /// same provider rows and arithmetic state as the caller.
    fn owner_call(
        &mut self,
        owner: &mut ControlInitImage,
        call: PhysicalOwnerCall,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
    /// Owner virtual slot +0x64, followed by the live provider ordinal and
    /// physical record address.
    fn update_provider(
        &mut self,
        owner: &mut ControlInitImage,
        ordinal: u32,
        record: u32,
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
}

fn owner_index(base: u32, address: u32) -> Option<usize> {
    let offset = address.wrapping_sub(base);
    (offset & 3 == 0 && (offset as usize) < std::mem::size_of::<ControlInitImage>())
        .then_some((offset / 4) as usize)
}

fn read<H: PhysicalRefreshHost>(
    owner: &ControlInitImage,
    base: u32,
    host: &mut H,
    address: u32,
) -> Result<u32, H::Error> {
    match owner_index(base, address) {
        Some(index) => Ok(owner[index]),
        None => host.read_word(owner, address),
    }
}

fn write<H: PhysicalRefreshHost>(
    owner: &mut ControlInitImage,
    base: u32,
    host: &mut H,
    address: u32,
    value: u32,
) -> Result<(), H::Error> {
    match owner_index(base, address) {
        Some(index) => {
            owner[index] = value;
            Ok(())
        }
        None => host.write_word(owner, address, value),
    }
}

// Control +0x32e00. All sizes and addresses used by this caller are word
// aligned. Preserve memmove direction even when two views share storage.
fn move_words<H: PhysicalRefreshHost>(
    owner: &mut ControlInitImage,
    base: u32,
    host: &mut H,
    destination: u32,
    source: u32,
    bytes: u32,
) -> Result<(), H::Error> {
    let reverse = destination > source && destination < source.wrapping_add(bytes);
    let words = bytes / 4;
    for index in 0..words {
        let index = if reverse { words - 1 - index } else { index };
        let offset = index.wrapping_mul(4);
        let value = read(owner, base, host, source.wrapping_add(offset))?;
        write(owner, base, host, destination.wrapping_add(offset), value)?;
    }
    Ok(())
}

fn initialize_record<H: PhysicalRefreshHost>(
    owner: &mut ControlInitImage,
    base: u32,
    host: &mut H,
    record: u32,
) -> Result<(), H::Error> {
    // +0x18 is left untouched by the native constructor.
    for (offset, value) in [
        (0x00, 0),
        (0x04, 0),
        (0x08, !1),
        (0x0c, 0),
        (0x10, !1),
        (0x14, !0),
        (0x24, 0),
        (0x20, 0),
        (0x1c, 0),
        (0x30, 0),
        (0x2c, 0),
        (0x28, 0),
        (0x34, 0),
        (0x38, 0),
        (0x3c, 0),
        (0x40, 0),
        (0x44, !0),
    ] {
        write(owner, base, host, record.wrapping_add(offset), value)?;
    }
    Ok(())
}

fn record_kind<H: PhysicalRefreshHost>(
    owner: &ControlInitImage,
    base: u32,
    host: &mut H,
    record: u32,
) -> Result<u32, H::Error> {
    let object = read(owner, base, host, record)?;
    read(owner, base, host, object)
}

fn squared_distance(stack: &mut X87Stack, position: [u32; 3], center: [u32; 3]) {
    // Keep the differences in x87 registers through the square and sum.
    for index in 0..3 {
        stack.fld_m32(position[index]);
        stack.fsub_m32(center[index]);
    }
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
}

/// Control.dll RVA 0x12ce0. Physical records are processed from the end of
/// the live array. An error from a host operation preserves prior effects.
///
/// # Errors
/// Returns the first failed memory access or host call.
pub fn update_physical_12ce0<H: PhysicalRefreshHost>(
    owner: &mut ControlInitImage,
    address: NonZeroU32,
    host: &mut H,
    stack: &mut X87Stack,
) -> Result<(), H::Error> {
    let base = address.get();
    let count = owner[0x580 / 4];
    let mut sphere = [0; 4];
    let mut found = false;
    if count != 0 {
        let mut record = owner[0x57c / 4];
        for _ in 0..count {
            if matches!(record_kind(owner, base, host, record)?, 3 | 4) {
                found = true;
                let weight = read(owner, base, host, record.wrapping_add(0x38))?;
                let x = read(owner, base, host, record.wrapping_add(0x1c))?;
                let y = read(owner, base, host, record.wrapping_add(0x20))?;
                let z = read(owner, base, host, record.wrapping_add(0x24))?;
                stack.fld_m32(weight);
                stack.fld_st(0);
                stack.fmul_m32(x);
                let x_weighted = stack.fstp_m32();
                stack.fld_st(0);
                stack.fmul_m32(y);
                let y_weighted = stack.fstp_m32();
                stack.fmul_m32(z);
                stack.fld_m32(x_weighted);
                stack.fadd_m32(sphere[0]);
                sphere[0] = stack.fstp_m32();
                stack.fld_m32(sphere[1]);
                stack.fadd_m32(y_weighted);
                sphere[1] = stack.fstp_m32();
                stack.fld_m32(sphere[2]);
                stack.fadd_st0_st(1);
                sphere[2] = stack.fstp_m32();
                stack.fstp_st0();
                stack.fld_m32(sphere[3]);
                stack.fadd_m32(weight);
                sphere[3] = stack.fstp_m32();
            }
            record = record.wrapping_add(RECORD_BYTES);
        }
    }

    let mut collected_count = 0;
    let mut collected = 0;
    let positive_weight = if found {
        stack.fld_m32(sphere[3]);
        stack.fcomp_m32(ZERO) & (C0 | C3) == 0
    } else {
        false
    };
    if positive_weight {
        let weight = sphere[3];
        for component in &mut sphere[..3] {
            stack.fld_m32(*component);
            stack.fdiv_m32(weight);
            *component = stack.fstp_m32();
        }
        sphere[3] = ZERO;
        let mut record = owner[0x57c / 4];
        for _ in 0..owner[0x580 / 4] {
            if matches!(record_kind(owner, base, host, record)?, 3 | 4) {
                let position = [
                    read(owner, base, host, record.wrapping_add(0x1c))?,
                    read(owner, base, host, record.wrapping_add(0x20))?,
                    read(owner, base, host, record.wrapping_add(0x24))?,
                ];
                squared_distance(stack, position, [sphere[0], sphere[1], sphere[2]]);
                stack.fadd_m32(read(owner, base, host, record.wrapping_add(0x38))?);
                stack.fld_m32(sphere[3]);
                if stack.fcomp_st1() & C0 != 0 {
                    sphere[3] = stack.fstp_m32();
                } else {
                    stack.fstp_st0();
                }
            }
            record = record.wrapping_add(RECORD_BYTES);
        }
        let mut mask = QUERY_MASK;
        let terrain = owner[0x44 / 4];
        (collected_count, collected) =
            host.collect(owner, terrain, &mut sphere, &mut mask, stack)?;
    }

    let mut remaining = owner[0x580 / 4];
    let mut offset = remaining.wrapping_sub(1).wrapping_mul(RECORD_BYTES);
    while remaining != 0 {
        let record = owner[0x57c / 4].wrapping_add(offset);
        let parent = read(owner, base, host, record.wrapping_add(8))?;
        let mut ordinal = parent.wrapping_add(1);
        while ordinal < owner[0x560 / 4] {
            let row = owner[0x55c / 4].wrapping_add(ordinal.wrapping_mul(PROVIDER_BYTES));
            if read(owner, base, host, row.wrapping_add(4))? == parent {
                stack.fld_m32(read(owner, base, host, row.wrapping_add(8))?);
                stack.fchs();
                let delta = stack.fstp_m32();
                host.owner_call(
                    owner,
                    PhysicalOwnerCall::ApplyDelta { ordinal, delta },
                    stack,
                )?;
            }
            ordinal = ordinal.wrapping_add(1);
        }

        stack.fld_m32(read(owner, base, host, record.wrapping_add(0x34))?);
        let active = stack.fcomp_m32(ZERO) & (C0 | C3) == 0;
        if active {
            match record_kind(owner, base, host, record)? {
                2 => {
                    let key = read(owner, base, host, record.wrapping_add(0x0c))?;
                    let queue = owner[0x40 / 4];
                    let object = host.find(owner, queue, key, stack)?;
                    if object != 0 {
                        if let Some(action) = host.query_action(owner, object, stack)? {
                            host.apply_action(owner, action, record, stack)?;
                        }
                    }
                }
                3 | 4 => {
                    let mut index = 0;
                    while index < owner[0x560 / 4] {
                        host.owner_call(
                            owner,
                            PhysicalOwnerCall::ApplyRecord {
                                ordinal: index,
                                record,
                            },
                            stack,
                        )?;
                        index = index.wrapping_add(1);
                    }
                    for index in 0..collected_count {
                        let object = read(
                            owner,
                            base,
                            host,
                            collected.wrapping_add(index.wrapping_mul(4)),
                        )?;
                        let scene = owner[0x1c / 4];
                        let scene_id = host.identity(owner, scene, stack)?;
                        let object_id = host.identity(owner, object, stack)?;
                        if scene_id != object_id && object != 0 {
                            if let Some(action) = host.query_action(owner, object, stack)? {
                                host.apply_action(owner, action, record, stack)?;
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        let mut index = 0;
        while index < owner[0x560 / 4] {
            let row = owner[0x55c / 4].wrapping_add(index.wrapping_mul(PROVIDER_BYTES));
            if read(owner, base, host, row.wrapping_add(0x28))? & 0x10 != 0 {
                host.update_provider(owner, index, record, stack)?;
            }
            index = index.wrapping_add(1);
        }

        let count = owner[0x580 / 4];
        if remaining < count {
            let start = owner[0x57c / 4].wrapping_add(offset);
            let bytes = count
                .wrapping_mul(RECORD_BYTES)
                .wrapping_sub(offset.wrapping_add(RECORD_BYTES));
            move_words(
                owner,
                base,
                host,
                start,
                start.wrapping_add(RECORD_BYTES),
                bytes,
            )?;
        }

        let next = owner[0x580 / 4].wrapping_sub(1);
        if next.wrapping_add(1) > owner[0x584 / 4] {
            let capacity = next.wrapping_add(1);
            let allocated = host.allocate(owner, capacity.wrapping_mul(RECORD_BYTES), stack)?;
            if allocated != 0 {
                if (next as i32) >= 0 {
                    for index in 0..capacity {
                        initialize_record(
                            owner,
                            base,
                            host,
                            allocated.wrapping_add(index.wrapping_mul(RECORD_BYTES)),
                        )?;
                    }
                }
                let current = owner[0x580 / 4];
                if current != 0 {
                    let previous = owner[0x57c / 4];
                    move_words(
                        owner,
                        base,
                        host,
                        allocated,
                        previous,
                        current.wrapping_mul(RECORD_BYTES),
                    )?;
                }
                let previous = owner[0x57c / 4];
                if previous != 0 {
                    host.release(owner, previous, stack)?;
                }
                owner[0x57c / 4] = allocated;
                owner[0x584 / 4] = capacity;
            }
        }
        owner[0x580 / 4] = next;
        remaining = remaining.wrapping_sub(1);
        offset = offset.wrapping_sub(RECORD_BYTES);
    }

    if owner[0x598 / 4] as u8 != 0 {
        host.owner_call(owner, PhysicalOwnerCall::Cascade { ordinal: 0 }, stack)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
