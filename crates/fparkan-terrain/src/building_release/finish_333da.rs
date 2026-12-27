//! Terrain.dll +0x333da through +0x33466.

use super::{read, tree_333ca::release_building_resources_tree_33399, BuildingReleaseError};
use fparkan_x87::ngi32::driver::Heap;

/// Registers at +0x33469, before the destructor's epilogue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildingTailRegisters {
    pub eax: u32,
    pub esi: u32,
}

fn free_allocation<E>(
    heap: &mut Heap,
    image: u32,
    entry_sp: u32,
    allocation: u32,
    push: u32,
    call: u32,
    ret: u32,
    free: &mut impl FnMut(&mut Heap, u32, u32) -> Result<u32, E>,
) -> Result<u32, BuildingReleaseError<E>> {
    for (address, value, site) in [
        (entry_sp.wrapping_sub(0x1c), allocation, push),
        (entry_sp.wrapping_sub(0x20), image.wrapping_add(ret), call),
    ] {
        heap.try_store_u32(address, value)
            .map_err(|address| BuildingReleaseError::Access { site, address })?;
    }
    free(heap, allocation, call).map_err(|error| BuildingReleaseError::Call { site: call, error })
}

/// Finish the eight conditional releases. `building` is ESI and `entry_sp`
/// is ESP on entry to +0x33280. `eax` is the result of +0x36950.
/// The stack and all building fields remain in the caller's shared heap.
pub fn continue_building_allocations_333da<E>(
    heap: &mut Heap,
    image: u32,
    building: u32,
    entry_sp: u32,
    mut eax: u32,
    mut free: impl FnMut(&mut Heap, u32, u32) -> Result<u32, E>,
) -> Result<BuildingTailRegisters, BuildingReleaseError<E>> {
    // Each of these loads overwrites EAX, even when the release is skipped.
    for (offset, load, push, call, ret) in [
        (0xdc, 0x333da, 0x333e4, 0x333e5, 0x333ea),
        (0xd0, 0x333ed, 0x333f7, 0x333f8, 0x333fd),
        (0x98, 0x33400, 0x3340a, 0x3340b, 0x33410),
        (0x8c, 0x33413, 0x3341d, 0x3341e, 0x33423),
        (0x80, 0x33426, 0x33430, 0x33431, 0x33436),
        (0x74, 0x33439, 0x33440, 0x33441, 0x33446),
        (0x68, 0x33449, 0x33450, 0x33451, 0x33456),
    ] {
        eax = read(heap, building.wrapping_add(offset), load)?;
        if eax != 0 {
            eax = free_allocation(heap, image, entry_sp, eax, push, call, ret, &mut free)?;
        }
    }
    // The final load uses ESI. A skipped release therefore preserves EAX.
    let esi = read(heap, building.wrapping_add(0x5c), 0x33459)?;
    if esi != 0 {
        eax = free_allocation(
            heap, image, entry_sp, esi, 0x33460, 0x33461, 0x33466, &mut free,
        )?;
    }
    Ok(BuildingTailRegisters { eax, esi })
}

/// Continue the same destructor frame from +0x33399 to +0x33469.
pub fn release_building_tail_33399<E>(
    heap: &mut Heap,
    image: u32,
    building: u32,
    entry_sp: u32,
    mut free: impl FnMut(&mut Heap, u32, u32) -> Result<u32, E>,
    invoke: impl FnMut(&mut Heap, u32, u32, u32) -> Result<u32, E>,
) -> Result<BuildingTailRegisters, BuildingReleaseError<E>> {
    let eax =
        release_building_resources_tree_33399(heap, image, building, entry_sp, &mut free, invoke)?;
    continue_building_allocations_333da(heap, image, building, entry_sp, eax, free)
}

#[cfg(test)]
mod tests;
