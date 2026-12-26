//! AI's borrowed Terrain World reference and initial global state.

use crate::ngi32::driver::Heap;

/// AI.dll RVA 0x0f980. Initialize the globals after borrowing Terrain World.
pub fn init_world_f980(
    heap: &mut Heap,
    image: u32,
    incoming_eax: u32,
    get_world: impl FnOnce(&mut Heap) -> u32,
) -> u32 {
    let flag = image.wrapping_add(0x555e0);
    let initialized = heap.byte(flag, 0x0f980);
    if initialized != 0 {
        return (incoming_eax & !0xff) | u32::from(initialized);
    }
    let world = get_world(heap);
    heap.set_word(image.wrapping_add(0x55560), world, 0x0f98f);
    for index in 0..0x40 {
        heap.set_word(image.wrapping_add(0x55398 + index * 4), 0, 0x0f9a0);
    }
    heap.set_word(image.wrapping_add(0x55380), 0x14, 0x0f9a7);
    for index in 0..0x14 {
        heap.set_byte(image.wrapping_add(0x55234 + index * 0x10), 0, 0x0f9b2);
    }
    heap.set_byte(flag, 1, 0x0f9bf);
    image.wrapping_add(0x55374)
}

/// AI.dll RVA 0x0fa60. Drop the borrowed reference and leave the world alone.
pub fn release_world_fa60(heap: &mut Heap, image: u32) -> u32 {
    let flag = image.wrapping_add(0x555e0);
    if heap.byte(flag, 0x0fa60) != 0 {
        heap.set_word(image.wrapping_add(0x55560), 0, 0x0fa6c);
        heap.set_byte(flag, 0, 0x0fa71);
    }
    0
}

#[cfg(test)]
mod tests;
