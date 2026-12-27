//! Terrain.dll +0x572b0 through the fourth-argument test at +0x572f2.

use super::FrameBoundsCall;
use crate::frustum_globals::FrustumGlobals;
use crate::light::LightError;
use fparkan_x87::{
    ngi32::{driver::Heap, fast::FastMemory},
    terrain::frustum::build_564e0,
    X87Stack,
};

pub mod ngi;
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
    globals: Option<(u32, &'a mut FrustumGlobals)>,
    dispatch: Option<(u32, &'a mut [u32; 197])>,
    import: Option<(u32, &'a u32)>,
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
    fn globals_offset(&self, address: u32) -> Option<usize> {
        self.globals
            .as_ref()
            .and_then(|(base, _)| offset(address, *base, 0x6c))
    }

    fn dispatch_offset(&self, address: u32) -> Option<usize> {
        self.dispatch
            .as_ref()
            .and_then(|(base, _)| offset(address, *base, 197 * 4))
    }

    fn import_offset(&self, address: u32) -> Option<usize> {
        self.import
            .as_ref()
            .and_then(|(base, _)| offset(address, *base, 4))
    }

    fn argument_offset(&self, address: u32) -> Option<usize> {
        offset(address, self.base.wrapping_sub(0x10), 16)
    }

    fn frame_offset(&self, address: u32) -> Option<usize> {
        offset(address, self.base, 0x6a4)
    }

    fn byte(&self, address: u32, rva: u32) -> Result<u8, LightError> {
        if let Some(i) = self.import_offset(address) {
            Ok((*self.import.as_ref().unwrap().1 >> (8 * i)) as u8)
        } else if let Some(i) = self.dispatch_offset(address) {
            Ok(byte_at(self.dispatch.as_ref().unwrap().1, i))
        } else if let Some(i) = self.globals_offset(address) {
            Ok(byte_at(self.globals.as_ref().unwrap().1.words(), i))
        } else if let Some(i) = self.argument_offset(address) {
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

    fn check_store(&self, address: u32, len: usize, rva: u32) -> Result<(), LightError> {
        // Check the entire instruction operand before changing any byte.
        for i in 0..len {
            let at = address
                .checked_add(i as u32)
                .ok_or(LightError::Write { rva, address: 0 })?;
            if self.import_offset(at).is_some() {
                return Err(LightError::Write { rva, address: at });
            }
            if self.dispatch_offset(at).is_some() || self.globals_offset(at).is_some() {
                continue;
            }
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
        Ok(())
    }

    fn store_bytes(&mut self, address: u32, bytes: &[u8], rva: u32) -> Result<(), LightError> {
        self.check_store(address, bytes.len(), rva)?;
        for (i, &byte) in bytes.iter().enumerate() {
            let at = address + i as u32;
            if let Some(i) = self.dispatch_offset(at) {
                set_byte(self.dispatch.as_mut().unwrap().1, i, byte);
            } else if let Some(i) = self.globals_offset(at) {
                set_byte(self.globals.as_mut().unwrap().1.words_mut(), i, byte);
            } else if let Some(i) = self.argument_offset(at) {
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

    fn store(&mut self, address: u32, value: u32, rva: u32) -> Result<(), LightError> {
        self.store_bytes(address, &value.to_le_bytes(), rva)
    }

    fn frustum_and_dispatch<'a>(
        &'a mut self,
        address: u32,
        fallback: Option<&'a [u32; 197]>,
    ) -> Result<(&'a mut [u32], &'a [u32; 197]), LightError> {
        let dispatch = self
            .dispatch
            .as_ref()
            .map(|(_, words)| &**words)
            .or(fallback)
            .expect("Ngi dispatch is mapped");
        let bytes = address.wrapping_sub(self.base) as usize;
        if bytes % 4 == 0 && bytes <= 0x6a4 - FRUSTUM_BYTES {
            return Ok((
                &mut self.frame[bytes / 4..(bytes + FRUSTUM_BYTES) / 4],
                dispatch,
            ));
        }
        if let Some((&base, words)) = self.heap.blocks.range_mut(..=address).next_back() {
            let bytes = (address - base) as usize;
            if bytes % 4 == 0 && bytes / 4 + FRUSTUM_BYTES / 4 <= words.len() {
                return Ok((
                    &mut words[bytes / 4..bytes / 4 + FRUSTUM_BYTES / 4],
                    dispatch,
                ));
            }
        }
        Err(LightError::MissingBinding {
            rva: 0x572b8,
            receiver: address,
            slot: 0x566,
        })
    }
}

impl FastMemory for FrameMemory<'_> {
    type Error = LightError;

    fn read(&mut self, address: u32, bytes: &mut [u8], rva: u32) -> Result<(), LightError> {
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = self.byte(address.wrapping_add(i as u32), rva)?;
        }
        Ok(())
    }

    fn read_aligned_16(
        &mut self,
        address: u32,
        bytes: &mut [u8; 16],
        rva: u32,
    ) -> Result<(), LightError> {
        if address & 15 != 0 {
            return Err(LightError::Read { rva, address });
        }
        self.read(address, bytes, rva)
    }

    fn check_write(&mut self, address: u32, len: usize, rva: u32) -> Result<(), LightError> {
        self.check_store(address, len, rva)
    }

    fn write(&mut self, address: u32, bytes: &[u8], rva: u32) -> Result<(), LightError> {
        self.store_bytes(address, bytes, rva)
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
        globals: None,
        dispatch: None,
        import: None,
    };
    bounds_572b0_with_memory(call.receiver, &mut memory, stack, mxcsr, Some(dispatch))
}

fn bounds_572b0_with_memory(
    receiver: u32,
    memory: &mut FrameMemory<'_>,
    stack: &mut X87Stack,
    mxcsr: &mut u32,
    fallback_dispatch: Option<&[u32; 197]>,
) -> Result<BoundsPrepared, LightError> {
    let window = memory.byte(receiver.wrapping_add(0x566), 0x572b8)? != 0;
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
        let (frustum, dispatch) = memory.frustum_and_dispatch(receiver, fallback_dispatch)?;
        let eax = build_564e0(
            stack,
            mxcsr,
            dispatch,
            frustum,
            receiver,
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

mod planes_finish;
