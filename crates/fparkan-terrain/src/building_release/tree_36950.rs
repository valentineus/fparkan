//! Terrain.dll +0x36950. Destroy a building's tree and release its shared head.

use super::{read, tree::release_tree_37140, tree_36d70::erase_tree_36d70, BuildingReleaseError};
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

/// `entry_sp` is the native entry stack pointer. Its words at -8, -4 and
/// -28 hold the caller's next iterator, erase result and erase argument.
/// `free` executes +0x579c0 and returns its EAX. It may change the shared heap.
pub fn destroy_tree_36950<E>(
    heap: &mut Heap,
    image: u32,
    tree: u32,
    entry_sp: u32,
    mut free: impl FnMut(&mut Heap, u32, u32) -> Result<u32, E>,
) -> Result<u32, BuildingReleaseError<E>> {
    let next_slot = entry_sp.wrapping_sub(8);
    let out_slot = entry_sp.wrapping_sub(4);
    let erase_slot = entry_sp.wrapping_sub(28);
    let nil_slot = image.wrapping_add(0x72698);
    let count_slot = image.wrapping_add(0x72694);

    let header = read(heap, tree.wrapping_add(4), 0x3695a)?;
    let count = read(heap, tree.wrapping_add(0xc), 0x3695d)?;
    let first = read(heap, header, 0x36962)?;
    write(heap, next_slot, first, 0x36964)?;

    // +0x3696c compares EAX with the copy in ECX. A nonzero count
    // therefore takes the subtree-release path even if first == header.
    if count != 0 {
        let root = read(heap, header.wrapping_add(4), 0x36970)?;
        release_tree_37140(heap, image, root, &mut |heap, node, site| {
            free(heap, node, site).map(|_| ())
        })?;
        let header = read(heap, tree.wrapping_add(4), 0x3697b)?;
        let nil = read(heap, nil_slot, 0x3697e)?;
        write(heap, header.wrapping_add(4), nil, 0x36984)?;
        let header = read(heap, tree.wrapping_add(4), 0x36987)?;
        write(heap, tree.wrapping_add(0xc), 0, 0x3698a)?;
        write(heap, header, header, 0x3698d)?;
        let header = read(heap, tree.wrapping_add(4), 0x3698f)?;
        write(heap, header.wrapping_add(8), header, 0x36992)?;
    } else if first != header {
        let mut current = first;
        loop {
            // The caller advances its own iterator before erasing current.
            super::tree::advance_tree_37180(heap, image, next_slot)?;
            write(heap, erase_slot, current, 0x369ab)?;
            erase_tree_36d70(
                heap,
                image,
                tree,
                out_slot,
                erase_slot,
                |heap, node, site| free(heap, node, site).map(|_| ()),
            )?;
            current = read(heap, next_slot, 0x369b4)?;
            if current == header {
                break;
            }
        }
    }

    let header = read(heap, tree.wrapping_add(4), 0x369bd)?;
    free(heap, header, 0x369c1).map_err(|error| BuildingReleaseError::Call {
        site: 0x369c1,
        error,
    })?;
    write(heap, tree.wrapping_add(4), 0, 0x369c6)?;
    write(heap, tree.wrapping_add(0xc), 0, 0x369c9)?;
    let count = read(heap, count_slot, 0x369cc)?.wrapping_sub(1);
    write(heap, count_slot, count, 0x369d5)?;
    if count != 0 {
        return Ok(count);
    }
    let nil = read(heap, nil_slot, 0x369dc)?;
    write(heap, nil_slot, 0, 0x369e1)?;
    if nil == 0 {
        Ok(0)
    } else {
        free(heap, nil, 0x369ec).map_err(|error| BuildingReleaseError::Call {
            site: 0x369ec,
            error,
        })
    }
}

#[cfg(test)]
mod tests;
