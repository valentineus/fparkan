//! Effect.dll resource array resizing.

use super::RowAllocator;
use crate::manager::transforms::{read_word, write_word, TransformError};
use fparkan_x87::ngi32::driver::Heap;

fn clear_byte(heap: &mut Heap, address: u32, rva: u32) -> Result<(), TransformError> {
    heap.try_store_u8(address, 0)
        .map_err(|address| TransformError::Write { rva, address })
}

/// Effect.dll RVA 0x4f60. Resize the 64-byte resource rows.
///
/// # Errors
/// Returns the first inaccessible operand or allocator error. Earlier writes
/// and allocator effects remain visible.
pub fn resize_rows_4f60(
    heap: &mut Heap,
    header: u32,
    requested: u32,
    allocator: &mut impl RowAllocator,
) -> Result<(), TransformError> {
    let capacity = (requested & !3).wrapping_add(4);
    if capacity > read_word(heap, header.wrapping_add(0x0c), 0x4f73)? {
        let block = allocator.allocate(heap, capacity.wrapping_shl(6), 0x4f83)?;
        if block != 0 {
            if capacity.wrapping_sub(1) as i32 >= 0 {
                let mut row = block;
                let mut remaining = capacity;
                loop {
                    clear_byte(heap, row, 0x4f9d)?;
                    clear_byte(heap, row.wrapping_add(0x20), 0x4fa0)?;
                    row = row.wrapping_add(0x40);
                    remaining = remaining.wrapping_sub(1);
                    if remaining == 0 {
                        break;
                    }
                }
            }
            let length = read_word(heap, header.wrapping_add(8), 0x4faa)?;
            if length != 0 {
                let source = read_word(heap, header.wrapping_add(4), 0x4fb1)?;
                let words = length.wrapping_shl(6) >> 2;
                for i in 0..words {
                    let offset = i.wrapping_mul(4);
                    let value = read_word(heap, source.wrapping_add(offset), 0x4fbf)?;
                    write_word(heap, block.wrapping_add(offset), value, 0x4fbf)?;
                }
            }
            let old = read_word(heap, header.wrapping_add(4), 0x4fcd)?;
            if old != 0 {
                allocator.free(heap, old, 0x4fd5)?;
            }
            write_word(heap, header.wrapping_add(0x0c), capacity, 0x4fe1)?;
            write_word(heap, header.wrapping_add(4), block, 0x4fe4)?;
        }
    }
    write_word(heap, header.wrapping_add(8), requested, 0x4fe7)
}

/// Effect.dll RVA 0x5000. Resize the array of resource pointers.
///
/// # Errors
/// Returns the first inaccessible operand or allocator error. Earlier writes
/// and allocator effects remain visible.
pub fn resize_slots_5000(
    heap: &mut Heap,
    header: u32,
    requested: u32,
    allocator: &mut impl RowAllocator,
) -> Result<(), TransformError> {
    let capacity = (requested & !3).wrapping_add(4);
    if capacity > read_word(heap, header.wrapping_add(0x0c), 0x5013)? {
        let block = allocator.allocate(heap, capacity.wrapping_shl(2), 0x5025)?;
        if block != 0 {
            let length = read_word(heap, header.wrapping_add(8), 0x5035)?;
            if length != 0 {
                let source = read_word(heap, header.wrapping_add(4), 0x503c)?;
                for i in 0..length {
                    let offset = i.wrapping_mul(4);
                    let value = read_word(heap, source.wrapping_add(offset), 0x5042)?;
                    write_word(heap, block.wrapping_add(offset), value, 0x5042)?;
                }
            }
            let old = read_word(heap, header.wrapping_add(4), 0x5049)?;
            if old != 0 {
                allocator.free(heap, old, 0x5051)?;
            }
            write_word(heap, header.wrapping_add(0x0c), capacity, 0x505d)?;
            write_word(heap, header.wrapping_add(4), block, 0x5060)?;
        }
    }
    write_word(heap, header.wrapping_add(8), requested, 0x5063)
}

#[cfg(test)]
mod tests;
