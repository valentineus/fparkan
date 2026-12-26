//! AI's world bounds, read through the landscape interfaces.

use crate::ngi32::driver::Heap;
use crate::X87Stack;

use super::super_ai::identity_11510;

/// AI.dll RVA 0x10050. Run the eight identity constructors on the point array.
pub fn construct_points_10050(points: u32) -> u32 {
    for index in 0..8 {
        identity_11510(points.wrapping_add(index * 0xc));
    }
    points
}

/// AI.dll RVA 0x10070. Return the address of a 12-byte point.
pub fn point_10070(points: u32, index: u32) -> u32 {
    points.wrapping_add(index.wrapping_mul(0xc))
}

// Read one x86 DWORD, including at an unaligned address. Report the instruction
// that would fault if any byte is outside the mapped memory.
fn read_word(heap: &Heap, address: u32, rva: u32) -> Result<u32, u32> {
    let mut bytes = [0; 4];
    for (index, byte) in bytes.iter_mut().enumerate() {
        let at = address.checked_add(index as u32).ok_or(rva)?;
        if at == 0 || !heap.mapped(at) {
            return Err(rva);
        }
        *byte = heap.byte(at, rva);
    }
    Ok(u32::from_le_bytes(bytes))
}

/// AI.dll RVA 0x0fa0d. Store the X and Y differences on the caller's x87 stack.
pub fn apply_world_bounds_fa0d(
    heap: &mut Heap,
    stack: &mut X87Stack,
    image: u32,
    points: u32,
) -> u32 {
    let x7 = read_word(heap, point_10070(points, 7), 0x0fa25).expect("AI.dll RVA 0xfa25");
    stack.fld_m32(x7);
    let x4 = read_word(heap, point_10070(points, 4), 0x0fa27).expect("AI.dll RVA 0xfa27");
    stack.fsub_m32(x4);
    let x = stack.fstp_m32();
    heap.set_word(image.wrapping_add(0x5537c), x, 0x0fa2f);

    let y7 = read_word(heap, point_10070(points, 7).wrapping_add(4), 0x0fa47)
        .expect("AI.dll RVA 0xfa47");
    stack.fld_m32(y7);
    let y5 = read_word(heap, point_10070(points, 5).wrapping_add(4), 0x0fa4a)
        .expect("AI.dll RVA 0xfa4a");
    stack.fsub_m32(y5);
    let y = stack.fstp_m32();
    heap.set_word(image.wrapping_add(0x55544), y, 0x0fa4d);
    point_10070(points, 5)
}

/// AI.dll RVA 0x0f9d0. Request landscape points, then calculate the bounds.
#[allow(clippy::too_many_arguments)]
pub fn world_bounds_f9d0(
    heap: &mut Heap,
    stack: &mut X87Stack,
    image: u32,
    scratch: u32,
    get_queue: impl FnOnce(&mut Heap) -> u32,
    first_landscape: impl FnOnce(&mut Heap, u32, u32) -> Result<u32, u32>,
    query: impl FnOnce(&mut Heap, u32, u32, u32, u32) -> Result<u32, u32>,
    copy: impl FnOnce(&mut Heap, u32, u32, u32, u32) -> Result<u32, u32>,
) -> Result<u32, u32> {
    let points = scratch.wrapping_add(4);
    construct_points_10050(points);
    let queue = get_queue(heap);
    let queue_table = read_word(heap, queue, 0x0f9e2)?;
    let first = read_word(heap, queue_table.wrapping_add(0x30), 0x0f9e5)?;
    if first == 0 {
        return Err(0x0f9e5);
    }
    let scene = first_landscape(heap, first, queue)?;
    let scene_table = read_word(heap, scene, 0x0f9e8)?;
    let query_slot = read_word(heap, scene_table, 0x0f9f6)?;
    if query_slot == 0 {
        return Err(0x0f9f6);
    }
    if query(heap, query_slot, scene, 0x18, scratch)? == 0 {
        return Ok(0);
    }
    let interface = read_word(heap, scratch, 0x0f9fc)?;
    let table = read_word(heap, interface, 0x0fa07)?;
    let copy_slot = read_word(heap, table.wrapping_add(0x28), 0x0fa0a)?;
    if copy_slot == 0 {
        return Err(0x0fa0a);
    }
    copy(heap, copy_slot, interface, 2, points)?;
    Ok(apply_world_bounds_fa0d(heap, stack, image, points))
}

#[cfg(test)]
mod tests;
