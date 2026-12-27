//! The first nested constructors of Behavior's +0x3600.

use super::vector::storage::{VectorCall, VectorError, VectorMemory};
use super::{
    construct_prefix_3600,
    copy::{copy_20_da90, read, write},
    owner::construct_owner_36290,
    timer::configure_df60_from_slots,
};
use crate::behavior::log::LogError;
use crate::{ngi32::driver::Heap, X87Stack};

pub mod embedded;
pub mod region;

/// State immediately before the next constructor call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NextConstructor {
    pub receiver: u32,
    pub previous_result: u32,
    pub frame: ConstructorFrame,
}

/// Addresses of the caller's SEH state and outgoing argument slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConstructorFrame {
    pub state: u32,
    pub argument_slot: u32,
}

/// Behavior.dll +0xeb50 restores the owner table and preserves EAX.
pub fn reset_owner_vtable_eb50(heap: &mut Heap, receiver: u32, image: u32, eax: u32) -> u32 {
    write(heap, receiver, image.wrapping_add(0x5943c), 0xeb50);
    eax
}

fn write_state_byte(heap: &mut Heap, frame: ConstructorFrame, value: u8, site: u32) {
    if let Err(address) = heap.try_store_u8(frame.state, value) {
        panic!("Behavior.dll RVA {site:#x}: write to unmapped address {address:#x}");
    }
}

/// Behavior.dll +0x3600 through +0x370d. The next call is +0x1f290.
///
/// The outer SEH frame is represented by its state here. The live external
/// FS chain and native stack prologue are outside this interface. Only
/// unwinding from state 0 is implemented at this boundary.
pub fn construct_through_owner_3600(
    heap: &mut Heap,
    stack: &mut X87Stack,
    object: u32,
    owner: u32,
    frame: ConstructorFrame,
    call: VectorCall,
    memory: &mut impl VectorMemory,
) -> Result<NextConstructor, VectorError> {
    construct_prefix_3600(heap, stack, object, owner, call.image);
    // +0x36f6 pushes zero, then +0x36fd stores the complete state word.
    write(heap, frame.argument_slot, 0, 0x36f6);
    write(heap, frame.state, 0, 0x36fd);
    let result = construct_owner_36290(heap, stack, object.wrapping_add(0xb8), 0, call, memory);
    if let Err(error @ VectorError::Exception(_)) = result {
        let state = read(heap, frame.state, 0x3600);
        if state != 0 {
            return Err(VectorError::Dispatch(LogError::Unported {
                rva: 0x57635,
                value: state,
            }));
        }
        // After the inner unwind, +0x57482 calls +0xeb50 on object+0x7c.
        // EAX is outside the modeled unwind frame and is unused here.
        reset_owner_vtable_eb50(heap, object.wrapping_add(0x7c), call.image, 0);
        return Err(error);
    }
    let previous_result = result?;
    // +0x3706 pushes zero again. +0x370d changes only the low state byte.
    write(heap, frame.argument_slot, 0, 0x3706);
    write_state_byte(heap, frame, 1, 0x370d);
    Ok(NextConstructor {
        receiver: object.wrapping_add(0x220),
        previous_result,
        frame,
    })
}

/// Behavior.dll +0x3600 through +0x371e. The next call is +0x23e80.
pub fn construct_through_embedded_3600(
    heap: &mut Heap,
    stack: &mut X87Stack,
    object: u32,
    owner: u32,
    frame: ConstructorFrame,
    call: VectorCall,
    memory: &mut impl VectorMemory,
) -> Result<NextConstructor, VectorError> {
    let next = construct_through_owner_3600(heap, stack, object, owner, frame, call, memory)?;
    let previous_result =
        embedded::construct_embedded_1f290(heap, next.receiver, frame.argument_slot, call.image);
    // +0x3717 pushes zero and +0x371e changes the low state byte to 2.
    write(heap, frame.argument_slot, 0, 0x3717);
    write_state_byte(heap, frame, 2, 0x371e);
    Ok(NextConstructor {
        receiver: object.wrapping_add(0x35c),
        previous_result,
        frame,
    })
}

/// Behavior.dll +0x3600 through +0x373f. The next call is +0xda90.
pub fn construct_through_region_3600(
    heap: &mut Heap,
    stack: &mut X87Stack,
    object: u32,
    owner: u32,
    frame: ConstructorFrame,
    call: VectorCall,
    memory: &mut impl VectorMemory,
) -> Result<NextConstructor, VectorError> {
    let next = construct_through_embedded_3600(heap, stack, object, owner, frame, call, memory)?;
    let previous_result =
        region::construct_region_23e80(heap, next.receiver, frame.argument_slot, call.image);
    let saved = object.wrapping_add(0x3d0);
    write(
        heap,
        frame.argument_slot,
        call.image.wrapping_add(0x66b88),
        0x372e,
    );
    write_state_byte(heap, frame, 3, 0x3733);
    write(heap, frame.argument_slot.wrapping_add(0x34), saved, 0x3738);
    Ok(NextConstructor {
        receiver: saved.wrapping_add(4),
        previous_result,
        frame,
    })
}

/// Behavior.dll +0x3600 through +0x3767. The next call is +0xdc10.
pub fn construct_through_clock_3600(
    heap: &mut Heap,
    stack: &mut X87Stack,
    object: u32,
    owner: u32,
    frame: ConstructorFrame,
    call: VectorCall,
    memory: &mut impl VectorMemory,
) -> Result<NextConstructor, VectorError> {
    let next = construct_through_region_3600(heap, stack, object, owner, frame, call, memory)?;
    let destination = next.receiver;
    let source = read(heap, frame.argument_slot, 0xda92);
    copy_20_da90(heap, destination, source);
    // +0xda90 returns with RET 4, restoring ESP to argument_slot + 4.
    write(heap, destination.wrapping_add(0x1c), 0, 0x3746);
    write(heap, frame.argument_slot, 0x3dcc_cccd, 0x3749);
    write(heap, destination.wrapping_add(0x18), 0, 0x374e);
    write(heap, destination.wrapping_add(0x14), 0, 0x3751);
    write(
        heap,
        frame.argument_slot.wrapping_sub(4),
        0x3dcc_cccd,
        0x3754,
    );
    write(heap, destination.wrapping_add(0x20), 0, 0x375c);
    let previous_result = configure_df60_from_slots(
        heap,
        stack,
        destination.wrapping_add(0x24),
        frame.argument_slot.wrapping_sub(4),
        frame.argument_slot,
        call.image,
    );
    write(heap, destination.wrapping_add(0x2c), 0, 0x3767);
    Ok(NextConstructor {
        receiver: destination.wrapping_add(0x30),
        previous_result,
        frame,
    })
}

#[cfg(test)]
mod tests;
