//! The native tree traversal and destruction helpers used by buildings.

use super::{read, BuildingReleaseError};
use fparkan_x87::ngi32::driver::Heap;

fn write<E>(
    heap: &mut Heap,
    address: u32,
    value: u32,
    site: u32,
) -> Result<(), BuildingReleaseError<E>> {
    heap.try_store_u32(address, value)
        .map_err(|address| BuildingReleaseError::Access { site, address })
}

/// Terrain.dll +0x37540. Find the first node strictly greater than the key.
/// `entry_sp` points to the return address and the next word holds the key
/// pointer. An empty tree returns its header without reading that pointer.
pub fn upper_bound_37540<E>(
    heap: &mut Heap,
    image: u32,
    tree: u32,
    entry_sp: u32,
    esi: u32,
) -> Result<u32, BuildingReleaseError<E>> {
    let mut candidate = read(heap, tree.wrapping_add(4), 0x37540)?;
    let nil = read(heap, image.wrapping_add(0x72698), 0x37543)?;
    let mut node = read(heap, candidate.wrapping_add(4), 0x37549)?;
    if node != nil {
        write(heap, entry_sp.wrapping_sub(4), esi, 0x37550)?;
        let key_pointer = read(heap, entry_sp.wrapping_add(4), 0x37551)?;
        let key = read(heap, key_pointer, 0x37555)?;
        loop {
            let node_key = read(heap, node.wrapping_add(0xc), 0x37557)?;
            if key < node_key {
                candidate = node;
                node = read(heap, node, 0x3755e)?;
            } else {
                node = read(heap, node.wrapping_add(8), 0x37562)?;
            }
            if node == nil {
                break;
            }
        }
        let _ = read(heap, entry_sp.wrapping_sub(4), 0x37569)?;
    }
    let _ = read(heap, entry_sp, 0x3756a)?;
    Ok(candidate)
}

/// Terrain.dll +0x37180. Advance the iterator word in place and return
/// the EAX left by the traversal. The nil node is read once from the image.
pub fn advance_tree_37180<E>(
    heap: &mut Heap,
    image: u32,
    iterator: u32,
) -> Result<u32, BuildingReleaseError<E>> {
    let current = read(heap, iterator, 0x37180)?;
    let nil = read(heap, image.wrapping_add(0x72698), 0x37183)?;
    let mut right = read(heap, current.wrapping_add(8), 0x37189)?;
    if right != nil {
        let mut eax = read(heap, right, 0x37190)?;
        while eax != nil {
            right = eax;
            eax = read(heap, right, 0x37198)?;
        }
        write(heap, iterator, right, 0x3719e)?;
        return Ok(eax);
    }

    let mut parent = read(heap, current.wrapping_add(4), 0x371a2)?;
    let mut node = read(heap, iterator, 0x371a5)?;
    if node == read(heap, parent.wrapping_add(8), 0x371a7)? {
        loop {
            write(heap, iterator, parent, 0x371ac)?;
            parent = read(heap, parent.wrapping_add(4), 0x371ae)?;
            node = read(heap, iterator, 0x371b1)?;
            if node != read(heap, parent.wrapping_add(8), 0x371b3)? {
                break;
            }
        }
    }
    let node = read(heap, iterator, 0x371b8)?;
    if read(heap, node.wrapping_add(8), 0x371ba)? != parent {
        write(heap, iterator, parent, 0x371bf)?;
    }
    Ok(parent)
}

/// Terrain.dll +0x37140. Release the right subtree, then each node on
/// the left chain. `free` executes +0x579c0 and may change the tree or nil.
pub fn release_tree_37140<E>(
    heap: &mut Heap,
    image: u32,
    root: u32,
    free: &mut impl FnMut(&mut Heap, u32, u32) -> Result<(), E>,
) -> Result<u32, BuildingReleaseError<E>> {
    let nil_slot = image.wrapping_add(0x72698);
    let mut nil = read(heap, nil_slot, 0x37140)?;
    let mut node = root;
    while node != nil {
        let right = read(heap, node.wrapping_add(8), 0x37154)?;
        release_tree_37140(heap, image, right, free)?;
        let left = read(heap, node, 0x3715f)?;
        free(heap, node, 0x37162).map_err(|error| BuildingReleaseError::Call {
            site: 0x37162,
            error,
        })?;
        nil = read(heap, nil_slot, 0x37167)?;
        node = left;
    }
    Ok(nil)
}

#[cfg(test)]
mod tests;
