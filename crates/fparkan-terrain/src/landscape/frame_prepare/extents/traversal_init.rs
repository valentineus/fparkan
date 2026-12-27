//! Terrain.dll +0x116ea..+0x11732 and the +0x15830 constructor.

use super::selection::SelectionPrepared;
use super::Memory;
use crate::light::LightError;
use fparkan_x87::ngi32::driver::Heap;

mod reset;
pub use reset::reset_158e0;

/// The CRT operations used by the traversal owner. The host owns allocation
/// and exit registration, and may update the shared address space on each call.
pub trait TraversalHost {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, site: u32) -> Result<u32, LightError>;
    fn release(&mut self, heap: &mut Heap, address: u32, site: u32) -> Result<(), LightError>;
    /// Execute +0x57ddf with the callback address. Its EAX is ignored here.
    fn register_exit(
        &mut self,
        heap: &mut Heap,
        callback: u32,
        site: u32,
    ) -> Result<u32, LightError>;

    /// Execute Terrain.dll +0x15fa0 for this owner and subtree.
    fn destroy_subtree(
        &mut self,
        _heap: &mut Heap,
        owner: u32,
        _root: u32,
        site: u32,
    ) -> Result<(), LightError> {
        Err(LightError::MissingBinding {
            rva: site,
            receiver: owner,
            slot: 0x15fa0,
        })
    }
}

/// The arguments immediately before the call to +0x158e0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResetCall {
    pub receiver: u32,
    pub output: u32,
    pub begin: u32,
    pub end: u32,
}

impl Memory<'_> {
    fn writable(&self, address: u32) -> bool {
        if (self.prefix.is_some() && address.wrapping_sub(self.base.wrapping_sub(0x10)) < 8)
            || address.wrapping_sub(self.base.wrapping_sub(8)) < 8
            || (address.wrapping_sub(self.base) as usize) < self.frame.len() * 4
        {
            return true;
        }
        address != 0
            && self
                .heap
                .blocks
                .range(..=address)
                .next_back()
                .is_some_and(|(&base, words)| ((address - base) as usize) < words.len() * 4)
    }

    fn store_byte(&mut self, address: u32, value: u8, rva: u32) -> Result<(), LightError> {
        let prefix_offset = address.wrapping_sub(self.base.wrapping_sub(0x10)) as usize;
        let scratch_offset = address.wrapping_sub(self.base.wrapping_sub(8)) as usize;
        let frame_offset = address.wrapping_sub(self.base) as usize;
        let (words, offset) = if self.prefix.is_some() && prefix_offset < 8 {
            (&mut self.prefix.as_deref_mut().unwrap()[..], prefix_offset)
        } else if scratch_offset < 8 {
            (&mut self.scratch[..], scratch_offset)
        } else if frame_offset < self.frame.len() * 4 {
            (&mut self.frame[..], frame_offset)
        } else {
            return self
                .heap
                .try_store_u8(address, value)
                .map_err(|address| LightError::Write { rva, address });
        };
        let shift = (offset % 4) * 8;
        let word = &mut words[offset / 4];
        *word = (*word & !(0xff << shift)) | (u32::from(value) << shift);
        Ok(())
    }

    fn store_word(&mut self, address: u32, value: u32, rva: u32) -> Result<(), LightError> {
        for i in 0..4 {
            let at = address
                .checked_add(i)
                .ok_or(LightError::Write { rva, address: 0 })?;
            if !self.writable(at) {
                return Err(LightError::Write { rva, address: at });
            }
        }
        for (i, byte) in value.to_le_bytes().into_iter().enumerate() {
            self.store_byte(address + i as u32, byte, rva)?;
        }
        Ok(())
    }
}

