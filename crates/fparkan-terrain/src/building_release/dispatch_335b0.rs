//! Building deleting wrappers and their adjusting thunks.

use super::{
    normal_33280::{release_building_33280, BuildingReleaseEntry},
    read, BuildingReleaseError,
};
use fparkan_x87::ngi32::driver::Heap;

/// Return and preserved registers at a wrapper return or transfer.
/// Volatile ECX/EDX and flags are not carried across a transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildingDispatchState {
    pub eax: u32,
    pub ebx: u32,
    pub esi: u32,
    pub edi: u32,
    pub esp: u32,
    pub eip: u32,
}

/// A modified return address transfers control before the wrapper can continue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildingDispatchOutcome {
    Returned(BuildingDispatchState),
    Transferred(BuildingDispatchState),
}

#[derive(Debug, PartialEq, Eq)]
pub enum BuildingSlotError<E> {
    Release(BuildingReleaseError<E>),
    UnknownMethod {
        site: u32,
        receiver: u32,
        table: u32,
        method: u32,
    },
}

fn store<E>(
    heap: &mut Heap,
    address: u32,
    value: u32,
    site: u32,
) -> Result<(), BuildingReleaseError<E>> {
    heap.try_store_u32(address, value)
        .map_err(|address| BuildingReleaseError::Access { site, address })
}

// The two wrappers differ in their pointer adjustment and instruction addresses.
// The free callback owns the internal +579c0/+5891f stack frames. This wrapper
// owns the argument and return words pushed by its own CALL.
fn release_wrapper<E>(
    heap: &mut Heap,
    image: u32,
    entry: BuildingReleaseEntry,
    building: u32,
    sites: (u32, u32, u32, u32, u32),
    fs_head: &mut u32,
    mut free: impl FnMut(&mut Heap, &mut u32, u32, u32) -> Result<u32, E>,
    invoke: impl FnMut(&mut Heap, &mut u32, u32, u32, u32) -> Result<u32, E>,
) -> Result<BuildingDispatchOutcome, BuildingReleaseError<E>> {
    let (push, destructor_call, destructor_return, free_call, free_return) = sites;
    let sp = entry.esp;
    store(heap, sp.wrapping_sub(4), entry.esi, push)?;
    let mut ebx = entry.ebx;
    let mut edi = entry.edi;
    if building != 0 {
        store(
            heap,
            sp.wrapping_sub(8),
            image.wrapping_add(destructor_return),
            destructor_call,
        )?;
        let result = release_building_33280(
            heap,
            image,
            BuildingReleaseEntry {
                ecx: building,
                ebx,
                esi: building,
                edi,
                esp: sp.wrapping_sub(8),
            },
            fs_head,
            &mut free,
            invoke,
        )?;
        ebx = result.ebx;
        edi = result.edi;
        if result.eip != image.wrapping_add(destructor_return) {
            return Ok(BuildingDispatchOutcome::Transferred(
                BuildingDispatchState {
                    eax: result.eax,
                    ebx,
                    esi: result.esi,
                    edi,
                    esp: result.esp,
                    eip: result.eip,
                },
            ));
        }
        // The wrapper uses the ESI actually restored by the destructor.
        store(
            heap,
            sp.wrapping_sub(8),
            result.esi,
            free_call.wrapping_sub(1),
        )?;
        store(
            heap,
            sp.wrapping_sub(12),
            image.wrapping_add(free_return),
            free_call,
        )?;
        let eax = free(heap, fs_head, result.esi, free_call).map_err(|error| {
            BuildingReleaseError::Call {
                site: free_call,
                error,
            }
        })?;
        let eip = read(heap, sp.wrapping_sub(12), 0x579ca)?;
        if eip != image.wrapping_add(free_return) {
            return Ok(BuildingDispatchOutcome::Transferred(
                BuildingDispatchState {
                    eax,
                    ebx,
                    esi: result.esi,
                    edi,
                    esp: sp.wrapping_sub(8),
                    eip,
                },
            ));
        }
    }
    let esi = read(heap, sp.wrapping_sub(4), free_return.wrapping_add(5))?;
    let eip = read(heap, sp, free_return.wrapping_add(6))?;
    Ok(BuildingDispatchOutcome::Returned(BuildingDispatchState {
        eax: 0,
        ebx,
        esi,
        edi,
        esp: sp.wrapping_add(4),
        eip,
    }))
}

/// Terrain.dll +0x335b0. ECX is the building address.
pub fn release_building_335b0<E>(
    heap: &mut Heap,
    image: u32,
    entry: BuildingReleaseEntry,
    fs_head: &mut u32,
    free: impl FnMut(&mut Heap, &mut u32, u32, u32) -> Result<u32, E>,
    invoke: impl FnMut(&mut Heap, &mut u32, u32, u32, u32) -> Result<u32, E>,
) -> Result<BuildingDispatchOutcome, BuildingReleaseError<E>> {
    release_wrapper(
        heap,
        image,
        entry,
        entry.ecx,
        (0x335b0, 0x335b7, 0x335bc, 0x335bd, 0x335c2),
        fs_head,
        free,
        invoke,
    )
}

