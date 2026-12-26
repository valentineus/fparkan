//! Research scene factory and its deleting methods in MisLoad.dll.

use super::load::{destroy_trf_02970, load_trf_02fe0, TrfLoadHost};
use super::{construct_scene_04be0, construct_trf_028d0};
use crate::ngi32::driver::Heap;
use crate::X87Stack;

fn slot(
    heap: &Heap,
    image: u32,
    object: u32,
    offset: u32,
    expected: u32,
    rva: u32,
) -> Result<(), u32> {
    let table = heap.word(object, rva);
    let entry = table.wrapping_add(offset);
    if !heap.mapped(entry) || heap.word(entry, rva) != image.wrapping_add(expected) {
        return Err(rva);
    }
    Ok(())
}

/// MisLoad.dll RVA 0x25f0, LoadResearch. Arguments are owner, path, word2, group.
pub fn load_research_025f0(
    heap: &mut Heap,
    host: &mut impl TrfLoadHost,
    stack: &mut X87Stack,
    image: u32,
    args: [u32; 4],
) -> Result<u32, u32> {
    let [_owner, path, word2, group] = args;
    if path == 0 {
        return Ok(0);
    }
    let scene = host.allocate(heap, 0x138, 0x261c);
    if scene != 0 {
        construct_scene_04be0(
            heap,
            stack,
            scene,
            word2,
            group,
            image,
            |heap, size, rva| host.allocate(heap, size, rva),
        );
        heap.set_word(scene, image.wrapping_add(0xe130), 0x2643);
        heap.set_word(scene.wrapping_add(0x130), 0, 0x2649);
        heap.set_word(scene.wrapping_add(0x134), u32::MAX, 0x2653);
    }
    let trf = host.allocate(heap, 0x80, 0x266d);
    if trf != 0 {
        construct_trf_028d0(heap, trf, scene, image);
    }
    if scene == 0 {
        return Err(0x2693);
    }
    heap.set_word(scene.wrapping_add(0x130), trf, 0x2693);
    if trf == 0 {
        return Err(0x2699);
    }
    let loaded = slot(heap, image, trf, 0x18, 0x2fe0, 0x26a3)
        .and_then(|()| load_trf_02fe0(heap, host, stack, trf, path));
    match loaded {
        Ok(eax) if eax as u8 != 0 => Ok(scene),
        Ok(_) => {
            // The ordinary failure path deletes the raw TRF before the scene.
            host.free(heap, trf, 0x26b1);
            heap.set_word(scene.wrapping_add(0x130), 0, 0x26bb);
            delete_scene_04cf0(heap, host, image, scene)?;
            Ok(0)
        }
        Err(rva) => Err(rva),
    }
}

/// MisLoad.dll RVA 0x2940, the TRF deleting destructor.
pub fn delete_trf_02940(
    heap: &mut Heap,
    host: &mut impl TrfLoadHost,
    image: u32,
    trf: u32,
    flags: u32,
) -> Result<u32, u32> {
    destroy_trf_02970(heap, host, trf, image)?;
    if flags & 1 != 0 {
        host.free(heap, trf, 0x2952);
    }
    Ok(trf)
}

/// MisLoad.dll RVA 0x2a20, invoke the TRF deleting slot with flag one.
pub fn release_trf_02a20(
    heap: &mut Heap,
    host: &mut impl TrfLoadHost,
    image: u32,
    trf: u32,
) -> Result<u32, u32> {
    if trf != 0 {
        slot(heap, image, trf, 0x7c, 0x2940, 0x2a28)?;
        delete_trf_02940(heap, host, image, trf, 1)?;
    }
    Ok(0)
}

/// MisLoad.dll RVA 0x4c90, release the base scene's array.
pub fn destroy_base_scene_04c90(
    heap: &mut Heap,
    host: &mut impl TrfLoadHost,
    image: u32,
    scene: u32,
) {
    heap.set_word(scene, image.wrapping_add(0xe308), 0x4c90);
    let array = heap.word(scene.wrapping_add(0x10), 0x4c96);
    if array != 0 {
        host.free(heap, array, 0x4c9e);
    }
}

/// MisLoad.dll RVA 0x2730, destroy the research and its base scene.
pub fn destroy_scene_02730(
    heap: &mut Heap,
    host: &mut impl TrfLoadHost,
    image: u32,
    scene: u32,
) -> Result<(), u32> {
    heap.set_word(scene, image.wrapping_add(0xe130), 0x274f);
    let trf = heap.word(scene.wrapping_add(0x130), 0x2755);
    if trf != 0 {
        slot(heap, image, trf, 4, 0x2a20, 0x2768)?;
        release_trf_02a20(heap, host, image, trf)?;
        heap.set_word(scene.wrapping_add(0x130), 0, 0x276b);
    }
    destroy_base_scene_04c90(heap, host, image, scene);
    Ok(())
}

/// MisLoad.dll RVA 0x2700, the research scene deleting destructor.
pub fn delete_scene_02700(
    heap: &mut Heap,
    host: &mut impl TrfLoadHost,
    image: u32,
    scene: u32,
    flags: u32,
) -> Result<u32, u32> {
    destroy_scene_02730(heap, host, image, scene)?;
    if flags & 1 != 0 {
        host.free(heap, scene, 0x2712);
    }
    Ok(scene)
}

/// MisLoad.dll RVA 0x4c70, the base scene deleting destructor.
pub fn delete_base_scene_04c70(
    heap: &mut Heap,
    host: &mut impl TrfLoadHost,
    image: u32,
    scene: u32,
    flags: u32,
) -> u32 {
    destroy_base_scene_04c90(heap, host, image, scene);
    if flags & 1 != 0 {
        host.free(heap, scene, 0x4c80);
    }
    scene
}

/// MisLoad.dll RVA 0x4cf0, release through the scene's deleting slot.
pub fn delete_scene_04cf0(
    heap: &mut Heap,
    host: &mut impl TrfLoadHost,
    image: u32,
    scene: u32,
) -> Result<u32, u32> {
    if scene == 0 {
        return Ok(0);
    }
    let table = heap.word(scene, 0x4cf0);
    let entry = table.wrapping_add(0x58);
    if !heap.mapped(entry) {
        return Err(0x4cf8);
    }
    match heap.word(entry, 0x4cf8).wrapping_sub(image) {
        0x2700 => {
            delete_scene_02700(heap, host, image, scene, 1)?;
        }
        0x4c70 => {
            delete_base_scene_04c70(heap, host, image, scene, 1);
        }
        _ => return Err(0x4cf8),
    }
    Ok(0)
}
