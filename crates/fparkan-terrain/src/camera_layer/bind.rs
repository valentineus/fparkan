//! Camera interface slots of Terrain's primitive layers.

use fparkan_x87::{ngi32::driver::Heap, X87Stack};

/// Terrain.dll RVA 0x1e300, layer slot +0x1c for types 0, 2 and 5.
pub fn set_camera_1e300(heap: &mut Heap, layer: u32, first: u32, second: u32) -> u32 {
    heap.set_word(layer.wrapping_add(0x90), first, 0x1e308);
    heap.set_word(layer.wrapping_add(0x94), second, 0x1e30e);
    first
}

/// Terrain.dll RVA 0x1e4b0, sorted layer slot +0x1c for types 1 and 3.
#[allow(clippy::too_many_arguments)]
pub fn set_sorted_camera_1e4b0<C, R>(
    stack: &mut X87Stack,
    ctx: &mut C,
    heap: fn(&mut C) -> &mut Heap,
    layer: u32,
    first: u32,
    second: u32,
    query: impl FnOnce(&mut C, u32, u32, &mut u32) -> R,
    mut read: impl FnMut(&mut C, u32, u32) -> u32,
) -> u32 {
    let mut slot = first;
    heap(ctx).set_word(layer.wrapping_add(0x90), first, 0x1e4c3);
    heap(ctx).set_word(layer.wrapping_add(0x94), second, 0x1e4c9);
    query(ctx, second, 2, &mut slot);
    let matrix = slot;
    stack.fld_m32(read(ctx, matrix.wrapping_add(0x0c), 0x1e4e3));
    let x = stack.fstp_m32();
    stack.fld_m32(read(ctx, matrix.wrapping_add(0x1c), 0x1e4ea));
    let y = stack.fstp_m32();
    stack.fld_m32(read(ctx, matrix.wrapping_add(0x2c), 0x1e4f1));
    heap(ctx).set_word(layer.wrapping_add(0xc4), x, 0x1e4fc);
    let z = stack.fstp_m32();
    heap(ctx).set_word(layer.wrapping_add(0xc8), y, 0x1e506);
    heap(ctx).set_word(layer.wrapping_add(0xcc), z, 0x1e509);
    x
}

#[cfg(test)]
mod tests;
