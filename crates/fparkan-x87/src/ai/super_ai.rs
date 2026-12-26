//! Construction of the deterministic prefix of SuperAI.

use crate::ngi32::driver::Heap;

use super::research::construct_research_10480;

/// AI.dll RVA 0x02800. Install the outer base's final virtual table.
pub fn construct_02800(heap: &mut Heap, object: u32, image: u32) -> u32 {
    construct_02820(heap, object, image);
    heap.set_word(object, image.wrapping_add(0x34210), 0x02808);
    object
}

/// AI.dll RVA 0x02820. Install the intermediate base's virtual table.
pub fn construct_02820(heap: &mut Heap, object: u32, image: u32) -> u32 {
    construct_02840(heap, object, image);
    heap.set_word(object, image.wrapping_add(0x34268), 0x02828);
    object
}

/// AI.dll RVA 0x02840. Initialize the innermost base's virtual table.
pub fn construct_02840(heap: &mut Heap, object: u32, image: u32) -> u32 {
    heap.set_word(object, image.wrapping_add(0x34274), 0x02842);
    object
}

/// AI.dll RVA 0x11920. Construct the two embedded containers and flags.
pub fn construct_11920(heap: &mut Heap, object: u32, image: u32) -> u32 {
    construct_03bf0(heap, object.wrapping_add(0x10), image);
    construct_03c30(heap, object.wrapping_add(0x24), image);
    heap.set_word(object, 0, 0x11933);
    heap.set_byte(object.wrapping_add(0x38), 1, 0x11939);
    heap.set_byte(object.wrapping_add(0x39), 0, 0x1193d);
    object
}

/// AI.dll RVA 0x03bf0. Replace the container's base virtual table.
pub fn construct_03bf0(heap: &mut Heap, object: u32, image: u32) -> u32 {
    construct_03c10(heap, object, image);
    heap.set_word(object, image.wrapping_add(0x3429c), 0x03bf8);
    object
}

/// AI.dll RVA 0x03c10. Initialize the first container base.
pub fn construct_03c10(heap: &mut Heap, object: u32, image: u32) -> u32 {
    heap.set_word(object.wrapping_add(4), 0, 0x03c14);
    heap.set_word(object.wrapping_add(8), 0, 0x03c17);
    heap.set_word(object.wrapping_add(0xc), 0, 0x03c1a);
    heap.set_word(object.wrapping_add(0x10), 0x10, 0x03c1d);
    heap.set_word(object, image.wrapping_add(0x342c0), 0x03c24);
    object
}

/// AI.dll RVA 0x03c30. Replace the second container's base virtual table.
pub fn construct_03c30(heap: &mut Heap, object: u32, image: u32) -> u32 {
    construct_03c50(heap, object, image);
    heap.set_word(object, image.wrapping_add(0x342d0), 0x03c38);
    object
}

/// AI.dll RVA 0x03c50. Initialize the second container base.
pub fn construct_03c50(heap: &mut Heap, object: u32, image: u32) -> u32 {
    heap.set_word(object.wrapping_add(4), 0, 0x03c54);
    heap.set_word(object.wrapping_add(8), 0, 0x03c57);
    heap.set_word(object.wrapping_add(0xc), 0, 0x03c5a);
    heap.set_word(object.wrapping_add(0x10), 0x10, 0x03c5d);
    heap.set_word(object, image.wrapping_add(0x342ec), 0x03c64);
    object
}

