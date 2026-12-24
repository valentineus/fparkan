use super::arrays::{insert_ids_63a0, insert_nodes_37e0};
use crate::ngi32::driver::Heap;

const NO: u32 = u32::MAX;

/// ArealMap.dll RVA 0x7940, compare two unsigned identifiers for tree placement.
pub fn compare_7940(existing: u32, candidate: u32) -> u32 {
    match existing.cmp(&candidate) {
        core::cmp::Ordering::Less => NO,
        core::cmp::Ordering::Equal => 0,
        core::cmp::Ordering::Greater => 1,
    }
}

/// ArealMap.dll RVA 0x24fc0, find an active identifier starting at a node.
pub fn find_24fc0(heap: &Heap, t: u32, id: u32, mut index: u32) -> u32 {
    loop {
        let ids = heap.word(t.wrapping_add(0x24), 0x24fce);
        let nodes = heap.word(t.wrapping_add(0x10), 0x24fd1);
        let node = nodes.wrapping_add(index.wrapping_mul(16));
        assert_eq!(
            heap.word(t, 0x24fdc),
            0x100393d0,
            "ArealMap.dll RVA 0x24fe4: unsupported tree vtable"
        );
        let cmp = compare_7940(
            heap.word(ids.wrapping_add(index.wrapping_mul(4)), 0x7948),
            id,
        );
        if heap.word(node, 0x24fe6) == 0 && cmp == 0 {
            return index;
        }
        index = if cmp == 1 {
            heap.word(node.wrapping_add(8), 0x24ff4)
        } else {
            heap.word(node.wrapping_add(0xc), 0x25000)
        };
        if index == NO {
            return NO;
        }
    }
}

/// ArealMap.dll RVA 0x12690, find a free node or append to both arrays.
pub fn unused_12690<C>(
    heap: &mut Heap,
    t: u32,
    err: u32,
    ctx: &mut C,
    allocate: &mut impl FnMut(&mut C, &mut Heap, u32, u32) -> u32,
    delete: &mut impl FnMut(&mut C, &mut Heap, u32, u32) -> u32,
) -> Result<u32, [u32; 6]> {
    let count = heap.word(t.wrapping_add(8), 0x1269c);
    if (count as i32) > 1 {
        let nodes = heap.word(t.wrapping_add(0x10), 0x126a3);
        for index in 1..count {
            let node = nodes.wrapping_add(index.wrapping_mul(16));
            if heap.word(node, 0x126a9) != 0
                && heap.word(node.wrapping_add(8), 0x126ae) == NO
                && heap.word(node.wrapping_add(0xc), 0x126b3) == NO
            {
                return Ok(index);
            }
        }
    }

    let ids = t.wrapping_add(0x18);
    assert_eq!(
        heap.word(ids, 0x126c0),
        0x10039360,
        "ArealMap.dll RVA 0x126cb: unsupported ID array vtable"
    );
    insert_ids_63a0(heap, ids, 0, 1, NO, err, ctx, allocate, delete)?;
    let nodes = t.wrapping_add(4);
    assert_eq!(
        heap.word(nodes, 0x126ce),
        0x10039224,
        "ArealMap.dll RVA 0x126d9: unsupported node array vtable"
    );
    insert_nodes_37e0(heap, nodes, 0, 1, NO, err, ctx, allocate, delete)?;
    Ok(heap.word(t.wrapping_add(8), 0x126dc).wrapping_sub(1))
}

