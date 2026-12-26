//! Effect.dll's per-manager material cache and synchronous wear lookup.

use super::RowAllocator;
use crate::manager::transforms::{read_word, write_word, EffectArithmetic, TransformError};
use fparkan_x87::ngi32::driver::Heap;
use std::{cell::Cell, cmp::Ordering};

/// The Scene IID 0x0d receiver's virtual slot +0x1c.
/// The text is the address of Effect's shared formatting buffer. The callback
/// can change the heap, including the manager and the caller's key, or reenter
/// `get_material_6400` before returning its raw result.
pub trait MaterialHost: RowAllocator {
    fn wear(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        text: u32,
        rva: u32,
        arithmetic: &mut EffectArithmetic<'_>,
    ) -> Result<u32, TransformError>;
}

fn byte(heap: &Heap, address: u32, rva: u32) -> Result<u8, TransformError> {
    if address == 0 || !heap.mapped(address) {
        Err(TransformError::Read { rva, address })
    } else {
        Ok(heap.byte(address, rva))
    }
}

fn put_byte(heap: &mut Heap, address: u32, value: u8, rva: u32) -> Result<(), TransformError> {
    heap.try_store_u8(address, value)
        .map_err(|address| TransformError::Write { rva, address })
}

// SCASB reads through the terminator even when only emptiness is used.
fn nonempty(heap: &Heap, address: u32, rva: u32) -> Result<bool, TransformError> {
    let mut at = address;
    let mut nonempty = false;
    loop {
        let value = byte(heap, at, rva)?;
        if value == 0 {
            return Ok(nonempty);
        }
        nonempty = true;
        at = at.wrapping_add(1);
    }
}

pub(super) fn equal(heap: &Heap, row: u32, key: u32) -> Result<bool, TransformError> {
    let fault = Cell::new(None);
    let order = fparkan_nres::strcmpi_307b0(
        |i| {
            if fault.get().is_some() {
                return 0;
            }
            match byte(heap, key.wrapping_add(i as u32), 0x1d1c0) {
                Ok(value) => value,
                Err(error) => {
                    fault.set(Some(error));
                    0
                }
            }
        },
        |i| {
            if fault.get().is_some() {
                return 0;
            }
            match byte(heap, row.wrapping_add(i as u32), 0x1d1c3) {
                Ok(value) => value,
                Err(error) => {
                    fault.set(Some(error));
                    0
                }
            }
        },
    );
    if let Some(error) = fault.get() {
        return Err(error);
    }
    Ok(order == Ordering::Equal)
}

// The single format at +0x20524 is "1\r\n0 %s\r\n".
fn format_name(heap: &mut Heap, name: u32, destination: u32) -> Result<(), TransformError> {
    let mut offset = 0u32;
    for &value in b"1\r\n0 " {
        put_byte(heap, destination.wrapping_add(offset), value, 0x14f95)?;
        offset = offset.wrapping_add(1);
    }
    let mut source = name;
    loop {
        let value = byte(heap, source, 0x14f95)?;
        if value == 0 {
            break;
        }
        put_byte(heap, destination.wrapping_add(offset), value, 0x14f95)?;
        source = source.wrapping_add(1);
        offset = offset.wrapping_add(1);
    }
    for &value in b"\r\n\0" {
        put_byte(heap, destination.wrapping_add(offset), value, 0x14f95)?;
        offset = offset.wrapping_add(1);
    }
    Ok(())
}

