//! Terrain.dll +0x572fa through +0x57378, before plane generation.

use super::FrameMemory;
use crate::landscape::frame_prepare::FrameBoundsCall;
use crate::light::LightError;
use fparkan_x87::ngi32::driver::Heap;

/// The next instruction after the frustum selector and point-slot store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanesPrepared {
    /// The plane-output argument is zero. The function returns EAX zero.
    Returned { arguments: [u32; 4] },
    /// Continue at +0x5737e with EAX equal to arguments[1].
    Continue { receiver: u32, arguments: [u32; 4] },
    /// A selector requires a helper which has yet to be executed.
    Helper {
        entry: u32,
        receiver: u32,
        arguments: [u32; 4],
        points_slot: u32,
    },
}

/// Terrain.dll RVA 0x572fa. `points_slot` is the EDI saved by +0x572c1,
/// as returned by `bounds_572b0`. Selector 1 reloads the stack argument.
pub fn planes_572fa(
    call: FrameBoundsCall,
    points_slot: u32,
    frame_address: u32,
    frame: &mut [u32; 0x6a4 / 4],
    heap: &mut Heap,
) -> Result<PlanesPrepared, LightError> {
    let mut memory = FrameMemory {
        base: frame_address,
        frame,
        arguments: call.arguments,
        heap,
    };
    let bounds = memory.arguments[3];
    let lo = memory.byte(bounds.wrapping_add(0x6a), 0x572fa)?;
    let hi = memory.byte(bounds.wrapping_add(0x6b), 0x572fa)?;
    let selector = u16::from_le_bytes([lo, hi]);

    let slot = match selector {
        1 => {
            for i in 0..6 {
                let source = call.receiver.wrapping_add(0xe4 + 0xc * i);
                let dest = call.receiver.wrapping_add(0x9c + 0xc * i);
                // Each load precedes its own store, including on a fault or
                // when the source and destination overlap other mapped data.
                for (offset, read_rva, write_rva) in [
                    (0, 0x57339, 0x5733d),
                    (4, 0x5733f, 0x57342),
                    (8, 0x57345, 0x57348),
                ] {
                    let value = memory.word(source.wrapping_add(offset), read_rva)?;
                    memory.store(dest.wrapping_add(offset), value, write_rva)?;
                }
            }
            memory.arguments[2]
        }
        2 | 4 | 8 => {
            return Ok(PlanesPrepared::Helper {
                entry: if selector == 2 { 0x578f0 } else { 0x57920 },
                receiver: call.receiver,
                arguments: memory.arguments,
                points_slot,
            });
        }
        _ => points_slot,
    };
    if slot != 0 {
        memory.store(slot, call.receiver.wrapping_add(0x9c), 0x57370)?;
    }
    if memory.arguments[1] == 0 {
        Ok(PlanesPrepared::Returned {
            arguments: memory.arguments,
        })
    } else {
        Ok(PlanesPrepared::Continue {
            receiver: call.receiver,
            arguments: memory.arguments,
        })
    }
}

#[cfg(test)]
mod tests;
