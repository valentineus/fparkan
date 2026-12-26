//! Effect.dll sound catalog arrays, handle rows and key comparison.

use super::{material::equal, RowAllocator};
use crate::manager::transforms::{read_word, write_word, TransformError};
use fparkan_x87::ngi32::driver::Heap;

fn put_byte(heap: &mut Heap, address: u32, value: u8, rva: u32) -> Result<(), TransformError> {
    heap.try_store_u8(address, value)
        .map_err(|address| TransformError::Write { rva, address })
}

// The three native constructors initialize their common 16-byte header.
fn construct_header(
    heap: &mut Heap,
    object: u32,
    image: u32,
    entry: u32,
    table: u32,
) -> Result<u32, TransformError> {
    for (offset, rva) in [(4, entry + 4), (8, entry + 7), (12, entry + 10)] {
        write_word(heap, object.wrapping_add(offset), 0, rva)?;
    }
    write_word(heap, object, image.wrapping_add(table), entry + 13)?;
    Ok(object)
}

/// Effect.dll RVA 0x6990. Construct the sound archive interface array header.
pub fn construct_sound_archives_6990(
    heap: &mut Heap,
    object: u32,
    image: u32,
) -> Result<u32, TransformError> {
    construct_header(heap, object, image, 0x6990, 0x1e4f0)
}

/// Effect.dll RVA 0x69b0. Construct the sound word array header.
pub fn construct_sound_words_69b0(
    heap: &mut Heap,
    object: u32,
    image: u32,
) -> Result<u32, TransformError> {
    construct_header(heap, object, image, 0x69b0, 0x1e4f8)
}

/// Effect.dll RVA 0x6a70. Construct the sound payload pointer array header.
pub fn construct_sound_payloads_6a70(
    heap: &mut Heap,
    object: u32,
    image: u32,
) -> Result<u32, TransformError> {
    construct_header(heap, object, image, 0x6a70, 0x1e5f8)
}

/// Effect.dll RVA 0x6ac0. Append a 64-byte sound key and return its ordinal.
/// The source is read after publication of the new count and may alias it.
pub fn append_sound_key_6ac0(
    heap: &mut Heap,
    header: u32,
    source: u32,
    allocator: &mut impl RowAllocator,
) -> Result<u32, TransformError> {
    let ordinal = read_word(heap, header.wrapping_add(8), 0x6ac8)?;
    let next = ordinal.wrapping_add(1);
    let capacity = (next & !3).wrapping_add(4);
    if capacity > read_word(heap, header.wrapping_add(12), 0x6ae0)? {
        let block = allocator.allocate(heap, capacity.wrapping_shl(6), 0x6af0)?;
        if block != 0 {
            if capacity.wrapping_sub(1) as i32 >= 0 {
                for i in 0..capacity {
                    let row = block.wrapping_add(i.wrapping_mul(64));
                    put_byte(heap, row, 0, 0x6b0a)?;
                    put_byte(heap, row.wrapping_add(0x20), 0, 0x6b0d)?;
                }
            }
            let length = read_word(heap, header.wrapping_add(8), 0x6b17)?;
            if length != 0 {
                let old = read_word(heap, header.wrapping_add(4), 0x6b1e)?;
                let words = length.wrapping_shl(6) >> 2;
                for i in 0..words {
                    let delta = i.wrapping_mul(4);
                    let value = read_word(heap, old.wrapping_add(delta), 0x6b2b)?;
                    write_word(heap, block.wrapping_add(delta), value, 0x6b2b)?;
                }
            }
            let old = read_word(heap, header.wrapping_add(4), 0x6b38)?;
            if old != 0 {
                allocator.free(heap, old, 0x6b40)?;
            }
            write_word(heap, header.wrapping_add(12), capacity, 0x6b4c)?;
            write_word(heap, header.wrapping_add(4), block, 0x6b4f)?;
        }
    }
    let data = read_word(heap, header.wrapping_add(4), 0x6b56)?;
    write_word(heap, header.wrapping_add(8), next, 0x6b5c)?;
    let destination = data.wrapping_add(ordinal.wrapping_shl(6));
    for i in 0..16u32 {
        let value = read_word(heap, source.wrapping_add(i * 4), 0x6b6e)?;
        write_word(heap, destination.wrapping_add(i * 4), value, 0x6b6e)?;
    }
    Ok(ordinal)
}

/// Effect.dll RVA 0x6b80. Append a word and return the previous count.
pub fn append_sound_word_6b80(
    heap: &mut Heap,
    header: u32,
    source: u32,
    allocator: &mut impl RowAllocator,
) -> Result<u32, TransformError> {
    append_sound_word_from(heap, header, allocator, |heap| {
        read_word(heap, source, 0x6bfe)
    })
}