/// Effect.dll RVA 0x6400. Find or append a 68-byte material row.
///
/// The raw key is two adjacent NUL-terminated strings in 32-byte fields. The
/// callback runs before the key is copied and the cache count is reread.
///
/// # Errors
/// Returns the first inaccessible operand or host error. Earlier writes and
/// callback effects remain visible.
pub fn get_material_6400(
    heap: &mut Heap,
    image: u32,
    manager: u32,
    raw_key_address: u32,
    arithmetic: &mut EffectArithmetic<'_>,
    host: &mut impl MaterialHost,
) -> Result<u32, TransformError> {
    if !nonempty(heap, raw_key_address, 0x6414)?
        || !nonempty(heap, raw_key_address.wrapping_add(0x20), 0x6421)?
    {
        return Ok(u32::MAX);
    }
    let mut ordinal = 0u32;
    let mut offset = 0u32;
    let mut count = read_word(heap, manager.wrapping_add(0x7c), 0x6435)?;
    while ordinal < count {
        let rows = read_word(heap, manager.wrapping_add(0x78), 0x6440)?;
        let row = rows.wrapping_add(offset);
        if equal(heap, row, raw_key_address)?
            && equal(
                heap,
                row.wrapping_add(0x20),
                raw_key_address.wrapping_add(0x20),
            )?
        {
            let rows = read_word(heap, manager.wrapping_add(0x78), 0x647e)?;
            return read_word(
                heap,
                rows.wrapping_add(ordinal.wrapping_mul(0x44))
                    .wrapping_add(0x40),
                0x648b,
            );
        }
        count = read_word(heap, manager.wrapping_add(0x7c), 0x646d)?;
        ordinal = ordinal.wrapping_add(1);
        offset = offset.wrapping_add(0x44);
    }

    let text = image.wrapping_add(0x23b70);
    format_name(heap, raw_key_address.wrapping_add(0x20), text)?;
    let receiver = read_word(heap, manager.wrapping_add(0x10), 0x64a9)?;
    if receiver == 0 {
        return Err(TransformError::Read {
            rva: 0x64af,
            address: 0,
        });
    }
    let handle = host
        .wear(heap, receiver, text, 0x64b7, arithmetic)?
        .wrapping_shl(16);
    let count = read_word(heap, manager.wrapping_add(0x7c), 0x64c0)?;
    let mut row = [0u32; 17];
    for (i, word) in row[..16].iter_mut().enumerate() {
        *word = read_word(heap, raw_key_address.wrapping_add(i as u32 * 4), 0x64d0)?;
    }
    row[16] = handle;
    let next = count.wrapping_add(1);
    let capacity = next.wrapping_add(1);
    if capacity > read_word(heap, manager.wrapping_add(0x80), 0x64d5)? {
        let block = host.allocate(heap, capacity.wrapping_mul(0x44), 0x64fc)?;
        if block != 0 {
            if next as i32 >= 0 {
                let mut at = block;
                for _ in 0..capacity {
                    put_byte(heap, at, 0, 0x6519)?;
                    put_byte(heap, at.wrapping_add(0x20), 0, 0x651d)?;
                    write_word(heap, at.wrapping_add(0x40), 0, 0x6521)?;
                    at = at.wrapping_add(0x44);
                }
            }
            let length = read_word(heap, manager.wrapping_add(0x7c), 0x652d)?;
            if length != 0 {
                let old = read_word(heap, manager.wrapping_add(0x78), 0x6536)?;
                let words = length.wrapping_mul(17).wrapping_shl(2) >> 2;
                for i in 0..words {
                    let delta = i.wrapping_mul(4);
                    let value = read_word(heap, old.wrapping_add(delta), 0x6548)?;
                    write_word(heap, block.wrapping_add(delta), value, 0x6548)?;
                }
            }
            let old = read_word(heap, manager.wrapping_add(0x78), 0x6555)?;
            if old != 0 {
                host.free(heap, old, 0x655d)?;
            }
            write_word(heap, manager.wrapping_add(0x78), block, 0x656c)?;
            write_word(heap, manager.wrapping_add(0x80), capacity, 0x656f)?;
        }
    }
    let rows = read_word(heap, manager.wrapping_add(0x78), 0x6579)?;
    write_word(heap, manager.wrapping_add(0x7c), next, 0x657e)?;
    let destination = rows.wrapping_add(count.wrapping_mul(0x44));
    for (i, value) in row.into_iter().enumerate() {
        write_word(heap, destination.wrapping_add(i as u32 * 4), value, 0x6594)?;
    }
    Ok(handle)
}

#[cfg(test)]
mod tests;