// Terrain.dll +0x15830. The two 0x18-byte allocations and the optional
// deletion are observable, including when the global nil already exists.
fn construct_15830(
    memory: &mut Memory<'_>,
    host: &mut impl TraversalHost,
    image: u32,
) -> Result<u32, LightError> {
    let owner = image.wrapping_add(0x718f8);
    let nil_slot = image.wrapping_add(0x71a78);
    let count_slot = image.wrapping_add(0x71a7c);
    let second = memory.word(memory.base.wrapping_sub(4), 0x15830)?;
    let first = memory.word(memory.base.wrapping_sub(8), 0x15834)?;
    let byte = memory.byte(second, 0x1583d)?;
    memory.store_byte(owner, byte, 0x15841)?;
    let byte = memory.byte(first, 0x15843)?;
    memory.store_byte(owner.wrapping_add(1), byte, 0x15847)?;
    memory.store_byte(owner.wrapping_add(8), 0, 0x1584a)?;

    let node = host.allocate(memory.heap, 0x18, 0x1584d)?;
    memory.store_word(node.wrapping_add(4), 0, 0x15852)?;
    memory.store_word(node.wrapping_add(0x14), 1, 0x15855)?;
    let nil = memory.word(nil_slot, 0x1585c)?;
    let unused = if nil == 0 {
        memory.store_word(nil_slot, node, 0x1586b)?;
        memory.store_word(node, 0, 0x15870)?;
        let nil = memory.word(nil_slot, 0x15872)?;
        memory.store_word(nil.wrapping_add(8), 0, 0x1587a)?;
        0
    } else {
        node
    };
    let count = memory.word(count_slot, 0x1587d)?.wrapping_add(1);
    memory.store_word(count_slot, count, 0x15886)?;
    if unused != 0 {
        host.release(memory.heap, unused, 0x1588f)?;
    }
    let nil = memory.word(nil_slot, 0x15897)?;
    let header = host.allocate(memory.heap, 0x18, 0x1589f)?;
    memory.store_word(header.wrapping_add(4), nil, 0x158a4)?;
    memory.store_word(header.wrapping_add(0x14), 0, 0x158a7)?;
    memory.store_word(owner.wrapping_add(4), header, 0x158aa)?;
    memory.store_word(owner.wrapping_add(0xc), 0, 0x158ad)?;
    memory.store_word(header, header, 0x158b0)?;
    let header = memory.word(owner.wrapping_add(4), 0x158b2)?;
    memory.store_word(header.wrapping_add(8), header, 0x158b8)?;
    Ok(owner)
}

/// Publish the guard, initialize the shared traversal owner if necessary,
/// and prepare the next +0x158e0 call. Globals at image+0x718f8..+0x71908
/// and +0x71a78/+0x71a7c are writable blocks in the same Heap.
#[allow(clippy::too_many_arguments)]
pub fn initialize_116ea(
    heap: &mut Heap,
    base: u32,
    frame: &mut [u32; 0x6a4 / 4],
    arguments: &mut [u32; 4],
    image: u32,
    selection: SelectionPrepared,
    host: &mut impl TraversalHost,
) -> Result<ResetCall, LightError> {
    let reset = {
        let (call_prefix, call_scratch) = arguments.split_at_mut(2);
        let mut memory = Memory {
            base,
            frame,
            prefix: Some(call_prefix.try_into().unwrap()),
            scratch: call_scratch.try_into().unwrap(),
            heap,
        };
        let flag_address = image.wrapping_add(0x71908);
        let owner = image.wrapping_add(0x718f8);
        let flag = memory.byte(flag_address, 0x116ea)?;
        memory.frame[0x18 / 4] = selection.ebx;
        if flag & 1 == 0 {
            let first = base.wrapping_add(0x12);
            let second = base.wrapping_add(0x13);
            memory.scratch[1] = second;
            memory.scratch[0] = first;
            memory.store_byte(flag_address, flag | 1, 0x11708)?;
            memory.prefix.as_deref_mut().unwrap()[1] = image.wrapping_add(0x11712);
            construct_15830(&mut memory, host, image)?;
            let callback = image.wrapping_add(0x12120);
            memory.scratch[1] = callback;
            memory.scratch[0] = image.wrapping_add(0x1171c);
            host.register_exit(memory.heap, callback, 0x11717)?;
        }
        let end = memory.word(owner.wrapping_add(4), 0x1171f)?;
        memory.scratch[1] = end;
        let begin = memory.word(end, 0x11725)?;
        memory.scratch[0] = begin;
        memory.prefix.as_deref_mut().unwrap()[1] = base.wrapping_add(0x3c);
        ResetCall {
            receiver: owner,
            output: base.wrapping_add(0x3c),
            begin,
            end,
        }
    };
    Ok(reset)
}

#[cfg(test)]
mod tests;