/// Terrain.dll +0x339d0. The null check follows the wrapping subtraction of 8.
pub fn release_building_339d0<E>(
    heap: &mut Heap,
    image: u32,
    entry: BuildingReleaseEntry,
    fs_head: &mut u32,
    free: impl FnMut(&mut Heap, &mut u32, u32, u32) -> Result<u32, E>,
    invoke: impl FnMut(&mut Heap, &mut u32, u32, u32, u32) -> Result<u32, E>,
) -> Result<BuildingDispatchOutcome, BuildingReleaseError<E>> {
    release_wrapper(
        heap,
        image,
        entry,
        entry.ecx.wrapping_sub(8),
        (0x339d0, 0x339da, 0x339df, 0x339e0, 0x339e5),
        fs_head,
        free,
        invoke,
    )
}

/// Terrain.dll +0x37a60. The jump to +0x335b0 keeps the caller's frame.
pub fn release_building_37a60<E>(
    heap: &mut Heap,
    image: u32,
    mut entry: BuildingReleaseEntry,
    fs_head: &mut u32,
    free: impl FnMut(&mut Heap, &mut u32, u32, u32) -> Result<u32, E>,
    invoke: impl FnMut(&mut Heap, &mut u32, u32, u32, u32) -> Result<u32, E>,
) -> Result<BuildingDispatchOutcome, BuildingReleaseError<E>> {
    entry.ecx = entry.ecx.wrapping_sub(4);
    release_building_335b0(heap, image, entry, fs_head, free, invoke)
}

/// Terrain.dll +0x37a80. The jump to +0x335b0 keeps the caller's frame.
pub fn release_building_37a80<E>(
    heap: &mut Heap,
    image: u32,
    mut entry: BuildingReleaseEntry,
    fs_head: &mut u32,
    free: impl FnMut(&mut Heap, &mut u32, u32, u32) -> Result<u32, E>,
    invoke: impl FnMut(&mut Heap, &mut u32, u32, u32, u32) -> Result<u32, E>,
) -> Result<BuildingDispatchOutcome, BuildingReleaseError<E>> {
    entry.ecx = entry.ecx.wrapping_sub(0xc);
    release_building_335b0(heap, image, entry, fs_head, free, invoke)
}

/// Terrain.dll +0x37ae0. The jump to +0x335b0 keeps the caller's frame.
pub fn release_building_37ae0<E>(
    heap: &mut Heap,
    image: u32,
    mut entry: BuildingReleaseEntry,
    fs_head: &mut u32,
    free: impl FnMut(&mut Heap, &mut u32, u32, u32) -> Result<u32, E>,
    invoke: impl FnMut(&mut Heap, &mut u32, u32, u32, u32) -> Result<u32, E>,
) -> Result<BuildingDispatchOutcome, BuildingReleaseError<E>> {
    entry.ecx = entry.ecx.wrapping_sub(0x10);
    release_building_335b0(heap, image, entry, fs_head, free, invoke)
}

/// Dispatch the live interface's slot +4. `site` identifies the caller's
/// virtual call for access faults. Unknown overrides are reported to the caller.
pub fn release_building_slot_4<E>(
    heap: &mut Heap,
    image: u32,
    entry: BuildingReleaseEntry,
    site: u32,
    fs_head: &mut u32,
    free: impl FnMut(&mut Heap, &mut u32, u32, u32) -> Result<u32, E>,
    invoke: impl FnMut(&mut Heap, &mut u32, u32, u32, u32) -> Result<u32, E>,
) -> Result<BuildingDispatchOutcome, BuildingSlotError<E>> {
    let table = read(heap, entry.ecx, site).map_err(BuildingSlotError::Release)?;
    let method = read(heap, table.wrapping_add(4), site).map_err(BuildingSlotError::Release)?;
    let result = match method.wrapping_sub(image) {
        0x335b0 => release_building_335b0(heap, image, entry, fs_head, free, invoke),
        0x339d0 => release_building_339d0(heap, image, entry, fs_head, free, invoke),
        0x37a60 => release_building_37a60(heap, image, entry, fs_head, free, invoke),
        0x37a80 => release_building_37a80(heap, image, entry, fs_head, free, invoke),
        0x37ae0 => release_building_37ae0(heap, image, entry, fs_head, free, invoke),
        _ => {
            return Err(BuildingSlotError::UnknownMethod {
                site,
                receiver: entry.ecx,
                table,
                method,
            })
        }
    };
    result.map_err(BuildingSlotError::Release)
}

#[cfg(test)]
mod tests;