/// ArealMap.dll RVA 0x24e50, insert an identifier starting at a node.
#[allow(clippy::too_many_arguments)]
pub fn insert_24e50<C>(
    heap: &mut Heap,
    t: u32,
    id: u32,
    mut index: u32,
    err: u32,
    ctx: &mut C,
    allocate: &mut impl FnMut(&mut C, &mut Heap, u32, u32) -> u32,
    delete: &mut impl FnMut(&mut C, &mut Heap, u32, u32) -> u32,
) -> Result<u32, [u32; 6]> {
    let left = loop {
        let nodes = heap.word(t.wrapping_add(0x10), 0x24e5d);
        let node = nodes.wrapping_add(index.wrapping_mul(16));
        if heap.word(node, 0x24e67) != 0
            && heap.word(node.wrapping_add(8), 0x24e6c) == NO
            && heap.word(node.wrapping_add(0xc), 0x24e71) == NO
        {
            let ids = heap.word(t.wrapping_add(0x24), 0x24eab);
            heap.set_word(ids.wrapping_add(index.wrapping_mul(4)), id, 0x24eb2);
            heap.set_word(node, 0, 0x24eb5);
            return Ok(index);
        }

        let ids = heap.word(t.wrapping_add(0x24), 0x24e7a);
        assert_eq!(
            heap.word(t, 0x24e7d),
            0x100393d0,
            "ArealMap.dll RVA 0x24e86: unsupported tree vtable"
        );
        let cmp = compare_7940(
            heap.word(ids.wrapping_add(index.wrapping_mul(4)), 0x7948),
            id,
        );
        let son = if cmp == 1 {
            heap.word(node.wrapping_add(8), 0x24e8d)
        } else {
            heap.word(node.wrapping_add(0xc), 0x24e98)
        };
        if son == NO {
            break cmp == 1;
        }
        index = son;
    };

    // The two branches have their own inlined search and array insertions.
    let (search, grow_ids, grow_nodes, reload_count, reload_data, stores) = if left {
        (
            [0x24ec2, 0x24ece, 0x24ed4, 0x24ed9, 0x24ede],
            [0x24eeb, 0x24ef6],
            [0x24ef9, 0x24f04],
            0x24f07,
            [0x24f0f, 0x24f12],
            [0x24f1e, 0x24f23, 0x24f26, 0x24f2f, 0x24f32, 0x24f35],
        )
    } else {
        (
            [0x24f3e, 0x24f4a, 0x24f50, 0x24f55, 0x24f5a],
            [0x24f67, 0x24f72],
            [0x24f75, 0x24f80],
            0x24f83,
            [0x24f8b, 0x24f8e],
            [0x24f9a, 0x24f9f, 0x24fa2, 0x24fab, 0x24fae, 0x24fb1],
        )
    };

    let [read_count, read_nodes, inactive, read_left, read_right] = search;
    let count = heap.word(t.wrapping_add(8), read_count);
    let free = if (count as i32) > 1 {
        let nodes = heap.word(t.wrapping_add(0x10), read_nodes);
        (1..count).find(|index| {
            let node = nodes.wrapping_add(index.wrapping_mul(16));
            heap.word(node, inactive) != 0
                && heap.word(node.wrapping_add(8), read_left) == NO
                && heap.word(node.wrapping_add(0xc), read_right) == NO
        })
    } else {
        None
    };

    let free = if let Some(free) = free {
        free
    } else {
        let [read_vtable, call] = grow_ids;
        let ids = t.wrapping_add(0x18);
        assert_eq!(
            heap.word(ids, read_vtable),
            0x10039360,
            "ArealMap.dll RVA {call:#x}: unsupported ID array vtable"
        );
        insert_ids_63a0(heap, ids, 0, 1, NO, err, ctx, allocate, delete)?;
        let [read_vtable, call] = grow_nodes;
        let nodes = t.wrapping_add(4);
        assert_eq!(
            heap.word(nodes, read_vtable),
            0x10039224,
            "ArealMap.dll RVA {call:#x}: unsupported node array vtable"
        );
        insert_nodes_37e0(heap, nodes, 0, 1, NO, err, ctx, allocate, delete)?;
        heap.word(t.wrapping_add(8), reload_count).wrapping_sub(1)
    };

    let nodes = heap.word(t.wrapping_add(0x10), reload_data[0]);
    let ids = heap.word(t.wrapping_add(0x24), reload_data[1]);
    let node = nodes.wrapping_add(free.wrapping_mul(16));
    let parent = nodes.wrapping_add(index.wrapping_mul(16));
    let [store_id, store_parent, store_active, store_left, store_right, link] = stores;
    heap.set_word(ids.wrapping_add(free.wrapping_mul(4)), id, store_id);
    heap.set_word(node.wrapping_add(4), index, store_parent);
    heap.set_word(node, 0, store_active);
    heap.set_word(node.wrapping_add(8), NO, store_left);
    heap.set_word(node.wrapping_add(0xc), NO, store_right);
    heap.set_word(parent.wrapping_add(if left { 8 } else { 0xc }), free, link);
    Ok(free)
}

/// ArealMap.dll RVA 0x25860, unlink a child and remove empty inactive ancestors.
pub fn unlink_25860(heap: &mut Heap, t: u32, parent: u32, child: u32) -> u32 {
    let nodes = heap.word(t.wrapping_add(0x10), 0x25864);
    let node = nodes.wrapping_add(parent.wrapping_mul(16));
    let left = node.wrapping_add(8);
    let right = node.wrapping_add(0xc);
    if heap.word(left, 0x25877) == child {
        heap.set_word(left, NO, 0x2587c);
    }
    if heap.word(right, 0x2587f) == child {
        heap.set_word(right, NO, 0x25884);
    }
    if heap.word(node, 0x25887) != 0
        && heap.word(left, 0x2588c) == NO
        && heap.word(right, 0x25891) == NO
    {
        let parent_slot = node.wrapping_add(4);
        let ancestor = heap.word(parent_slot, 0x25896);
        if ancestor == NO {
            return ancestor;
        }
        let eax = unlink_25860(heap, t, ancestor, parent);
        heap.set_word(parent_slot, NO, 0x258a4);
        return eax;
    }
    child
}