// The source may be a native stack word or alias the destination header.
// Read it after publishing the new count.
pub(super) fn append_sound_word_from(
    heap: &mut Heap,
    header: u32,
    allocator: &mut impl RowAllocator,
    source: impl FnOnce(&Heap) -> Result<u32, TransformError>,
) -> Result<u32, TransformError> {
    let ordinal = read_word(heap, header.wrapping_add(8), 0x6b88)?;
    let next = ordinal.wrapping_add(1);
    let capacity = (next & !3).wrapping_add(4);
    if capacity > read_word(heap, header.wrapping_add(12), 0x6ba2)? {
        let block = allocator.allocate(heap, capacity.wrapping_mul(4), 0x6bb4)?;
        if block != 0 {
            let length = read_word(heap, header.wrapping_add(8), 0x6bc4)?;
            if length != 0 {
                let old = read_word(heap, header.wrapping_add(4), 0x6bcb)?;
                for i in 0..length {
                    let delta = i.wrapping_mul(4);
                    let value = read_word(heap, old.wrapping_add(delta), 0x6bd0)?;
                    write_word(heap, block.wrapping_add(delta), value, 0x6bd0)?;
                }
            }
            let old = read_word(heap, header.wrapping_add(4), 0x6bda)?;
            if old != 0 {
                allocator.free(heap, old, 0x6be2)?;
            }
            write_word(heap, header.wrapping_add(12), capacity, 0x6bee)?;
            write_word(heap, header.wrapping_add(4), block, 0x6bf1)?;
        }
    }
    let data = read_word(heap, header.wrapping_add(4), 0x6bf8)?;
    write_word(heap, header.wrapping_add(8), next, 0x6bfb)?;
    let value = source(heap)?;
    write_word(
        heap,
        data.wrapping_add(ordinal.wrapping_mul(4)),
        value,
        0x6c02,
    )?;
    Ok(ordinal)
}

/// Effect.dll RVA 0x6c80. Resize the 12-byte sound handle rows.
/// Returns the native capacity, including zero after a failed allocation.
/// The pointer is published before capacity, then the count is written.
pub fn resize_sound_rows_6c80(
    heap: &mut Heap,
    header: u32,
    requested: u32,
    allocator: &mut impl RowAllocator,
) -> Result<u32, TransformError> {
    let next = requested.wrapping_add(1);
    let mut result = read_word(heap, header.wrapping_add(12), 0x6c8a)?;
    if next > result {
        let block = allocator.allocate(heap, next.wrapping_mul(12), 0x6c9b)?;
        result = block;
        if block != 0 {
            if requested as i32 >= 0 {
                for i in 0..next {
                    let row = block.wrapping_add(i.wrapping_mul(12));
                    put_byte(heap, row.wrapping_add(4), 1, 0x6cb6)?;
                    write_word(heap, row.wrapping_add(8), u32::MAX, 0x6cb9)?;
                }
            }
            let length = read_word(heap, header.wrapping_add(8), 0x6cc5)?;
            if length != 0 {
                let old = read_word(heap, header.wrapping_add(4), 0x6ccc)?;
                let words = length.wrapping_mul(12) >> 2;
                for i in 0..words {
                    let delta = i.wrapping_mul(4);
                    let value = read_word(heap, old.wrapping_add(delta), 0x6cdc)?;
                    write_word(heap, block.wrapping_add(delta), value, 0x6cdc)?;
                }
            }
            let old = read_word(heap, header.wrapping_add(4), 0x6ce9)?;
            if old != 0 {
                allocator.free(heap, old, 0x6cf1)?;
            }
            write_word(heap, header.wrapping_add(4), block, 0x6cfc)?;
            write_word(heap, header.wrapping_add(12), next, 0x6cff)?;
            result = next;
        }
    }
    write_word(heap, header.wrapping_add(8), requested, 0x6d02)?;
    Ok(result)
}

/// Effect.dll RVA 0x6950. Retire the first matching handle by clearing its
/// active byte. A hit returns three times the ordinal, a miss the count.
pub fn retire_sound_handle_6950(
    heap: &mut Heap,
    manager: u32,
    handle: u32,
) -> Result<u32, TransformError> {
    let count = read_word(heap, manager.wrapping_add(0x8c), 0x6950)?;
    if count == 0 {
        return Ok(0);
    }
    let rows = read_word(heap, manager.wrapping_add(0x88), 0x695e)?;
    for ordinal in 0..count {
        let row = rows.wrapping_add(ordinal.wrapping_mul(12));
        if read_word(heap, row.wrapping_add(8), 0x696b)? == handle {
            put_byte(heap, row.wrapping_add(4), 0, 0x697f)?;
            return Ok(ordinal.wrapping_mul(3));
        }
    }
    Ok(count)
}

/// Effect.dll RVA 0x71e0. Compare the two adjacent 32-byte key fields.
/// Returns the native boolean word, one for equality and zero otherwise.
pub fn sound_keys_equal_71e0(heap: &Heap, first: u32, second: u32) -> Result<u32, TransformError> {
    if !equal(heap, first, second)? {
        return Ok(0);
    }
    Ok(u32::from(equal(
        heap,
        first.wrapping_add(0x20),
        second.wrapping_add(0x20),
    )?))
}

#[cfg(test)]
mod tests;
