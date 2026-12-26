//! Effect command construction and the instance command list.

use super::resources::RowAllocator;
use super::transforms::{read_word, write_word, TransformError};
use fparkan_x87::ngi32::driver::Heap;

mod init;
pub use init::initialize_command_103b0;
mod op2;
pub use op2::{destroy_op2_12cc0, initialize_op2_12d10, SoundCommandHost};
mod op4;
pub use op4::initialize_op4_108c0;

/// Effect.dll RVA 0x88c0. Append the word at `source` and return its ordinal.
/// The source is read after the new length is stored.
///
/// # Errors
/// Returns the first inaccessible operand or allocator error. Earlier
/// allocation and header writes remain visible.
pub fn append_command_88c0(
    heap: &mut Heap,
    header: u32,
    source: u32,
    allocator: &mut impl RowAllocator,
) -> Result<u32, TransformError> {
    let ordinal = read_word(heap, header.wrapping_add(8), 0x88c8)?;
    let next = ordinal.wrapping_add(1);
    let capacity = next.wrapping_add(1);
    if capacity > read_word(heap, header.wrapping_add(12), 0x88d1)? {
        let block = allocator.allocate(heap, capacity.wrapping_shl(2), 0x88eb)?;
        if block != 0 {
            let length = read_word(heap, header.wrapping_add(8), 0x88fb)?;
            if length != 0 {
                let previous = read_word(heap, header.wrapping_add(4), 0x8902)?;
                for i in 0..length {
                    let offset = i.wrapping_mul(4);
                    let value = read_word(heap, previous.wrapping_add(offset), 0x8907)?;
                    write_word(heap, block.wrapping_add(offset), value, 0x8907)?;
                }
            }
            let previous = read_word(heap, header.wrapping_add(4), 0x8911)?;
            if previous != 0 {
                allocator.free(heap, previous, 0x8919)?;
            }
            write_word(heap, header.wrapping_add(12), capacity, 0x8925)?;
            write_word(heap, header.wrapping_add(4), block, 0x8928)?;
        }
    }
    let data = read_word(heap, header.wrapping_add(4), 0x892f)?;
    write_word(heap, header.wrapping_add(8), next, 0x8932)?;
    let value = read_word(heap, source, 0x8935)?;
    write_word(
        heap,
        data.wrapping_add(ordinal.wrapping_mul(4)),
        value,
        0x8937,
    )?;
    Ok(ordinal)
}

/// Effect.dll RVA 0x91a0. Construct the base command in caller storage.
///
/// # Errors
/// Returns the first inaccessible destination.
pub fn construct_command_91a0(
    heap: &mut Heap,
    object: u32,
    image: u32,
) -> Result<u32, TransformError> {
    heap.try_store_u8(object.wrapping_add(4), 0)
        .map_err(|address| TransformError::Write {
            rva: 0x91a4,
            address,
        })?;
    for (offset, value, rva) in [
        (0x10, 0, 0x91a7),
        (0x0c, 0, 0x91aa),
        (0x08, 0, 0x91ad),
        (0x14, 0, 0x91b0),
        (0, image.wrapping_add(0x1e1e0), 0x91b3),
    ] {
        write_word(heap, object.wrapping_add(offset), value, rva)?;
    }
    Ok(object)
}

/// Effect.dll RVA 0x12c90. Construct the sound command and retain its descriptor.
///
/// # Errors
/// Returns the first inaccessible destination.
pub fn construct_sound_command_12c90(
    heap: &mut Heap,
    object: u32,
    descriptor: u32,
    image: u32,
) -> Result<u32, TransformError> {
    heap.try_store_u8(object.wrapping_add(4), 0)
        .map_err(|address| TransformError::Write {
            rva: 0x12c94,
            address,
        })?;
    for (offset, value, rva) in [
        (0x10, 0, 0x12c97),
        (0x0c, 0, 0x12c9a),
        (0x08, 0, 0x12c9d),
        (0x14, 0, 0x12ca0),
        (0x24, descriptor, 0x12ca7),
        (0, image.wrapping_add(0x1f048), 0x12caa),
    ] {
        write_word(heap, object.wrapping_add(offset), value, rva)?;
    }
    Ok(object)
}

#[cfg(test)]
mod tests;
