//! Terrain.dll +0x572fa through +0x57378, before plane generation.

use super::transforms::{transform_578f0, transform_57920, FastProcCall, FastProcHost};
use super::FrameMemory;
use crate::landscape::frame_prepare::FrameBoundsCall;
use crate::light::LightError;
use fparkan_x87::ngi32::{driver::Heap, fast::FastMemory};

/// The next instruction after the frustum selector and point-slot store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanesPrepared {
    /// The plane-output argument is zero. The function returns EAX zero.
    Returned { arguments: [u32; 4] },
    /// Continue at +0x5737e with EAX equal to arguments[1].
    Continue { receiver: u32, arguments: [u32; 4] },
}

/// The same address space used for the frame, stack arguments and heap.
/// FastProc accesses through this view remain visible to the subsequent store.
pub trait BoundsMemory: FastMemory<Error = LightError> {
    fn read_byte(&mut self, address: u32, rva: u32) -> Result<u8, LightError>;
    fn read_word(&mut self, address: u32, rva: u32) -> Result<u32, LightError>;
    fn write_word(&mut self, address: u32, value: u32, rva: u32) -> Result<(), LightError>;
}

pub(super) trait BoundsFastProc {
    fn read_byte(
        &mut self,
        memory: &mut dyn BoundsMemory,
        address: u32,
        rva: u32,
    ) -> Result<u8, LightError> {
        memory.read_byte(address, rva)
    }

    fn read_word(
        &mut self,
        memory: &mut dyn BoundsMemory,
        address: u32,
        rva: u32,
    ) -> Result<u32, LightError> {
        memory.read_word(address, rva)
    }

    fn write_word(
        &mut self,
        memory: &mut dyn BoundsMemory,
        address: u32,
        value: u32,
        rva: u32,
    ) -> Result<(), LightError> {
        memory.write_word(address, value, rva)
    }

    fn call_fast(
        &mut self,
        memory: &mut dyn BoundsMemory,
        call: FastProcCall,
    ) -> Result<u32, LightError>;
}

impl<F> BoundsFastProc for F
where
    F: FnMut(&mut dyn BoundsMemory, FastProcCall) -> Result<u32, LightError>,
{
    fn call_fast(
        &mut self,
        memory: &mut dyn BoundsMemory,
        call: FastProcCall,
    ) -> Result<u32, LightError> {
        self(memory, call)
    }
}

impl BoundsMemory for FrameMemory<'_> {
    fn read_byte(&mut self, address: u32, rva: u32) -> Result<u8, LightError> {
        self.byte(address, rva)
    }

    fn read_word(&mut self, address: u32, rva: u32) -> Result<u32, LightError> {
        self.word(address, rva)
    }

    fn write_word(&mut self, address: u32, value: u32, rva: u32) -> Result<(), LightError> {
        self.store(address, value, rva)
    }
}

struct MemoryFast<'a, 'b, F> {
    memory: &'a mut FrameMemory<'b>,
    fast: &'a mut F,
}

impl<F> FastProcHost for MemoryFast<'_, '_, F>
where
    F: BoundsFastProc,
{
    fn read_word(&mut self, address: u32, rva: u32) -> Result<u32, LightError> {
        self.fast.read_word(self.memory, address, rva)
    }

    fn call_fast(&mut self, call: FastProcCall) -> Result<u32, LightError> {
        self.fast.call_fast(self.memory, call)
    }
}

/// Terrain.dll RVA 0x572fa. `points_slot` is the EDI saved by +0x572c1,
/// as returned by `bounds_572b0`. Selector 1 reloads the stack argument.
/// The FastProc callback operates on the same mapped memory as the selector.
pub fn planes_572fa(
    call: &mut FrameBoundsCall,
    points_slot: u32,
    image: u32,
    frame_address: u32,
    frame: &mut [u32; 0x6a4 / 4],
    heap: &mut Heap,
    mut fast: impl FnMut(&mut dyn BoundsMemory, FastProcCall) -> Result<u32, LightError>,
) -> Result<PlanesPrepared, LightError> {
    planes_with_host(
        call,
        points_slot,
        image,
        frame_address,
        frame,
        heap,
        &mut fast,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn planes_with_host(
    call: &mut FrameBoundsCall,
    points_slot: u32,
    image: u32,
    frame_address: u32,
    frame: &mut [u32; 0x6a4 / 4],
    heap: &mut Heap,
    fast: &mut impl BoundsFastProc,
) -> Result<PlanesPrepared, LightError> {
    let mut memory = FrameMemory {
        base: frame_address,
        frame,
        arguments: &mut call.arguments,
        heap,
        globals: None,
        dispatch: None,
        import: None,
    };
    planes_with_memory(call.receiver, points_slot, image, &mut memory, fast)
}

pub(super) fn planes_with_memory(
    receiver: u32,
    points_slot: u32,
    image: u32,
    memory: &mut FrameMemory<'_>,
    fast: &mut impl BoundsFastProc,
) -> Result<PlanesPrepared, LightError> {
    let bounds = memory.arguments[3];
    let lo = fast.read_byte(memory, bounds.wrapping_add(0x6a), 0x572fa)?;
    let hi = fast.read_byte(memory, bounds.wrapping_add(0x6b), 0x572fa)?;
    let selector = u16::from_le_bytes([lo, hi]);

    let slot = match selector {
        1 => {
            for i in 0..6 {
                let source = receiver.wrapping_add(0xe4 + 0xc * i);
                let dest = receiver.wrapping_add(0x9c + 0xc * i);
                // Each load precedes its own store, including on a fault or
                // when the source and destination overlap other mapped data.
                for (offset, read_rva, write_rva) in [
                    (0, 0x57339, 0x5733d),
                    (4, 0x5733f, 0x57342),
                    (8, 0x57345, 0x57348),
                ] {
                    let value = fast.read_word(memory, source.wrapping_add(offset), read_rva)?;
                    fast.write_word(memory, dest.wrapping_add(offset), value, write_rva)?;
                }
            }
            memory.arguments[2]
        }
        2 | 4 | 8 => {
            let destination = receiver.wrapping_add(0x9c);
            let source = receiver.wrapping_add(0xe4);
            let mut host = MemoryFast {
                memory: memory,
                fast,
            };
            if selector == 2 {
                transform_578f0(&mut host, image, destination, bounds, source, 6)?;
            } else {
                transform_57920(
                    &mut host,
                    image,
                    destination,
                    bounds,
                    bounds.wrapping_add(0x5c),
                    source,
                    6,
                )?;
            }
            // The helper preserves EDI. Unlike selector 1, the common
            // point-slot store uses the original saved value.
            points_slot
        }
        _ => points_slot,
    };
    if slot != 0 {
        fast.write_word(memory, slot, receiver.wrapping_add(0x9c), 0x57370)?;
    }
    if memory.arguments[1] == 0 {
        Ok(PlanesPrepared::Returned {
            arguments: *memory.arguments,
        })
    } else {
        Ok(PlanesPrepared::Continue {
            receiver: receiver,
            arguments: *memory.arguments,
        })
    }
}

#[cfg(test)]
mod tests;
