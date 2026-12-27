//! Terrain.dll +0x158e0, clear the complete traversal or return its cursor.

use super::{subtree::destroy_15fa0, LightError, Memory, TraversalHost};
use fparkan_x87::ngi32::driver::Heap;

/// Execute the call at +0x11732 using its live S-0x10..S argument words.
/// `arguments[0]` holds the return address after the call. The destructor and
/// CRT release can change the shared heap, so links and globals are reloaded.
/// The host does not see the saved registers or pushes below S-0x10, and cannot
/// change the caller's frame through that interface.
#[allow(clippy::too_many_arguments)]
pub fn reset_158e0(
    heap: &mut Heap,
    base: u32,
    frame: &mut [u32; 0x6a4 / 4],
    arguments: &mut [u32; 4],
    image: u32,
    owner: u32,
    host: &mut impl TraversalHost,
) -> Result<u32, LightError> {
    arguments[0] = image.wrapping_add(0x11737);
    let (prefix, scratch) = arguments.split_at_mut(2);
    let mut memory = Memory {
        base,
        frame,
        prefix: Some(prefix.try_into().unwrap()),
        scratch: scratch.try_into().unwrap(),
        heap,
    };
    let end = memory.word(base.wrapping_sub(4), 0x158e1)?;
    let begin = memory.word(base.wrapping_sub(8), 0x158e8)?;
    let size = memory.word(owner.wrapping_add(0xc), 0x158ed)?;
    if size != 0 {
        let header = memory.word(owner.wrapping_add(4), 0x158f4)?;
        if begin == memory.word(header, 0x158f7)? && end == header {
            let mut node = memory.word(header.wrapping_add(4), 0x158ff)?;
            let nil_slot = image.wrapping_add(0x71a78);
            let mut nil = memory.word(nil_slot, 0x15902)?;
            while node != nil {
                let right = memory.word(node.wrapping_add(8), 0x1590d)?;
                destroy_15fa0(&mut memory, image, owner, right, host)?;
                let next = memory.word(node, 0x15918)?;
                host.release(memory.heap, node, 0x1591b)?;
                nil = memory.word(nil_slot, 0x15920)?;
                node = next;
            }
            let header = memory.word(owner.wrapping_add(4), 0x1592e)?;
            memory.store_word(header.wrapping_add(4), nil, 0x15932)?;
            let header = memory.word(owner.wrapping_add(4), 0x15935)?;
            memory.store_word(owner.wrapping_add(0xc), 0, 0x15938)?;
            memory.store_word(header, header, 0x1593f)?;
            let header = memory.word(owner.wrapping_add(4), 0x15941)?;
            memory.store_word(header.wrapping_add(8), header, 0x15944)?;
            let header = memory.word(owner.wrapping_add(4), 0x15947)?;
            let output = memory.word(base.wrapping_sub(0xc), 0x1594a)?;
            let first = memory.word(header, 0x1594f)?;
            memory.store_word(output, first, 0x15952)?;
            return Ok(output);
        }
    }
    if begin != end {
        // +15fe0 advances the live cursor at S-8. The following +15bd0
        // operates on the old cursor and the end slot. Neither is bound here.
        return Err(LightError::MissingBinding {
            rva: 0x15961,
            receiver: base.wrapping_sub(8),
            slot: 0x15fe0,
        });
    }
    let output = memory.word(base.wrapping_sub(0xc), 0x1597b)?;
    memory.store_word(output, begin, 0x15982)?;
    Ok(output)
}

#[cfg(test)]
mod tests;
