//! SuperAI's binding of a research TRF.

use crate::ngi32::driver::Heap;

/// AI.dll RVA 0x10480. Initialize the embedded research object.
pub fn construct_research_10480(heap: &mut Heap, object: u32, image: u32) -> u32 {
    heap.set_word(object, image.wrapping_add(0x34684), 0x10484);
    heap.set_word(object.wrapping_add(4), 0, 0x1048a);
    heap.set_word(object.wrapping_add(0xc), 0, 0x1048d);
    heap.set_byte(object.wrapping_add(0x14), 0, 0x10490);
    heap.set_word(object.wrapping_add(0x10), 0, 0x10493);
    heap.set_word(object.wrapping_add(0x18), 0, 0x10496);
    heap.set_word(object.wrapping_add(0x1c), 0, 0x10499);
    heap.set_byte(object.wrapping_add(0x25), 0, 0x1049c);
    heap.set_byte(object.wrapping_add(0x24), 0, 0x1049f);
    heap.set_word(object.wrapping_add(0x20), 0, 0x104a2);
    heap.set_word(object.wrapping_add(0x28), 0, 0x104a5);
    object
}

/// AI.dll RVA 0x10e30. Store the parent and return it in EAX.
pub fn set_research_parent_10e30(heap: &mut Heap, object: u32, parent: u32) -> u32 {
    heap.set_word(object.wrapping_add(0x28), parent, 0x10e34);
    parent
}

/// AI.dll RVA 0x1f90. Read the TRF bound to SuperAI.
pub fn get_research_01f90(heap: &Heap, super_ai: u32) -> u32 {
    heap.word(super_ai.wrapping_add(0x42c), 0x1f94)
}

/// AI.dll RVA 0x10c10. The flag controls deletion of the owned pointer.
pub fn release_research_buffer_10c10(
    heap: &mut Heap,
    object: u32,
    incoming_eax: u32,
    delete: impl FnOnce(&mut Heap, u32, u32) -> u32,
) -> u32 {
    let flag = heap.byte(object.wrapping_add(0x24), 0x10c10);
    if flag == 0 {
        return incoming_eax & !0xff;
    }
    let owned = heap.word(object.wrapping_add(8), 0x10c17);
    delete(heap, owned, 0x10c1b)
}

/// AI.dll RVA 0x104b0. Release the owned buffer before the later allocation.
pub fn destroy_research_104b0(
    heap: &mut Heap,
    object: u32,
    image: u32,
    incoming_eax: u32,
    mut delete: impl FnMut(&mut Heap, u32, u32) -> u32,
) -> u32 {
    heap.set_word(object, image.wrapping_add(0x34684), 0x104b3);
    release_research_buffer_10c10(heap, object, incoming_eax, &mut delete);
    let allocation = heap.word(object.wrapping_add(0x1c), 0x104be);
    heap.set_word(object.wrapping_add(0x20), 0, 0x104c1);
    if allocation == 0 {
        return 0;
    }
    let eax = delete(heap, allocation, 0x104cd);
    heap.set_word(object.wrapping_add(0x1c), 0, 0x104d5);
    eax
}

/// AI.dll RVA 0x10e00. Store the TRF before testing the refresh flag.
pub fn bind_trf_10e00(
    heap: &mut Heap,
    subobject: u32,
    trf: u32,
    refresh: impl FnOnce(&mut Heap, u32) -> u32,
) -> u32 {
    heap.set_word(subobject.wrapping_add(0x20), trf, 0x10e06);
    if trf == 0 {
        return 0;
    }
    let flag = heap.byte(subobject.wrapping_add(0x24), 0x10e0b);
    if flag == 0 {
        return trf & !0xff;
    }
    refresh(heap, subobject)
}

/// AI.dll RVA 0x1fa0. The virtual slot passes the embedded object to 0x10e00.
pub fn bind_research_01fa0(
    heap: &mut Heap,
    super_ai: u32,
    trf: u32,
    refresh: impl FnOnce(&mut Heap, u32) -> u32,
) -> u32 {
    bind_trf_10e00(heap, super_ai.wrapping_add(0x40c), trf, refresh)
}

#[cfg(test)]
mod tests;
