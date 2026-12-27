//! Initial equal-range traversal in Terrain.dll +0x36a00.

use super::{
    read, write, BuildingNotificationEntry, BuildingNotificationError, BuildingNotificationState,
};
use crate::building_release::{tree::upper_bound_37540, BuildingReleaseError};
use fparkan_x87::ngi32::driver::Heap;

fn finish<E>(
    heap: &Heap,
    frame: u32,
    eax: u32,
    sites: [u32; 5],
) -> Result<BuildingNotificationState, BuildingNotificationError<E>> {
    let edi = read(heap, frame, sites[0])?;
    let esi = read(heap, frame.wrapping_add(4), sites[1])?;
    let ebp = read(heap, frame.wrapping_add(8), sites[2])?;
    let ebx = read(heap, frame.wrapping_add(12), sites[3])?;
    let eip = read(heap, frame.wrapping_add(0x18), sites[4])?;
    Ok(BuildingNotificationState {
        eax,
        saved: BuildingNotificationEntry {
            ebx,
            ebp,
            esi,
            edi,
            esp: frame.wrapping_add(0x20),
        },
        eip,
    })
}

/// `entry` describes the caller's nonvolatile registers and the entry ESP.
/// Stop before a successor, subtree release, or erase call that still needs
/// its own stack-aware implementation.
pub(super) fn run<E>(
    heap: &mut Heap,
    image: u32,
    tree: u32,
    entry: BuildingNotificationEntry,
) -> Result<BuildingNotificationState, BuildingNotificationError<E>> {
    let sp = entry.esp;
    write(heap, sp.wrapping_sub(12), entry.ebx, 0x36a03)?;
    write(heap, sp.wrapping_sub(16), entry.ebp, 0x36a04)?;
    write(heap, sp.wrapping_sub(20), entry.esi, 0x36a05)?;
    let key_pointer = read(heap, sp.wrapping_add(4), 0x36a06)?;
    write(heap, sp.wrapping_sub(24), entry.edi, 0x36a0a)?;
    let frame = sp.wrapping_sub(24);
    write(heap, frame.wrapping_sub(4), key_pointer, 0x36a0d)?;
    let nested_sp = frame.wrapping_sub(8);
    write(heap, nested_sp, image.wrapping_add(0x36a13), 0x36a0e)?;
    let upper =
        upper_bound_37540(heap, image, tree, nested_sp, key_pointer).map_err(
            |error| match error {
                BuildingReleaseError::Access { site, address } => {
                    BuildingNotificationError::Access { site, address }
                }
                BuildingReleaseError::Call { site, error } => {
                    BuildingNotificationError::Call { site, error }
                }
            },
        )?;

    let header = read(heap, tree.wrapping_add(4), 0x36a13)?;
    let nil = read(heap, image.wrapping_add(0x72698), 0x36a16)?;
    let mut lower = header;
    let mut node = read(heap, header.wrapping_add(4), 0x36a20)?;
    if node != nil {
        let key = read(heap, key_pointer, 0x36a27)?;
        loop {
            let node_key = read(heap, node.wrapping_add(0xc), 0x36a29)?;
            if node_key >= key {
                lower = node;
                node = read(heap, node, 0x36a35)?;
            } else {
                node = read(heap, node.wrapping_add(8), 0x36a2e)?;
            }
            if node == nil {
                break;
            }
        }
    }

    let mut count = 0u32;
    write(heap, frame.wrapping_add(0x1c), 0, 0x36a3f)?;
    let mut cursor = lower;
    while cursor != upper {
        let right = read(heap, cursor.wrapping_add(8), 0x36a47)?;
        count = count.wrapping_add(1);
        if right != nil {
            write(
                heap,
                frame.wrapping_sub(4),
                image.wrapping_add(0x36a54),
                0x36a4f,
            )?;
            return Err(BuildingNotificationError::Unported { site: 0x374a0 });
        }
        let mut parent = read(heap, cursor.wrapping_add(4), 0x36a5c)?;
        if cursor == read(heap, parent.wrapping_add(8), 0x36a5f)? {
            loop {
                cursor = parent;
                parent = read(heap, parent.wrapping_add(4), 0x36a66)?;
                if cursor != read(heap, parent.wrapping_add(8), 0x36a69)? {
                    break;
                }
            }
        }
        if read(heap, cursor.wrapping_add(8), 0x36a6e)? != parent {
            cursor = parent;
        }
    }
    if lower != upper {
        write(heap, frame.wrapping_add(0x1c), count, 0x36a79)?;
    }
    let tree_count = read(heap, tree.wrapping_add(0xc), 0x36a7d)?;
    write(heap, frame.wrapping_add(0x10), lower, 0x36a84)?;
    if tree_count != 0 {
        let header = read(heap, tree.wrapping_add(4), 0x36a8a)?;
        if lower == read(heap, header, 0x36a8d)? && upper == header {
            let root = read(heap, header.wrapping_add(4), 0x36a95)?;
            if root != nil {
                let right = read(heap, root.wrapping_add(8), 0x36a9e)?;
                write(heap, frame.wrapping_sub(4), right, 0x36aa3)?;
                write(
                    heap,
                    frame.wrapping_sub(8),
                    image.wrapping_add(0x36aa9),
                    0x36aa4,
                )?;
                return Err(BuildingNotificationError::Unported { site: 0x37140 });
            }
            let header = read(heap, tree.wrapping_add(4), 0x36ac0)?;
            write(heap, header.wrapping_add(4), nil, 0x36ac3)?;
            let header = read(heap, tree.wrapping_add(4), 0x36ac6)?;
            write(heap, tree.wrapping_add(0xc), 0, 0x36ac9)?;
            write(heap, header, header, 0x36ad0)?;
            let header = read(heap, tree.wrapping_add(4), 0x36ad2)?;
            let eax = read(heap, frame.wrapping_add(0x1c), 0x36ad5)?;
            write(heap, header.wrapping_add(8), header, 0x36ad9)?;
            return finish(
                heap,
                frame,
                eax,
                [0x36adc, 0x36add, 0x36ade, 0x36adf, 0x36ae3],
            );
        }
    }
    if lower != upper {
        write(
            heap,
            frame.wrapping_sub(4),
            image.wrapping_add(0x36af5),
            0x36af0,
        )?;
        return Err(BuildingNotificationError::Unported { site: 0x37180 });
    }
    finish(
        heap,
        frame,
        count,
        [0x36b1a, 0x36b1b, 0x36b1c, 0x36b1d, 0x36b21],
    )
}
