//! The normal return path of Terrain.dll +0x33280.

use super::{
    finish_333da::release_building_tail_33399, read, release_building_agent_core,
    release_building_arrays_core, BuildingReleaseError,
};
use fparkan_x87::ngi32::driver::Heap;
use std::cell::RefCell;

/// Registers supplied by the caller on entry to +0x33280.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildingReleaseEntry {
    pub ecx: u32,
    pub ebx: u32,
    pub esi: u32,
    pub edi: u32,
    pub esp: u32,
}

/// Registers and return address after the normal RET at +0x33479.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildingReleaseReturn {
    pub eax: u32,
    pub ebx: u32,
    pub ecx: u32,
    pub esi: u32,
    pub edi: u32,
    pub esp: u32,
    pub eip: u32,
}

fn write_word<E>(
    heap: &mut Heap,
    address: u32,
    value: u32,
    site: u32,
) -> Result<(), BuildingReleaseError<E>> {
    heap.try_store_u32(address, value)
        .map_err(|address| BuildingReleaseError::Access { site, address })
}

/// Execute the destructor through its normal return. `fs_head` is the live
/// FS:[0] slot borrowed from the caller. Callbacks receive that same slot and
/// the same heap, and may change both. They must return normally according to
/// the native calling convention. Errors leave the frame at the failing site.
pub fn release_building_33280<E>(
    heap: &mut Heap,
    image: u32,
    entry: BuildingReleaseEntry,
    fs_head: &mut u32,
    mut free: impl FnMut(&mut Heap, &mut u32, u32, u32) -> Result<u32, E>,
    mut invoke: impl FnMut(&mut Heap, &mut u32, u32, u32, u32) -> Result<u32, E>,
) -> Result<BuildingReleaseReturn, BuildingReleaseError<E>> {
    let sp = entry.esp;
    write_word(heap, sp.wrapping_sub(4), u32::MAX, 0x33280)?;
    write_word(
        heap,
        sp.wrapping_sub(8),
        image.wrapping_add(0x63225),
        0x33282,
    )?;
    write_word(heap, sp.wrapping_sub(12), *fs_head, 0x3328d)?;
    *fs_head = sp.wrapping_sub(12);
    write_word(heap, sp.wrapping_sub(16), entry.ecx, 0x33295)?;
    write_word(heap, sp.wrapping_sub(20), entry.esi, 0x33296)?;
    write_word(heap, sp.wrapping_sub(24), entry.edi, 0x33299)?;
    write_word(heap, sp.wrapping_sub(16), entry.ecx, 0x3329a)?;

    // Both kinds of callbacks can borrow the live FS slot during a call.
    let fs = RefCell::new(fs_head);
    let mut call = |heap: &mut Heap, receiver, table, method| {
        invoke(heap, &mut **fs.borrow_mut(), receiver, table, method)
    };
    let mut release =
        |heap: &mut Heap, block, site| free(heap, &mut **fs.borrow_mut(), block, site);
    release_building_agent_core(heap, entry.ecx, image, Some(sp), &mut call)?;
    let ebx = release_building_arrays_core(
        heap,
        entry.ecx,
        Some((image, sp, entry.ebx)),
        |heap, block, site| release(heap, block, site).map(|_| ()),
    )?;
    let tail = release_building_tail_33399(heap, image, entry.ecx, sp, release, call)?;

    // The epilogue reads the saved words again, including a changed return
    // address. FS is restored before RET reads the caller's return address.
    let ecx = read(heap, sp.wrapping_sub(12), 0x33469)?;
    let edi = read(heap, sp.wrapping_sub(24), 0x3346d)?;
    let esi = read(heap, sp.wrapping_sub(20), 0x3346e)?;
    **fs.borrow_mut() = ecx;
    let eip = read(heap, sp, 0x33479)?;
    Ok(BuildingReleaseReturn {
        eax: tail.eax,
        ebx,
        ecx,
        esi,
        edi,
        esp: sp.wrapping_add(4),
        eip,
    })
}

#[cfg(test)]
mod tests;
