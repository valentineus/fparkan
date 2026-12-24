use fparkan_terrain::landscape::query_scene_10680;
use fparkan_x87::ngi32::driver::Heap;
use fparkan_x87::terrain::landscape::{height_fe80, store_height_4f038};
use fparkan_x87::X87Stack;

// iron3d.dll RVA 0xa1d00 @0xa1e3d..0xa1e6c, cache the landscape water height.
pub(super) fn cache_height_a1e41(
    heap: &Heap,
    stack: &mut X87Stack,
    scene: u32,
    level: &mut u32,
    out: &mut u32,
    outer: impl FnOnce(u32, u32, &mut u32) -> u32,
) {
    if scene == 0 {
        return;
    }
    assert!(
        heap.mapped(scene) && heap.word(scene, 0xa1e4b) == 0x10064474,
        "iron3d.dll RVA 0xa1e4b: unknown scene interface {scene:#x}"
    );
    let eax = query_scene_10680(heap, scene, 5, out, outer);
    if eax == 0 {
        return;
    }
    let land = *out;
    assert!(
        land != 0 && heap.mapped(land) && heap.word(land, 0xa1e61) == 0x10064444,
        "iron3d.dll RVA 0xa1e61: unknown landscape interface {land:#x}"
    );
    height_fe80(stack, heap, land);
    *level = store_height_4f038(stack);
}

#[cfg(test)]
mod tests;
