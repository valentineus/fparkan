//! The building's primary and embedded scene interface queries.

use fparkan_x87::ngi32::driver::Heap;

/// Terrain.dll's building and embedded scene interface tables.
pub const BUILDING_TABLE: u32 = 0x1006_551c;
pub const SCENE_TABLE: u32 = 0x1006_54f4;

/// Terrain.dll 0x33ab0. The callback invokes the selected object's query.
pub fn query_33ab0(
    heap: &mut Heap,
    building: u32,
    iid: u32,
    out: &mut u32,
    mut query: impl FnMut(&mut Heap, u32, u32, u32, &mut u32) -> u32,
) -> u32 {
    query_33ab0_with_sites(
        heap,
        building,
        iid,
        out,
        |heap, receiver, method, iid, out, _| query(heap, receiver, method, iid, out),
    )
}

/// The same query, with the original callsite passed to the dispatcher.
pub fn query_33ab0_with_sites(
    heap: &mut Heap,
    building: u32,
    iid: u32,
    out: &mut u32,
    query: impl FnMut(&mut Heap, u32, u32, u32, &mut u32, u32) -> u32,
) -> u32 {
    query_33ab0_at(heap, building, iid, out, 0x1000_0000, query)
}

/// The same query with the loaded Terrain image base used to identify its
/// embedded scene method.
pub fn query_33ab0_at(
    heap: &mut Heap,
    building: u32,
    iid: u32,
    out: &mut u32,
    image: u32,
    mut query: impl FnMut(&mut Heap, u32, u32, u32, &mut u32, u32) -> u32,
) -> u32 {
    let outer = heap.word(building.wrapping_add(0x14), 0x33ab0);
    if outer != 0 {
        let table = heap.word(outer, 0x33abc);
        let method = heap.word(table, 0x33ac1);
        return query(heap, outer, method, iid, out, 0x33ac1);
    }
    let scene = building.wrapping_add(8);
    let table = heap.word(scene, 0x33acb);
    let method = heap.word(table, 0x33ad2);
    if method == image.wrapping_add(0x339f0) {
        query_339f0(heap, scene, iid, out, |heap, receiver, method, iid, out| {
            query(heap, receiver, method, iid, out, 0x33a78)
        })
    } else {
        query(heap, scene, method, iid, out, 0x33ad2)
    }
}

/// Terrain.dll 0x339f0. Unrecognized local IDs call the mesh's query slot.
pub fn query_339f0(
    heap: &mut Heap,
    scene: u32,
    iid: u32,
    out: &mut u32,
    query: impl FnOnce(&mut Heap, u32, u32, u32, &mut u32) -> u32,
) -> u32 {
    let base = scene.wrapping_sub(8);
    let local = match iid {
        0 | 6 => Some(base),
        0x11 => Some(if base == 0 { 0 } else { scene.wrapping_sub(4) }),
        0x17 => Some(if base == 0 { 0 } else { scene.wrapping_add(4) }),
        0x18 => Some(if base == 0 { 0 } else { scene.wrapping_add(8) }),
        _ => None,
    };
    if let Some(value) = local {
        *out = value;
        return 1;
    }
    let mesh = heap.word(scene.wrapping_add(0x2c), 0x33a6d);
    let table = heap.word(mesh, 0x33a75);
    let method = heap.word(table, 0x33a78);
    query(heap, mesh, method, iid, out)
}

#[cfg(test)]
mod tests;
