//! Effect.dll Op2 sound command initialization and deleting destructor.

use crate::manager::{
    resources::{
        sound::{get_sound_65a0, SoundProviderHost},
        sound_rows::retire_sound_handle_6950,
    },
    transforms::{read_word, store_stack, write_word, EffectArithmetic, TransformError},
};
use fparkan_x87::{ngi32::driver::Heap, X87Stack};

/// SoundScene's slot +0x1c. The receiver may change command fields or the
/// shared arithmetic state before returning its raw result.
pub trait SoundCommandHost: SoundProviderHost {
    fn stop_sound(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        handle: u32,
        rva: u32,
        arithmetic: &mut EffectArithmetic<'_>,
    ) -> Result<u32, TransformError>;
}

// Each source and destination is read or written in instruction order.
// The descriptor can overlap the command.
struct VectorTrack {
    source: u32,
    destination: u32,
    first_read: [u32; 3],
    first_write: [u32; 3],
    second_read: [u32; 3],
    second_write: [u32; 3],
    end_read: [u32; 3],
    start_read: [u32; 3],
    delta_write: [u32; 3],
}

const VECTORS: [VectorTrack; 2] = [
    VectorTrack {
        source: 0x10,
        destination: 0x28,
        first_read: [0x12d52, 0x12d56, 0x12d5c],
        first_write: [0x12d54, 0x12d59, 0x12d5f],
        second_read: [0x12d69, 0x12d6d, 0x12d73],
        second_write: [0x12d6b, 0x12d70, 0x12d76],
        end_read: [0x12d79, 0x12d82, 0x12d8c],
        start_read: [0x12d7c, 0x12d85, 0x12d8f],
        delta_write: [0x12d9a, 0x12da4, 0x12da7],
    },
    VectorTrack {
        source: 0x28,
        destination: 0x4c,
        first_read: [0x12db8, 0x12dbc, 0x12dc2],
        first_write: [0x12dba, 0x12dbf, 0x12dc5],
        second_read: [0x12dcf, 0x12dd3, 0x12dd9],
        second_write: [0x12dd1, 0x12dd6, 0x12ddc],
        end_read: [0x12ddf, 0x12de8, 0x12df2],
        start_read: [0x12de2, 0x12deb, 0x12df5],
        delta_write: [0x12e00, 0x12e0a, 0x12e0d],
    },
];

fn initialize_vector(
    heap: &mut Heap,
    command: u32,
    descriptor: u32,
    track: &VectorTrack,
    stack: &mut X87Stack,
) -> Result<(), TransformError> {
    for i in 0..3 {
        let offset = i as u32 * 4;
        let word = read_word(
            heap,
            descriptor.wrapping_add(track.source + offset),
            track.first_read[i],
        )?;
        write_word(
            heap,
            command.wrapping_add(track.destination + 0x18 + offset),
            word,
            track.first_write[i],
        )?;
    }
    for i in 0..3 {
        let offset = i as u32 * 4;
        let word = read_word(
            heap,
            descriptor.wrapping_add(track.source + offset),
            track.second_read[i],
        )?;
        write_word(
            heap,
            command.wrapping_add(track.destination + offset),
            word,
            track.second_write[i],
        )?;
    }
    let mut delta = [0; 2];
    for i in 0..3 {
        let offset = i as u32 * 4;
        stack.fld_m32(read_word(
            heap,
            descriptor.wrapping_add(track.source + 0x0c + offset),
            track.end_read[i],
        )?);
        stack.fsub_m32(read_word(
            heap,
            descriptor.wrapping_add(track.source + offset),
            track.start_read[i],
        )?);
        if i < 2 {
            delta[i] = stack.fstp_m32();
        }
    }
    // The third difference is still on ST(0) during the first store.
    write_word(
        heap,
        command.wrapping_add(track.destination + 0x0c),
        delta[0],
        track.delta_write[0],
    )?;
    let z = stack.fstp_m32();
    write_word(
        heap,
        command.wrapping_add(track.destination + 0x10),
        delta[1],
        track.delta_write[1],
    )?;
    write_word(
        heap,
        command.wrapping_add(track.destination + 0x14),
        z,
        track.delta_write[2],
    )
}

// A faulting FST leaves the x87 state from before the store visible.
fn store_scalar(
    heap: &mut Heap,
    stack: &mut X87Stack,
    address: u32,
    rva: u32,
) -> Result<(), TransformError> {
    let mut next = *stack;
    let value = next.fst_m32();
    write_word(heap, address, value, rva)?;
    *stack = next;
    Ok(())
}

struct ScalarTrack {
    destination: u32,
    sources: [u32; 2],
    loads: [u32; 2],
    stores: [u32; 2],
    delta: u32,
    reload: u32,
}

const SCALARS: [ScalarTrack; 3] = [
    ScalarTrack {
        destination: 0x70,
        sources: [0x40, 0x40],
        loads: [0x12e13, 0x12e16],
        stores: [0x12e19, 0x12e1c],
        delta: 0x12e23,
        reload: 0x12e26,
    },
    ScalarTrack {
        destination: 0x7c,
        sources: [0x44, 0x44],
        loads: [0x12e2b, 0x12e2e],
        stores: [0x12e31, 0x12e34],
        delta: 0x12e3e,
        reload: 0x12e44,
    },
    ScalarTrack {
        destination: 0x88,
        sources: [0x4c, 0x48],
        loads: [0x12e49, 0x12e4c],
        stores: [0x12e4f, 0x12e55],
        delta: 0x12e5f,
        reload: 0x12e65,
    },
];

