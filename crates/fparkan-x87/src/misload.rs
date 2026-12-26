use crate::ngi32::driver::Heap;
use crate::X87Stack;

pub mod factory;
pub mod load;
pub mod placement;

#[cfg(test)]
mod tests;

/// MisLoad.dll RVA 0x28d0. Construct the research TRF in place.
pub fn construct_trf_028d0(heap: &mut Heap, trf: u32, scene: u32, image: u32) -> u32 {
    heap.set_word(trf.wrapping_add(4), scene, 0x28d8);
    heap.set_word(trf.wrapping_add(8), u32::MAX, 0x28dd);
    for (index, offset) in (0x0c..=0x60).step_by(4).enumerate() {
        heap.set_word(trf.wrapping_add(offset), 0, 0x28e4 + index as u32 * 3);
    }
    heap.set_byte(trf.wrapping_add(0x7c), 0, 0x2926);
    heap.set_word(trf, image.wrapping_add(0xe18c), 0x2929);
    heap.set_word(trf.wrapping_add(0x64), 0, 0x292f);
    heap.set_word(trf.wrapping_add(0x68), 0, 0x2932);
    heap.set_word(trf.wrapping_add(0x6c), 0, 0x2935);
    trf
}

/// MisLoad.dll RVA 0x27a0. Query the scene, leaving the output alone on failure.
pub fn query_scene_027a0(heap: &mut Heap, scene: u32, id: u32, out: u32) -> u32 {
    match id {
        0 | 6 => {
            heap.set_word(out, scene, 0x27d1);
            1
        }
        0x502 => {
            let trf = heap.word(scene.wrapping_add(0x130), 0x27ba);
            heap.set_word(out, trf, 0x27c3);
            1
        }
        _ => 0,
    }
}

/// MisLoad.dll RVA 0x27e0. Read the scene ID.
pub fn get_scene_id_027e0(heap: &Heap, scene: u32) -> u32 {
    heap.word(scene.wrapping_add(0x134), 0x27e0)
}

/// MisLoad.dll RVA 0x27f0. Set the scene ID and preserve the scene in EAX.
pub fn set_scene_id_027f0(heap: &mut Heap, scene: u32, id: u32) -> u32 {
    heap.set_word(scene.wrapping_add(0x134), id, 0x27f9);
    scene
}

/// MisLoad.dll RVA 0x2a30. Set the TRF index and preserve the TRF in EAX.
pub fn set_trf_index_02a30(heap: &mut Heap, trf: u32, index: u32) -> u32 {
    heap.set_word(trf.wrapping_add(8), index, 0x2a39);
    trf
}

/// MisLoad.dll RVA 0x1430. Read the TRF index.
pub fn get_trf_index_01430(heap: &Heap, trf: u32) -> u32 {
    heap.word(trf.wrapping_add(8), 0x1436)
}

/// MisLoad.dll RVA 0x4be0. Construct a research scene. The allocator receives
/// the size and the RVA of the native operator-new call.
pub fn construct_scene_04be0(
    heap: &mut Heap,
    stack: &mut X87Stack,
    scene: u32,
    owner: u32,
    _word2: u32,
    image: u32,
    allocate: impl FnOnce(&mut Heap, u32, u32) -> u32,
) -> u32 {
    heap.set_word(scene, image.wrapping_add(0xe364), 0x4be6);
    let buffer = allocate(heap, 0x28, 0x4bec);
    heap.set_word(scene.wrapping_add(0x10), buffer, 0x4bf1);
    heap.set_word(scene.wrapping_add(0x18), 0xa, 0x4bfa);
    heap.set_word(scene.wrapping_add(0x14), 0, 0x4c01);
    heap.set_word(scene.wrapping_add(4), owner, 0x4c07);
    heap.set_word(scene, image.wrapping_add(0xe308), 0x4c0a);
    heap.set_word(scene.wrapping_add(8), 0, 0x4c10);
    heap.set_word(scene.wrapping_add(0xc), u32::MAX, 0x4c13);
    heap.set_word(scene.wrapping_add(0x128), 0, 0x4c1a);
    heap.set_word(scene.wrapping_add(0x11c), 0, 0x4c20);

    for row in 0..4 {
        for col in 0..4 {
            let value = if row == col { 0x3f80_0000 } else { 0 };
            let offset = (row * 4 + col) * 4;
            stack.fld_m32(value);
            let value = stack.fst_m32();
            heap.set_word(scene.wrapping_add(0x9c + offset), value, 0x4c42);
            let value = stack.fst_m32();
            heap.set_word(scene.wrapping_add(0xdc + offset), value, 0x4c45);
            let value = stack.fst_m32();
            heap.set_word(scene.wrapping_add(0x1c + offset), value, 0x4c47);
            let value = stack.fstp_m32();
            heap.set_word(scene.wrapping_add(0x5c + offset), value, 0x4c4d);
        }
    }
    scene
}
