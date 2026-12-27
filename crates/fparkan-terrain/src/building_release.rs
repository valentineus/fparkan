//! The beginning of the building destructor.

use fparkan_x87::ngi32::driver::Heap;

pub mod dispatch_335b0;
pub mod finish_333da;
pub mod normal_33280;
pub mod tree;
pub mod tree_333ca;
pub mod tree_36950;
pub mod tree_36d70;

#[derive(Debug, PartialEq, Eq)]
pub enum BuildingReleaseError<E> {
    Access { site: u32, address: u32 },
    Call { site: u32, error: E },
}

fn read<E>(heap: &Heap, address: u32, site: u32) -> Result<u32, BuildingReleaseError<E>> {
    let mut bytes = [0; 4];
    for (index, byte) in bytes.iter_mut().enumerate() {
        let at = address.wrapping_add(index as u32);
        if at == 0 || !heap.mapped(at) {
            return Err(BuildingReleaseError::Access { site, address: at });
        }
        *byte = heap.byte(at, site);
    }
    Ok(u32::from_le_bytes(bytes))
}

/// Terrain.dll +0x33280 through +0x332cd. Install the building's five
/// interface tables, then call slot +4 of the stored secondary agent.
///
/// The result is the EAX at the call boundary. The caller continues at
/// +0x332d0. The callback may modify the shared heap.
pub fn release_building_agent_33280<E>(
    heap: &mut Heap,
    building: u32,
    image: u32,
    invoke: impl FnOnce(&mut Heap, u32, u32, u32) -> Result<u32, E>,
) -> Result<u32, BuildingReleaseError<E>> {
    release_building_agent_core(heap, building, image, None, invoke)
}

fn release_building_agent_core<E>(
    heap: &mut Heap,
    building: u32,
    image: u32,
    frame: Option<u32>,
    invoke: impl FnOnce(&mut Heap, u32, u32, u32) -> Result<u32, E>,
) -> Result<u32, BuildingReleaseError<E>> {
    for (offset, table, site) in [
        (0, 0x6551c, 0x3329e),
        (4, 0x654fc, 0x332a4),
        (8, 0x654f4, 0x332ab),
        (0xc, 0x654ac, 0x332b2),
        (0x10, 0x6546c, 0x332b9),
    ] {
        heap.try_store_u32(building.wrapping_add(offset), image.wrapping_add(table))
            .map_err(|address| BuildingReleaseError::Access { site, address })?;
    }
    let secondary = read(heap, building.wrapping_add(0x34), 0x332c0)?;
    if let Some(entry_sp) = frame {
        heap.try_store_u32(entry_sp.wrapping_sub(4), 8)
            .map_err(|address| BuildingReleaseError::Access {
                site: 0x332c3,
                address,
            })?;
    }
    let table = read(heap, secondary, 0x332cb)?;
    let method = read(heap, table.wrapping_add(4), 0x332cd)?;
    if let Some(entry_sp) = frame {
        heap.try_store_u32(entry_sp.wrapping_sub(0x1c), image.wrapping_add(0x332d0))
            .map_err(|address| BuildingReleaseError::Access {
                site: 0x332cd,
                address,
            })?;
    }
    invoke(heap, secondary, table, method).map_err(|error| BuildingReleaseError::Call {
        site: 0x332cd,
        error,
    })
}

/// Terrain.dll +0x332d0 through +0x33398. Release the two arrays and their
/// entries in native order. `free` executes Terrain +0x579c0, including its
/// null-pointer path. Each callback can change the building or either array.
///
/// The next instruction reads building +0xa4 and is outside this function.
pub fn release_building_arrays_332d0<E>(
    heap: &mut Heap,
    building: u32,
    free: impl FnMut(&mut Heap, u32, u32) -> Result<(), E>,
) -> Result<(), BuildingReleaseError<E>> {
    release_building_arrays_core(heap, building, None, free).map(|_| ())
}

