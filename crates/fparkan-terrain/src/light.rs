//! Terrain.dll LightManager and its 0x5c-byte light records.

use fparkan_x87::ngi32::{
    driver::{delete_block, new_block, DriverCom, Heap},
    fast::rotate_vector_1ca00,
};

pub mod lifecycle;
#[cfg(test)]
mod tests;

const VTABLE: u32 = 0x1006_6184;
const ROW_BYTES: u32 = 0x5c;
const FREE: u32 = 0x4000_0000;
const LOCAL_EXCLUSION: u32 = 0x8000_0000;

/// The two Terrain image cells used by the light methods.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LightGlobals {
    /// Terrain.dll +0x733f8, set by 0x4c9f0.
    pub mask_733f8: u32,
    /// Terrain.dll +0x640f8, the current FastProc table pointer in the shared heap.
    pub fast_proc_640f8: u32,
}

/// Checked boundaries for the native operations that cannot continue in Rust.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LightError {
    Read {
        rva: u32,
        address: u32,
    },
    Write {
        rva: u32,
        address: u32,
    },
    InvalidId {
        rva: u32,
        caller: u32,
        id: u32,
        count: u32,
    },
    InvalidCount {
        rva: u32,
        count: u32,
    },
    QueryRejected {
        rva: u32,
        world: u32,
    },
    MissingBinding {
        rva: u32,
        receiver: u32,
        slot: u32,
    },
    MissingAlpha {
        rva: u32,
    },
    MissingRegistration {
        rva: u32,
        manager: u32,
    },
    Delete {
        rva: u32,
        address: u32,
    },
}

impl std::fmt::Display for LightError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Terrain.dll light operation: {self:?}")
    }
}

impl std::error::Error for LightError {}

/// Allocations use the same address space as the owner and its rows.
pub trait LightAllocator {
    fn light_new(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> u32;
    fn light_delete(&mut self, heap: &mut Heap, address: u32, rva: u32);
}

impl<T: DriverCom> LightAllocator for T {
    fn light_new(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> u32 {
        new_block(heap, self, bytes, rva)
    }

    fn light_delete(&mut self, heap: &mut Heap, address: u32, rva: u32) {
        delete_block(heap, self, address, rva);
    }
}

/// External virtual calls. The default owner and FastProc dispatches use the
/// current table pointers, and reject an unknown binding at the call site.
pub trait LightHost: LightAllocator {
    fn query_world(
        &mut self,
        _heap: &mut Heap,
        world: u32,
        _iid: u32,
        _out: u32,
    ) -> Result<u32, LightError> {
        Err(LightError::MissingBinding {
            rva: 0x4be07,
            receiver: world,
            slot: 0,
        })
    }

    fn get_matrix(
        &mut self,
        _heap: &mut Heap,
        _globals: &mut LightGlobals,
        _mxcsr: &mut u32,
        receiver: u32,
        _selector: u32,
        _out: &mut u32,
    ) -> Result<u32, LightError> {
        Err(LightError::MissingBinding {
            rva: 0x4c524,
            receiver,
            slot: 0x20,
        })
    }

    fn enabled(
        &mut self,
        heap: &mut Heap,
        table: u32,
        owner: u32,
        id: u32,
    ) -> Result<u32, LightError> {
        if table != VTABLE {
            return Err(LightError::MissingBinding {
                rva: 0x4c6cd,
                receiver: table,
                slot: 0x2c,
            });
        }
        enabled_4c5c0(heap, owner, id)
    }

    fn set_mode(
        &mut self,
        heap: &mut Heap,
        table: u32,
        owner: u32,
        id: u32,
        value: u32,
    ) -> Result<u32, LightError> {
        if table != VTABLE {
            return Err(LightError::MissingBinding {
                rva: 0x4c779,
                receiver: table,
                slot: 0x18,
            });
        }
        set_mode_4c1d0(heap, owner, id, value)
    }

