//! Terrain.dll +0x33399 through the call at +0x333d5.

use super::{
    release_building_resources_core, tree_36950::destroy_tree_36950, BuildingReleaseError,
};
use fparkan_x87::ngi32::driver::Heap;

/// Continue the building destructor through +0x333d5. `building` is ESI,
/// and `entry_sp` is ESP on entry to +0x33280. The caller owns the live
/// exception frame at [entry_sp - 4] and the child stack space below it.
///
/// The result is EAX after +0x36950, immediately before +0x333da.
pub fn release_building_resources_tree_33399<E>(
    heap: &mut Heap,
    image: u32,
    building: u32,
    entry_sp: u32,
    mut free: impl FnMut(&mut Heap, u32, u32) -> Result<u32, E>,
    invoke: impl FnMut(&mut Heap, u32, u32, u32) -> Result<u32, E>,
) -> Result<u32, BuildingReleaseError<E>> {
    release_building_resources_core(
        heap,
        building,
        Some((image, entry_sp)),
        |heap, block, site| free(heap, block, site).map(|_| ()),
        invoke,
    )?;

    // +0x333ca is LEA ECX,[ESI+104]. The byte at +0x333d0 is
    // the existing MSVC exception state, whose other bytes stay intact.
    heap.try_store_u8(entry_sp.wrapping_sub(4), 7)
        .map_err(|address| BuildingReleaseError::Access {
            site: 0x333d0,
            address,
        })?;
    let child_sp = entry_sp.wrapping_sub(0x1c);
    // CALL +0x36950 pushes its return address on the same stack.
    heap.try_store_u32(child_sp, image.wrapping_add(0x333da))
        .map_err(|address| BuildingReleaseError::Access {
            site: 0x333d5,
            address,
        })?;
    destroy_tree_36950(heap, image, building.wrapping_add(0x104), child_sp, free)
}

#[cfg(test)]
mod tests;
