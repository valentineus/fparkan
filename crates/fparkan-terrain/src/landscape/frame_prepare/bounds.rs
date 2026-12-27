//! Terrain.dll +0x572b0 through the fourth-argument test at +0x572f2.

use super::FrameBoundsCall;
use crate::light::LightError;
use fparkan_x87::{ngi32::driver::Heap, terrain::frustum::build_564e0, X87Stack};

pub mod planes;
pub mod transforms;

/// A zero fourth argument returns EAX. A nonzero argument continues at +0x572f8.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoundsPrepared {
    Returned {
        eax: u32,
        arguments: [u32; 4],
    },
    Continue {
        /// The builder's EAX at the branch.
        eax: u32,
        arguments: [u32; 4],
        points_slot: u32,
    },
}

const FRUSTUM_BYTES: usize = 0x568;

struct FrameMemory<'a> {
    base: u32,
    frame: &'a mut [u32; 0x6a4 / 4],
    arguments: &'a mut [u32; 4],
    heap: &'a mut Heap,
}

fn offset(address: u32, base: u32, length: usize) -> Option<usize> {
    let offset = address.wrapping_sub(base) as usize;
    (offset < length).then_some(offset)
}

fn byte_at(words: &[u32], offset: usize) -> u8 {
    (words[offset / 4] >> (8 * (offset % 4))) as u8
}

fn set_byte(words: &mut [u32], offset: usize, value: u8) {
    let shift = 8 * (offset % 4);
    let word = &mut words[offset / 4];
    *word = (*word & !(0xff << shift)) | (u32::from(value) << shift);
}

impl FrameMemory<'_> {
    fn argument_offset(&self, address: u32) -> Option<usize> {
        offset(address, self.base.wrapping_sub(0x10), 16)
    }

    fn frame_offset(&self, address: u32) -> Option<usize> {
        offset(address, self.base, 0x6a4)
    }

    fn byte(&self, address: u32, rva: u32) -> Result<u8, LightError> {
        if let Some(i) = self.argument_offset(address) {
            Ok(byte_at(self.arguments, i))
        } else if let Some(i) = self.frame_offset(address) {
            Ok(byte_at(self.frame, i))
        } else if self.heap.mapped(address) {
            Ok(self.heap.byte(address, rva))
        } else {
            Err(LightError::Read { rva, address })
        }
    }

    fn word(&self, address: u32, rva: u32) -> Result<u32, LightError> {
        let mut bytes = [0; 4];
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = self.byte(address.wrapping_add(i as u32), rva)?;
        }
        Ok(u32::from_le_bytes(bytes))
    }

    fn store(&mut self, address: u32, value: u32, rva: u32) -> Result<(), LightError> {
        // Check the entire dword before changing any byte.
        for i in 0..4 {
            let at = address
                .checked_add(i)
                .ok_or(LightError::Write { rva, address: 0 })?;
            let in_block = self
                .heap
                .blocks
                .range(..=at)
                .next_back()
                .is_some_and(|(&base, words)| ((at - base) as usize) < words.len() * 4);
            if at == 0
                || (self.argument_offset(at).is_none()
                    && self.frame_offset(at).is_none()
                    && !in_block)
            {
                return Err(LightError::Write { rva, address: at });
            }
        }
        for (i, byte) in value.to_le_bytes().into_iter().enumerate() {
            let at = address + i as u32;
            if let Some(i) = self.argument_offset(at) {
                set_byte(self.arguments, i, byte);
            } else if let Some(i) = self.frame_offset(at) {
                set_byte(self.frame, i, byte);
            } else {
                self.heap
                    .try_store_u8(at, byte)
                    .expect("checked writable byte");
            }
        }
        Ok(())
    }

    fn frustum(&mut self, address: u32) -> Result<&mut [u32], LightError> {
        let bytes = address.wrapping_sub(self.base) as usize;
        if bytes % 4 == 0 && bytes <= 0x6a4 - FRUSTUM_BYTES {
            return Ok(&mut self.frame[bytes / 4..(bytes + FRUSTUM_BYTES) / 4]);
        }
        if let Some((&base, words)) = self.heap.blocks.range_mut(..=address).next_back() {
            let bytes = (address - base) as usize;
            if bytes % 4 == 0 && bytes / 4 + FRUSTUM_BYTES / 4 <= words.len() {
                return Ok(&mut words[bytes / 4..bytes / 4 + FRUSTUM_BYTES / 4]);
            }
        }
        Err(LightError::MissingBinding {
            rva: 0x572b8,
            receiver: address,
            slot: 0x566,
        })
    }
}

/// Run the builder with the same frame, x87 state and FastProc table used by
/// GetFrustum. `frame_address` is S at +0x11447. The pushed arguments occupy
/// S-0x10..S and can be changed by the builder's output stores.
#[allow(clippy::too_many_arguments)]
pub fn bounds_572b0(
    call: FrameBoundsCall,
    frame_address: u32,
    frame: &mut [u32; 0x6a4 / 4],
    heap: &mut Heap,
    stack: &mut X87Stack,
    mxcsr: &mut u32,
    dispatch: &[u32; 197],
) -> Result<BoundsPrepared, LightError> {
    let mut arguments = call.arguments;
    let mut memory = FrameMemory {
        base: frame_address,
        frame,
        arguments: &mut arguments,
        heap,
    };
    let window = memory.byte(call.receiver.wrapping_add(0x566), 0x572b8)? != 0;
    let [rect_address, pp, pt, _] = *memory.arguments;
    let eax = if window && rect_address != 0 {
        // +0x56a80 immediately stores zero through both slots. It never
        // reads the rectangle or the rest of the frustum on this path.
        memory.store(pp, 0, 0x56a9a)?;
        memory.store(pt, 0, 0x56a9c)?;
        pp
    } else {
        let rect = if rect_address == 0 {
            None
        } else {
            let mut rect = [0; 4];
            for (i, (word, rva)) in rect
                .iter_mut()
                .zip([0x56510, 0x56512, 0x56515, 0x56518])
                .enumerate()
            {
                *word = memory.word(rect_address.wrapping_add(4 * i as u32), rva)?;
            }
            Some(rect)
        };
        let mut writes = [(0, 0); 2];
        let mut count = 0;
        let eax = build_564e0(
            stack,
            mxcsr,
            dispatch,
            memory.frustum(call.receiver)?,
            call.receiver,
            rect,
            pp,
            pt,
            &mut |slot, value| {
                writes[count] = (slot, value);
                count += 1;
            },
        );
        // Both stores are terminal in the builder. Apply them in order even
        // when the slots overlap each other or the frame.
        for (i, &(slot, value)) in writes[..count].iter().enumerate() {
            let rva = if slot == pt && pt != 0 && i == 0 {
                if window {
                    0x56fe6
                } else {
                    0x56a62
                }
            } else if window {
                0x56ff4
            } else {
                0x56a6e
            };
            memory.store(slot, value, rva)?;
        }
        eax
    };
    let bounds = memory.arguments[3];
    if bounds == 0 {
        Ok(BoundsPrepared::Returned {
            eax,
            arguments: *memory.arguments,
        })
    } else {
        Ok(BoundsPrepared::Continue {
            eax,
            arguments: *memory.arguments,
            points_slot: pt,
        })
    }
}

#[cfg(test)]
mod tests;