    fn rotate(
        &mut self,
        entry: u32,
        matrix: &[u32; 16],
        vector: [u32; 3],
        mxcsr: &mut u32,
    ) -> Result<[u32; 3], LightError> {
        if entry != 0x1001_ca00 {
            return Err(LightError::MissingBinding {
                rva: 0x4c565,
                receiver: entry,
                slot: 0x8c,
            });
        }
        Ok(rotate_vector_1ca00(matrix, vector, mxcsr))
    }
}

pub(crate) fn read(heap: &Heap, address: u32, rva: u32) -> Result<u32, LightError> {
    let mut bytes = [0; 4];
    for (i, byte) in bytes.iter_mut().enumerate() {
        let at = address.wrapping_add(i as u32);
        if !heap.mapped(at) {
            return Err(LightError::Read { rva, address: at });
        }
        *byte = heap.byte(at, rva);
    }
    Ok(u32::from_le_bytes(bytes))
}

pub(crate) fn write(heap: &mut Heap, address: u32, value: u32, rva: u32) -> Result<(), LightError> {
    heap.try_store_u32(address, value)
        .map_err(|address| LightError::Write { rva, address })
}

fn row_address(base: u32, id: u32) -> u32 {
    base.wrapping_add(id.wrapping_mul(ROW_BYTES))
}

fn check_id(heap: &Heap, owner: u32, id: u32, caller: u32) -> Result<(), LightError> {
    let count = read(heap, owner.wrapping_add(0x10), caller)?;
    if id >= count {
        return Err(LightError::InvalidId {
            rva: 0x4fe60,
            caller,
            id,
            count,
        });
    }
    Ok(())
}

fn checked_row(
    heap: &Heap,
    owner: u32,
    id: u32,
    caller: u32,
    base_rva: u32,
) -> Result<u32, LightError> {
    check_id(heap, owner, id, caller)?;
    Ok(row_address(
        read(heap, owner.wrapping_add(0xc), base_rva)?,
        id,
    ))
}

/// Terrain.dll RVA 0x4c8e0, return the raw active-light count.
pub fn active_count_4c8e0(heap: &Heap, owner: u32) -> Result<u32, LightError> {
    read(heap, owner.wrapping_add(0x18), 0x4c8e4)
}

/// Terrain.dll RVA 0x4c8f0, return the raw local-light count.
pub fn local_count_4c8f0(heap: &Heap, owner: u32) -> Result<u32, LightError> {
    read(heap, owner.wrapping_add(0x1c), 0x4c8f4)
}

/// Terrain.dll RVA 0x4c9f0, OR the twelve image words into the mask cell.
pub fn sync_mask_4c9f0(globals: &mut LightGlobals, image_words_66144: &[u32; 12]) {
    let image_words = image_words_66144;
    let order = [8, 7, 6, 5, 4, 3, 2, 1, 11, 0];
    let mut mask = image_words[10];
    // The first two loads are +0x6616c and +0x66168.
    mask |= image_words[9];
    for i in order {
        mask |= image_words[i];
    }
    globals.mask_733f8 = mask;
}

/// Terrain.dll RVA 0x4ca60, initialize only the size and mask fields.
pub fn construct_row_4ca60(
    heap: &mut Heap,
    globals: &LightGlobals,
    row: u32,
) -> Result<u32, LightError> {
    write(heap, row.wrapping_add(0x58), globals.mask_733f8, 0x4ca68)?;
    write(heap, row, 0x50, 0x4ca6b)?;
    Ok(row)
}

fn allocate_rows(
    host: &mut impl LightHost,
    heap: &mut Heap,
    globals: &LightGlobals,
    count: u32,
    rva: u32,
    inline: Option<(u32, u32)>,
) -> Result<u32, LightError> {
    let base = host.light_new(heap, count.wrapping_mul(ROW_BYTES), rva);
    // The inline 0x4c900 constructor loop tests the sign of count - 1.
    let initialize = if inline.is_some() {
        (count.wrapping_sub(1) as i32) >= 0
    } else {
        (count as i32) > 0
    };
    if base != 0 && initialize {
        for i in 0..count {
            let row = row_address(base, i);
            if let Some((mask_rva, size_rva)) = inline {
                write(heap, row.wrapping_add(0x58), globals.mask_733f8, mask_rva)?;
                write(heap, row, 0x50, size_rva)?;
            } else {
                construct_row_4ca60(heap, globals, row)?;
            }
        }
    }
    Ok(base)
}

fn copy_rows(
    heap: &mut Heap,
    dst: u32,
    src: u32,
    count: u32,
    read_rva: u32,
    write_rva: u32,
) -> Result<(), LightError> {
    // REP MOVSD uses the low 32 bits of count * row size.
    let words = count.wrapping_mul(ROW_BYTES) >> 2;
    for i in 0..words {
        let offset = i.wrapping_mul(4);
        let value = read(heap, src.wrapping_add(offset), read_rva)?;
        write(heap, dst.wrapping_add(offset), value, write_rva)?;
    }
    Ok(())
}

/// Terrain.dll RVA 0x4bd40, allocate and construct a light manager.
pub fn create_4bd40(
    host: &mut impl LightHost,
    heap: &mut Heap,
    globals: &mut LightGlobals,
    count: u32,
    selectors: u32,
    world: u32,
    alpha: Option<u32>,
) -> Result<u32, LightError> {
    let owner = host.light_new(heap, 0x20, 0x4bd42);
    if owner == 0 {
        return Ok(0);
    }
    construct_4bd70(host, heap, globals, owner, count, selectors, world, alpha)
}

/// Terrain.dll RVA 0x4bd70. The positive-count path reads a caller stack word
/// for alpha. The zero-count path never reads it.
#[allow(clippy::too_many_arguments)]
pub fn construct_4bd70(
    host: &mut impl LightHost,
    heap: &mut Heap,
    globals: &mut LightGlobals,
    owner: u32,
    count: u32,
    selectors: u32,
    world: u32,
    alpha: Option<u32>,
) -> Result<u32, LightError> {
    write(heap, owner, 0x1006_61e0, 0x4bd97)?;
    let base = allocate_rows(host, heap, globals, 20, 0x4bd9e, None)?;
    write(heap, owner.wrapping_add(0xc), base, 0x4bdd0)?;
    write(heap, owner.wrapping_add(0x14), 20, 0x4bdd3)?;
    write(heap, owner.wrapping_add(0x10), 0, 0x4bdda)?;
    write(heap, owner, VTABLE, 0x4bdf0)?;
    write(heap, owner.wrapping_add(4), world, 0x4bdf7)?;
    if world != 0 && host.query_world(heap, world, 6, owner.wrapping_add(8))? == 0 {
        return Err(LightError::QueryRejected {
            rva: 0x4be1c,
            world,
        });
    }
    if (count as i32) < 0 {
        return Err(LightError::InvalidCount {
            rva: 0x4be38,
            count,
        });
    }
    if count != 0 {
        if read(heap, owner.wrapping_add(0xc), 0x4be45)? == 0 {
            let base = allocate_rows(host, heap, globals, 20, 0x4be51, None)?;
            write(heap, owner.wrapping_add(0xc), base, 0x4be7f)?;
        }
        let old_count = read(heap, owner.wrapping_add(0x10), 0x4be82)?;
        let capacity = read(heap, owner.wrapping_add(0x14), 0x4be85)?;
        let total = old_count.wrapping_add(count);
        let published_count = if (total as i32) > (capacity as i32) {
            let new_capacity = total.wrapping_add(20);
            let new_base = allocate_rows(host, heap, globals, new_capacity, 0x4be9d, None)?;
            let capacity = read(heap, owner.wrapping_add(0x14), 0x4bec8)?;
            let old_base = read(heap, owner.wrapping_add(0xc), 0x4becb)?;
            copy_rows(heap, new_base, old_base, capacity, 0x4bee0, 0x4bee0)?;
            let old_base = read(heap, owner.wrapping_add(0xc), 0x4bee9)?;
            host.light_delete(heap, old_base, 0x4beed);
            let current = read(heap, owner.wrapping_add(0x10), 0x4bef2)?;
            let updated = current.wrapping_add(count);
            write(heap, owner.wrapping_add(0xc), new_base, 0x4befc)?;
            write(
                heap,
                owner.wrapping_add(0x14),
                updated.wrapping_add(20),
                0x4bf05,
            )?;
            write(heap, owner.wrapping_add(0x10), updated, 0x4bf0a)?;
            updated
        } else {
            write(heap, owner.wrapping_add(0x10), total, 0x4bf0a)?;
            total
        };
        let mut i = 0u32;
        if (published_count as i32) > 0 {
            loop {
                let base = read(heap, owner.wrapping_add(0xc), 0x4bf45)?;
                let selector = read(heap, selectors.wrapping_add(i.wrapping_mul(4)), 0x4bf48)?;
                let row = row_address(base, i);
                write(heap, row.wrapping_add(4), selector, 0x4bf4d)?;
                let row = row_address(read(heap, owner.wrapping_add(0xc), 0x4bf51)?, i);
                for (offset, value, rva) in [
                    (0x24, 0x3f80_0000, 0x4bf5c),
                    (0x28, 0, 0x4bf62),
                    (0x2c, 0, 0x4bf65),
                ] {
                    write(heap, row.wrapping_add(offset), value, rva)?;
                }
                let row = row_address(read(heap, owner.wrapping_add(0xc), 0x4bf68)?, i);
                for (offset, value, rva) in [
                    (8, 0x3f80_0000, 0x4bf76),
                    (0xc, 0x3f80_0000, 0x4bf7c),
                    (0x10, 0x3f80_0000, 0x4bf83),
                ] {
                    write(heap, row.wrapping_add(offset), value, rva)?;
                }
                write(
                    heap,
                    row.wrapping_add(0x14),
                    alpha.ok_or(LightError::MissingAlpha { rva: 0x4bf86 })?,
                    0x4bf8a,
                )?;
                let row = row_address(read(heap, owner.wrapping_add(0xc), 0x4bf8d)?, i);
                write(heap, row.wrapping_add(0x4c), 0, 0x4bf93)?;
                let row = row_address(read(heap, owner.wrapping_add(0xc), 0x4bf97)?, i);
                write(heap, row.wrapping_add(0x50), 0, 0x4bf9a)?;
                i = i.wrapping_add(1);
                if (i as i32) >= (read(heap, owner.wrapping_add(0x10), 0x4bf9e)? as i32) {
                    break;
                }
            }
        }
    }
    write(heap, owner.wrapping_add(0x18), 0, 0x4bfab)?;
    write(heap, owner.wrapping_add(0x1c), 0, 0x4bfae)?;
    Ok(owner)
}

/// Terrain.dll RVA 0x4c900, append one row to the owner array at `array`.
pub fn append_4c900(
    host: &mut impl LightHost,
    heap: &mut Heap,
    globals: &LightGlobals,
    array: u32,
) -> Result<u32, LightError> {
    if read(heap, array, 0x4c904)? == 0 {
        let base = allocate_rows(host, heap, globals, 20, 0x4c90e, Some((0x4c927, 0x4c92a)))?;
        write(heap, array, base, 0x4c93a)?;
    }
    let capacity = read(heap, array.wrapping_add(8), 0x4c93c)?;
    let count = read(heap, array.wrapping_add(4), 0x4c93f)?;
    if count == capacity {
        let new_capacity = count.wrapping_add(20);
        let new_base = allocate_rows(
            host,
            heap,
            globals,
            new_capacity,
            0x4c957,
            Some((0x4c973, 0x4c976)),
        )?;
        let capacity = read(heap, array.wrapping_add(8), 0x4c988)?;
        let old_base = read(heap, array, 0x4c98b)?;
        copy_rows(heap, new_base, old_base, capacity, 0x4c99f, 0x4c99f)?;
        let old_base = read(heap, array, 0x4c9a8)?;
        host.light_delete(heap, old_base, 0x4c9ab);
        let capacity = read(heap, array.wrapping_add(8), 0x4c9b0)?;
        write(heap, array, new_base, 0x4c9b9)?;
        write(
            heap,
            array.wrapping_add(8),
            capacity.wrapping_add(20),
            0x4c9bc,
        )?;
    }
    let index = read(heap, array.wrapping_add(4), 0x4c9c0)?;
    write(heap, array.wrapping_add(4), index.wrapping_add(1), 0x4c9c7)?;
    Ok(index)
}

/// Terrain.dll RVA 0x4c600, reuse the first free row or append one.
pub fn allocate_4c600(
    host: &mut impl LightHost,
    heap: &mut Heap,
    globals: &LightGlobals,
    owner: u32,
    selector: u32,
) -> Result<u32, LightError> {
    let count = read(heap, owner.wrapping_add(0x10), 0x4c608)?;
    let mut index = 0u32;
    if (count as i32) > 0 {
        let mut flag = read(heap, owner.wrapping_add(0xc), 0x4c60f)?.wrapping_add(0x50);
        while (index as i32) < (count as i32) {
            if read(heap, flag, 0x4c618)? == FREE {
                break;
            }
            index = index.wrapping_add(1);
            flag = flag.wrapping_add(ROW_BYTES);
        }
    }
    if (index as i32) >= (count as i32) {
        index = append_4c900(host, heap, globals, owner.wrapping_add(0xc))?;
    }
    let base = read(heap, owner.wrapping_add(0xc), 0x4c632)?;
    let offset = index.wrapping_mul(ROW_BYTES);
    write(
        heap,
        base.wrapping_add(offset).wrapping_add(4),
        selector,
        0x4c643,
    )?;
    let base = read(heap, owner.wrapping_add(0xc), 0x4c647)?;
    write(
        heap,
        base.wrapping_add(offset).wrapping_add(0x50),
        0,
        0x4c64a,
    )?;
    let base = read(heap, owner.wrapping_add(0xc), 0x4c652)?;
    write(
        heap,
        base.wrapping_add(offset).wrapping_add(0x4c),
        0,
        0x4c654,
    )?;
    let base = read(heap, owner.wrapping_add(0xc), 0x4c65c)?;
    write(
        heap,
        base.wrapping_add(offset).wrapping_add(0x58),
        globals.mask_733f8,
        0x4c664,
    )?;
    Ok(index)
}

/// Terrain.dll RVA 0x4c5c0, query the mode's low bit.
pub fn enabled_4c5c0(heap: &Heap, owner: u32, id: u32) -> Result<u32, LightError> {
    let row = checked_row(heap, owner, id, 0x4c5ca, 0x4c5e3)?;
    Ok(read(heap, row.wrapping_add(0x4c), 0x4c5f0)? & 1)
}

/// Terrain.dll RVA 0x4c1d0, update the enabled bit and the two counters.
pub fn set_mode_4c1d0(heap: &mut Heap, owner: u32, id: u32, value: u32) -> Result<u32, LightError> {
    let row = checked_row(heap, owner, id, 0x4c1da, 0x4c1f3)?;
    let mode = read(heap, row.wrapping_add(0x4c), 0x4c20a)?;
    let old = mode & 1;
    let next = if value != 0 { mode | 1 } else { mode & !1 };
    write(heap, row.wrapping_add(0x4c), next, 0x4c220)?;
    let row = row_address(read(heap, owner.wrapping_add(0xc), 0x4c222)?, id);
    let bit = read(heap, row.wrapping_add(0x4c), 0x4c227)? & 1;
    if old == bit {
        return Ok(bit);
    }
    let active = read(heap, owner.wrapping_add(0x18), 0x4c231)?;
    if bit != 0 {
        write(
            heap,
            owner.wrapping_add(0x18),
            active.wrapping_add(1),
            0x4c239,
        )?;
        let flags = read(heap, row.wrapping_add(0x50), 0x4c23c)?;
        if flags & LOCAL_EXCLUSION == 0 {
            let local = read(heap, owner.wrapping_add(0x1c), 0x4c246)?.wrapping_add(1);
            write(heap, owner.wrapping_add(0x1c), local, 0x4c24a)?;
            return Ok(local);
        }
        Ok(flags)
    } else {
        write(
            heap,
            owner.wrapping_add(0x18),
            active.wrapping_sub(1),
            0x4c253,
        )?;
        let flags = read(heap, row.wrapping_add(0x50), 0x4c256)?;
        if flags & LOCAL_EXCLUSION == 0 {
            let local = read(heap, owner.wrapping_add(0x1c), 0x4c260)?.wrapping_sub(1);
            write(heap, owner.wrapping_add(0x1c), local, 0x4c260)?;
        }
        Ok(flags)
    }
}

/// Terrain.dll RVA 0x4c670, OR flags except the free marker.
pub fn set_flags_4c670(
    host: &mut impl LightHost,
    heap: &mut Heap,
    owner: u32,
    id: u32,
    flags: u32,
) -> Result<u32, LightError> {
    let row = checked_row(heap, owner, id, 0x4c67a, 0x4c693)?;
    let old = read(heap, row.wrapping_add(0x50), 0x4c6ac)?;
    write(heap, row.wrapping_add(0x50), old | (flags & !FREE), 0x4c6b6)?;
    let row = row_address(read(heap, owner.wrapping_add(0xc), 0x4c6b8)?, id);
    let difference = read(heap, row.wrapping_add(0x50), 0x4c6bc)? ^ old;
    if difference & LOCAL_EXCLUSION == 0 {
        return Ok(difference);
    }
    let table = read(heap, owner, 0x4c6c9)?;
    let enabled = host.enabled(heap, table, owner, id)?;
    if enabled != 0 {
        let local = read(heap, owner.wrapping_add(0x1c), 0x4c6d4)?.wrapping_sub(1);
        write(heap, owner.wrapping_add(0x1c), local, 0x4c6d4)?;
    }
    Ok(enabled)
}

/// Terrain.dll RVA 0x4c750, disable a light then mark its current row free.
pub fn retire_4c750(
    host: &mut impl LightHost,
    heap: &mut Heap,
    owner: u32,
    id: u32,
) -> Result<u32, LightError> {
    check_id(heap, owner, id, 0x4c75a)?;
    let table = read(heap, owner, 0x4c773)?;
    let result = host.set_mode(heap, table, owner, id, 0)?;
    let row = row_address(read(heap, owner.wrapping_add(0xc), 0x4c77c)?, id);
    write(heap, row.wrapping_add(0x50), FREE, 0x4c789)?;
    Ok(result)
}

/// Terrain.dll RVA 0x4c0b0, store the four raw color words.
pub fn set_color_4c0b0(
    heap: &mut Heap,
    owner: u32,
    id: u32,
    color: [u32; 4],
) -> Result<u32, LightError> {
    let row = checked_row(heap, owner, id, 0x4c0ba, 0x4c0d3)?;
    for (i, rva) in [0x4c0ec, 0x4c0f2, 0x4c0f9, 0x4c0fc].into_iter().enumerate() {
        write(heap, row.wrapping_add(8 + i as u32 * 4), color[i], rva)?;
    }
    Ok(color[2])
}

/// Terrain.dll RVA 0x4c840, update bit 1 and return the mode-field address.
pub fn set_bit_4c840(heap: &mut Heap, owner: u32, id: u32, value: u32) -> Result<u32, LightError> {
    let row = checked_row(heap, owner, id, 0x4c84a, 0x4c863)?;
    let address = row.wrapping_add(0x4c);
    let old = read(heap, address, if value != 0 { 0x4c87c } else { 0x4c88f })?;
    let next = if value != 0 { old & !2 } else { old | 2 };
    write(
        heap,
        address,
        next,
        if value != 0 { 0x4c87c } else { 0x4c89a },
    )?;
    Ok(address)
}

/// Terrain.dll RVA 0x4c4d0, set a direction in the requested coordinate mode.
pub fn set_direction_4c4d0(
    host: &mut impl LightHost,
    heap: &mut Heap,
    globals: &mut LightGlobals,
    mxcsr: &mut u32,
    owner: u32,
    id: u32,
    mode: u32,
    direction: [u32; 3],
) -> Result<u32, LightError> {
    let row = checked_row(heap, owner, id, 0x4c4de, 0x4c4f7)?;
    let vector = match mode {
        0 => direction,
        2 => {
            let receiver = read(heap, owner.wrapping_add(8), 0x4c517)?;
            if receiver == 0 {
                return Err(LightError::Read {
                    rva: 0x4c521,
                    address: 0,
                });
            }
            let mut matrix_address = id;
            host.get_matrix(heap, globals, mxcsr, receiver, 2, &mut matrix_address)?;
            let mut matrix = [0; 16];
            for (i, word) in matrix.iter_mut().enumerate() {
                *word = read(heap, matrix_address.wrapping_add(i as u32 * 4), 0x4c543)?;
            }
            let table = globals.fast_proc_640f8;
            if table == 0 {
                return Err(LightError::Read {
                    rva: 0x4c565,
                    address: 0x8c,
                });
            }
            let entry = read(heap, table.wrapping_add(0x8c), 0x4c565)?;
            host.rotate(entry, &matrix, direction, mxcsr)?
        }
        _ => return Ok(mode.wrapping_sub(2)),
    };
    let rvas = if mode == 0 {
        [0x4c59d, 0x4c59f, 0x4c5a2]
    } else {
        [0x4c574, 0x4c57a, 0x4c581]
    };
    for (i, rva) in rvas.into_iter().enumerate() {
        write(heap, row.wrapping_add(0x24 + i as u32 * 4), vector[i], rva)?;
    }
    Ok(vector[2])
}