// The optional frame makes the native argument, return and saved-EBX slots
// visible to callbacks. Its third word is the incoming EBX.
fn release_building_arrays_core<E>(
    heap: &mut Heap,
    building: u32,
    frame: Option<(u32, u32, u32)>,
    mut free: impl FnMut(&mut Heap, u32, u32) -> Result<(), E>,
) -> Result<u32, BuildingReleaseError<E>> {
    let mut ebx = frame.map_or(0, |(_, _, ebx)| ebx);
    let mut release = |heap: &mut Heap, address, site: u32, depth: u32| {
        if let Some((image, entry_sp, _)) = frame {
            for (offset, value, at) in [
                (depth, address, site.wrapping_sub(1)),
                (depth.wrapping_add(4), image.wrapping_add(site + 5), site),
            ] {
                heap.try_store_u32(entry_sp.wrapping_sub(offset), value)
                    .map_err(|address| BuildingReleaseError::Access { site: at, address })?;
            }
        }
        free(heap, address, site).map_err(|error| BuildingReleaseError::Call { site, error })
    };
    let mut count = read(heap, building.wrapping_add(0x44), 0x332d0)? as i32;
    if count != 0 {
        let mut index = 0i32;
        while index < count {
            let base = read(heap, building.wrapping_add(0x4c), 0x332dd)?;
            let entry = read(
                heap,
                base.wrapping_add((index as u32).wrapping_mul(8))
                    .wrapping_add(4),
                0x332e0,
            )?;
            release(heap, entry, 0x332e5, 0x1c)?;

            let base = read(heap, building.wrapping_add(0x54), 0x332ea)?;
            let entry = read(
                heap,
                base.wrapping_add((index as u32).wrapping_mul(8))
                    .wrapping_add(4),
                0x332ed,
            )?;
            release(heap, entry, 0x332f2, 0x20)?;
            count = read(heap, building.wrapping_add(0x44), 0x332f7)? as i32;
            index = index.wrapping_add(1);
        }
        let base = read(heap, building.wrapping_add(0x4c), 0x33302)?;
        release(heap, base, 0x33306, 0x1c)?;
        let base = read(heap, building.wrapping_add(0x54), 0x3330b)?;
        release(heap, base, 0x3330f, 0x20)?;
    }

    let mut count = read(heap, building.wrapping_add(0x48), 0x33317)? as i32;
    if count != 0 {
        if let Some((_, entry_sp, _)) = frame {
            heap.try_store_u32(entry_sp.wrapping_sub(0x1c), ebx)
                .map_err(|address| BuildingReleaseError::Access {
                    site: 0x3331e,
                    address,
                })?;
        }
        let mut index = 0i32;
        let mut offset = 0u32;
        while index < count {
            for (slot, (base_offset, entry_offset, base_site, entry_site, call_site)) in [
                (0x50, 4, 0x33327, 0x3332a, 0x3332f),
                (0x50, 8, 0x33334, 0x33337, 0x3333c),
                (0x50, 0xc, 0x33341, 0x33344, 0x33349),
                (0x58, 4, 0x3334e, 0x33351, 0x33356),
                (0x58, 8, 0x3335b, 0x3335e, 0x33363),
                (0x58, 0xc, 0x33368, 0x3336b, 0x33370),
            ]
            .into_iter()
            .enumerate()
            {
                let base = read(heap, building.wrapping_add(base_offset), base_site)?;
                let entry = read(
                    heap,
                    base.wrapping_add(offset).wrapping_add(entry_offset),
                    entry_site,
                )?;
                release(heap, entry, call_site, 0x20 + (slot as u32) * 4)?;
            }
            count = read(heap, building.wrapping_add(0x48), 0x33375)? as i32;
            index = index.wrapping_add(1);
            offset = offset.wrapping_add(0x10);
        }
        let base = read(heap, building.wrapping_add(0x50), 0x33383)?;
        release(heap, base, 0x33387, 0x20)?;
        let base = read(heap, building.wrapping_add(0x58), 0x3338c)?;
        release(heap, base, 0x33390, 0x24)?;
        if let Some((_, entry_sp, _)) = frame {
            ebx = read(heap, entry_sp.wrapping_sub(0x1c), 0x33398)?;
        }
    }
    Ok(ebx)
}

/// Terrain.dll +0x33399 through +0x333c7. Free two allocations, then
/// dispatch slot +4 on the two stored interfaces. Each address and table
/// is read after the preceding call. The result is EAX from the last call.
pub fn release_building_resources_33399<E>(
    heap: &mut Heap,
    building: u32,
    free: impl FnMut(&mut Heap, u32, u32) -> Result<(), E>,
    invoke: impl FnMut(&mut Heap, u32, u32, u32) -> Result<u32, E>,
) -> Result<u32, BuildingReleaseError<E>> {
    release_building_resources_core(heap, building, None, free, invoke)
}

// The framed entry records the native PUSH and CALL words in the live stack.
// The older entry exposes only the resource calls.
fn release_building_resources_core<E>(
    heap: &mut Heap,
    building: u32,
    frame: Option<(u32, u32)>,
    mut free: impl FnMut(&mut Heap, u32, u32) -> Result<(), E>,
    mut invoke: impl FnMut(&mut Heap, u32, u32, u32) -> Result<u32, E>,
) -> Result<u32, BuildingReleaseError<E>> {
    let stack_word = |heap: &mut Heap, offset: u32, value: u32, site: u32| {
        if let Some((_, entry_sp)) = frame {
            heap.try_store_u32(entry_sp.wrapping_sub(offset), value)
                .map_err(|address| BuildingReleaseError::Access { site, address })?;
        }
        Ok::<_, BuildingReleaseError<E>>(())
    };
    let return_word = |rva: u32| frame.map_or(0, |(image, _)| image.wrapping_add(rva));
    for (offset, load, push, arg_sp, call, ret_sp, ret) in [
        (0xa4, 0x33399, 0x3339f, 0x1c, 0x333a0, 0x20, 0x333a5),
        (0xa8, 0x333a5, 0x333ab, 0x20, 0x333ac, 0x24, 0x333b1),
    ] {
        let allocation = read(heap, building.wrapping_add(offset), load)?;
        stack_word(heap, arg_sp, allocation, push)?;
        stack_word(heap, ret_sp, return_word(ret), call)?;
        free(heap, allocation, call)
            .map_err(|error| BuildingReleaseError::Call { site: call, error })?;
    }
    let mut eax = 0;
    for (offset, load, table_load, call, ret) in [
        (0xc4, 0x333b1, 0x333ba, 0x333bc, 0x333bf),
        (0xc0, 0x333bf, 0x333c5, 0x333c7, 0x333ca),
    ] {
        let receiver = read(heap, building.wrapping_add(offset), load)?;
        let table = read(heap, receiver, table_load)?;
        let method = read(heap, table.wrapping_add(4), call)?;
        stack_word(heap, 0x1c, return_word(ret), call)?;
        eax = invoke(heap, receiver, table, method)
            .map_err(|error| BuildingReleaseError::Call { site: call, error })?;
    }
    Ok(eax)
}

#[cfg(test)]
mod tests;