/// AI.dll RVA 0x057f0. Initialize the embedded research state.
pub fn construct_057f0(heap: &mut Heap, object: u32, image: u32) -> u32 {
    identity_11510(object.wrapping_add(4));
    construct_06d00(heap, object.wrapping_add(0x10), image);
    construct_06d30(heap, object.wrapping_add(0x24), image);
    heap.set_word(object.wrapping_add(0x364), 0, 0x05814);
    heap.set_word(object.wrapping_add(0x368), 0, 0x0581a);
    heap.set_word(object.wrapping_add(0x36c), 0, 0x05820);
    heap.set_word(object.wrapping_add(0x370), 0, 0x05826);
    heap.set_word(object.wrapping_add(0x374), 0, 0x0582c);
    heap.set_word(object.wrapping_add(0x378), 0, 0x05832);
    heap.set_word(object.wrapping_add(0x37c), 0, 0x05838);
    heap.set_word(object.wrapping_add(0x38c), 0x442f_0000, 0x0583e);
    construct_research_10480(heap, object.wrapping_add(0x390), image);
    construct_06d70(heap, object.wrapping_add(0x7c0), image);
    heap.set_word(object.wrapping_add(0x3bc), 0, 0x05858);
    heap.set_word(object.wrapping_add(0x380), 2, 0x0585e);
    for index in 0..100 {
        heap.set_word(object.wrapping_add(0x38 + index * 4), u32::MAX, 0x05876);
        heap.set_word(object.wrapping_add(0x1c8 + index * 4), u32::MAX, 0x0587c);
    }
    for index in 0..64 {
        let entry = object.wrapping_add(0x3c0 + index * 0x10);
        heap.set_word(entry, 0x3e2a_a64c, 0x05894);
        heap.set_word(entry.wrapping_add(0xc), 1, 0x05897);
        heap.set_word(entry.wrapping_add(4), 0, 0x0589d);
        heap.set_word(entry.wrapping_add(8), 0, 0x058a0);
    }
    heap.set_word(object.wrapping_add(0x388), 0, 0x058a9);
    object
}

/// AI.dll RVA 0x06d00. Initialize the first research container.
pub fn construct_06d00(heap: &mut Heap, object: u32, image: u32) -> u32 {
    heap.set_word(object.wrapping_add(4), 0, 0x06d04);
    heap.set_word(object.wrapping_add(8), 0, 0x06d07);
    heap.set_word(object.wrapping_add(0xc), 0, 0x06d0a);
    heap.set_word(object.wrapping_add(0x10), 0x10, 0x06d0d);
    heap.set_word(object, image.wrapping_add(0x344bc), 0x06d14);
    object
}

/// AI.dll RVA 0x06d30. Initialize the second research container.
pub fn construct_06d30(heap: &mut Heap, object: u32, image: u32) -> u32 {
    heap.set_word(object.wrapping_add(4), 0, 0x06d34);
    heap.set_word(object.wrapping_add(8), 0, 0x06d37);
    heap.set_word(object.wrapping_add(0xc), 0, 0x06d3a);
    heap.set_word(object.wrapping_add(0x10), 0x10, 0x06d3d);
    heap.set_word(object, image.wrapping_add(0x344cc), 0x06d44);
    object
}

/// AI.dll RVA 0x06d70. Initialize the final research container.
pub fn construct_06d70(heap: &mut Heap, object: u32, image: u32) -> u32 {
    heap.set_word(object.wrapping_add(4), 0, 0x06d74);
    heap.set_word(object.wrapping_add(8), 0, 0x06d77);
    heap.set_word(object.wrapping_add(0xc), 0, 0x06d7a);
    heap.set_word(object.wrapping_add(0x10), 0x10, 0x06d7d);
    heap.set_word(object, image.wrapping_add(0x344dc), 0x06d84);
    object
}

/// AI.dll RVA 0x11510. Return ECX in EAX without accessing memory.
pub fn identity_11510(object: u32) -> u32 {
    object
}

/// AI.dll RVA 0x01000 through 0x0103a. Return EAX before the first timeGetTime.
pub fn prepare_super_ai_01000(heap: &mut Heap, owner: u32, image: u32, arg3: u32) -> u32 {
    construct_02800(heap, owner, image);
    construct_11920(heap, owner.wrapping_add(8), image);
    construct_057f0(heap, owner.wrapping_add(0x7c), image);
    heap.set_word(owner, image.wrapping_add(0x341b8), 0x0102c);
    heap.set_word(owner.wrapping_add(4), arg3, 0x01033);
    heap.set_byte(owner.wrapping_add(0x78), 0, 0x01036);
    heap.set_word(owner.wrapping_add(0x850), 0, 0x0103a);
    arg3
}

#[cfg(test)]
mod tests;