fn initialize_scalar(
    heap: &mut Heap,
    command: u32,
    descriptor: u32,
    track: &ScalarTrack,
    stack: &mut X87Stack,
) -> Result<(), TransformError> {
    for i in 0..2 {
        stack.fld_m32(read_word(
            heap,
            descriptor.wrapping_add(track.sources[i]),
            track.loads[i],
        )?);
    }
    store_scalar(
        heap,
        stack,
        command.wrapping_add(track.destination),
        track.stores[0],
    )?;
    store_scalar(
        heap,
        stack,
        command.wrapping_add(track.destination + 8),
        track.stores[1],
    )?;
    stack.fxch(1);
    stack.fsub_st0_st(1);
    store_stack(
        heap,
        stack,
        command.wrapping_add(track.destination + 4),
        track.delta,
    )
}

/// Effect.dll RVA 0x12d10. Initialize the two vector and three scalar tracks,
/// acquire the sound, and notify the current SoundScene when acquisition succeeds.
///
/// `row_scratch` is the caller's retained native stack word for +0x65a0.
/// The instance argument at this entry is unused.
pub fn initialize_op2_12d10(
    heap: &mut Heap,
    image: u32,
    command: u32,
    manager: u32,
    _instance: u32,
    row_scratch: u32,
    arithmetic: &mut EffectArithmetic<'_>,
    host: &mut impl SoundCommandHost,
) -> Result<(), TransformError> {
    write_word(heap, command.wrapping_add(0x20), manager, 0x12d16)?;
    let receiver = read_word(heap, manager.wrapping_add(0x2c), 0x12d19)?;
    write_word(heap, command.wrapping_add(0x18), receiver, 0x12d1c)?;
    let context = read_word(heap, manager.wrapping_add(0x20), 0x12d1f)?;
    write_word(heap, command.wrapping_add(0x1c), context, 0x12d22)?;
    let mut descriptor = read_word(heap, command.wrapping_add(0x24), 0x12d25)?;
    let mode = read_word(heap, descriptor.wrapping_add(4), 0x12d28)?;
    heap.try_store_u8(command.wrapping_add(0x94), u8::from(mode == 2 || mode == 3))
        .map_err(|address| TransformError::Write {
            rva: 0x12d3e,
            address,
        })?;
    initialize_vector(heap, command, descriptor, &VECTORS[0], arithmetic.stack)?;
    descriptor = read_word(heap, command.wrapping_add(0x24), 0x12daa)?;
    initialize_vector(heap, command, descriptor, &VECTORS[1], arithmetic.stack)?;
    descriptor = read_word(heap, command.wrapping_add(0x24), 0x12e10)?;
    let mut current_manager = manager;
    for (i, track) in SCALARS.iter().enumerate() {
        initialize_scalar(heap, command, descriptor, track, arithmetic.stack)?;
        descriptor = read_word(heap, command.wrapping_add(0x24), track.reload)?;
        if i == 2 {
            current_manager = read_word(heap, command.wrapping_add(0x20), 0x12e68)?;
        }
        arithmetic.stack.fstp_st0();
    }
    let mode = read_word(heap, descriptor.wrapping_add(4), 0x12e6d)?;
    let handle = get_sound_65a0(
        heap,
        image,
        current_manager,
        descriptor.wrapping_add(0x54),
        mode,
        row_scratch,
        arithmetic,
        host,
    )?;
    write_word(heap, command.wrapping_add(0x98), handle, 0x12e7d)?;
    if handle != u32::MAX {
        let receiver = read_word(heap, command.wrapping_add(0x18), 0x12e88)?;
        if receiver == 0 {
            return Err(TransformError::Read {
                rva: 0x12e8d,
                address: 0,
            });
        }
        host.stop_sound(heap, receiver, handle, 0x12e8f, arithmetic)?;
    }
    write_word(heap, command.wrapping_add(0x9c), 0, 0x12e92)
}

/// Effect.dll RVA 0x12cc0. Retire the current handle, restore the base table,
/// and release the command when the low flag bit is set.
pub fn destroy_op2_12cc0(
    heap: &mut Heap,
    image: u32,
    command: u32,
    flags: u32,
    arithmetic: &mut EffectArithmetic<'_>,
    host: &mut impl SoundCommandHost,
) -> Result<u32, TransformError> {
    let first_handle = read_word(heap, command.wrapping_add(0x98), 0x12cc3)?;
    write_word(heap, command, image.wrapping_add(0x1f048), 0x12cc9)?;
    if first_handle != u32::MAX {
        let receiver = read_word(heap, command.wrapping_add(0x18), 0x12cd4)?;
        if receiver != 0 {
            host.stop_sound(heap, receiver, first_handle, 0x12cdf, arithmetic)?;
        }
        let handle = read_word(heap, command.wrapping_add(0x98), 0x12ce2)?;
        let manager = read_word(heap, command.wrapping_add(0x20), 0x12ce8)?;
        retire_sound_handle_6950(heap, manager, handle)?;
    }
    write_word(heap, command, image.wrapping_add(0x1e1e0), 0x12cf5)?;
    if flags & 1 != 0 {
        host.free(heap, command, 0x12d00)?;
    }
    Ok(command)
}

#[cfg(test)]
mod tests;
