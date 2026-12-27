//! Reset the active instance flags at the beginning of a frame.

use super::transforms::{read_word, write_word, TransformError};
use fparkan_x87::ngi32::driver::Heap;

/// Effect.dll RVA 0x4d50. Clear each instance's byte at +0x145, then
/// clear bit 2 in the manager flags and return the resulting raw word.
///
/// # Errors
/// Returns the first inaccessible operand. Earlier stores remain visible.
pub fn reset_4d50(heap: &mut Heap, manager: u32) -> Result<u32, TransformError> {
    let mut count = read_word(heap, manager.wrapping_add(0x4c), 0x4d59)?;
    let mut index = 0u32;
    while index < count {
        let slots = read_word(heap, manager.wrapping_add(0x48), 0x4d5e)?;
        let instance = read_word(heap, slots.wrapping_add(index.wrapping_mul(4)), 0x4d62)?;
        heap.try_store_u8(instance.wrapping_add(0x145), 0)
            .map_err(|address| TransformError::Write {
                rva: 0x4d66,
                address,
            })?;
        count = read_word(heap, manager.wrapping_add(0x4c), 0x4d6c)?;
        index = index.wrapping_add(1);
    }
    let flags = read_word(heap, manager.wrapping_add(0xa8), 0x4d73)? & !4;
    write_word(heap, manager.wrapping_add(0xa8), flags, 0x4d7c)?;
    Ok(flags)
}

#[cfg(test)]
mod tests;
