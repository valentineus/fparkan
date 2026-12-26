use crate::ngi32::driver::Heap;

use super::arrays::{insert_ids_63a0, insert_nodes_37e0};
use super::tree::{compare_7940, find_24fc0, insert_24e50, unlink_25860, unused_12690};

const NO: u32 = u32::MAX;

/// ArealMap.dll RVA 0x20c60. Query the system's secondary interface.
pub fn query_system_20c60(heap: &mut Heap, secondary: u32, id: u32, out: u32) -> u32 {
    let (result, value, rva) = match id {
        0 => (1, secondary.wrapping_sub(8), 0x20cc2),
        0x302 => (1, secondary.wrapping_sub(8), 0x20cb6),
        0x305 => {
            if secondary.wrapping_sub(8) != 0 {
                (1, secondary.wrapping_sub(4), 0x20c90)
            } else {
                (1, 0, 0x20ca0)
            }
        }
        _ => (0, 0, 0x20c77),
    };
    heap.bytes_mut(out, rva)[..4].copy_from_slice(&value.to_le_bytes());
    result
}

#[cfg(test)]
mod system_query_tests;

/// ArealMap.dll RVA 0x14580, query interface 0x302 on the queue's system object.
pub fn get_system_14580<C>(
    heap: &mut Heap,
    ctx: &mut C,
    get_queue: &mut impl FnMut(&mut C, &mut Heap) -> u32,
    system: &mut impl FnMut(&mut C, &mut Heap, u32) -> u32,
    query: &mut impl FnMut(&mut C, &mut Heap, u32, u32, &mut u32) -> u32,
) -> u32 {
    let queue = get_queue(ctx, heap);
    if queue == 0 {
        return 0;
    }
    let object = system(ctx, heap, queue);
    if object == 0 {
        return 0;
    }
    let mut out = 0;
    if query(ctx, heap, object, 0x302, &mut out) != 0 {
        out
    } else {
        0
    }
}

/// ArealMap.dll RVA 0x1f660, track additions and removals of scene object IDs.
#[allow(clippy::too_many_arguments)]
pub fn scene_event_1f660<C>(
    heap: &mut Heap,
    area: u32,
    child: u32,
    event: u32,
    err: u32,
    ctx: &mut C,
    allocate: &mut impl FnMut(&mut C, &mut Heap, u32, u32) -> u32,
    delete: &mut impl FnMut(&mut C, &mut Heap, u32, u32) -> u32,
    kind: &mut impl FnMut(&mut C, &mut Heap, u32) -> u32,
    object_id: &mut impl FnMut(&mut C, &mut Heap, u32) -> u32,
    get_queue: &mut impl FnMut(&mut C, &mut Heap) -> u32,
    system: &mut impl FnMut(&mut C, &mut Heap, u32) -> u32,
    query: &mut impl FnMut(&mut C, &mut Heap, u32, u32, &mut u32) -> u32,
    log_call: &mut impl FnMut(&mut C, &mut Heap, u32, u32, u32) -> u32,
    notify: &mut impl FnMut(&mut C, &mut Heap, u32, u32, u32) -> u32,
) -> Result<u32, [u32; 6]> {
    let eax = kind(ctx, heap, child);
    if eax != 0xa {
        return Ok(eax);
    }
    if get_system_14580(heap, ctx, get_queue, system, query) == 0 {
        return Ok(0);
    }
    let id = object_id(ctx, heap, child);
    if event == 0 || event > 3 {
        return Ok(event);
    }
    let tree = area.wrapping_add(0x254);

    if event == 3 {
        let ids = heap.word(tree.wrapping_add(0x24), 0x1f6d5);
        let vtable = heap.word(tree, 0x1f6db);
        let nodes = heap.word(tree.wrapping_add(0x10), 0x1f6e1);
        assert_eq!(
            vtable, 0x100393d0,
            "ArealMap.dll RVA 0x1f6f4: unknown tree vtable"
        );
        let comparison = compare_7940(heap.word(ids, 0x7948), id);
        let index = if heap.word(nodes, 0x1f6f6) == 0 && comparison == 0 {
            0
        } else {
            let son = if comparison == 1 {
                heap.word(nodes.wrapping_add(8), 0x1f708)
            } else {
                heap.word(nodes.wrapping_add(0xc), 0x1f71b)
            };
            if son == NO {
                return Ok(comparison);
            }
            let index = find_24fc0(heap, tree, id, son);
            if index == NO {
                return Ok(index);
            }
            index
        };

        let diagnostic_id = object_id(ctx, heap, child);
        let log = log_call(ctx, heap, 0x2d360, 0x10043420, 0);
        let log = log_call(ctx, heap, 0x2ced0, log, 0x1003edb8);
        let log = log_call(ctx, heap, 0x2d0f0, log, diagnostic_id);
        log_call(ctx, heap, 0x2ced0, log, 0x1003edc0);

        let nodes = heap.word(tree.wrapping_add(0x10), 0x1f770);
        let node = nodes.wrapping_add(index.wrapping_mul(16));
        let left = heap.word(node.wrapping_add(8), 0x1f77d);
        heap.set_word(node, 1, 0x1f780);
        if left == NO && heap.word(node.wrapping_add(0xc), 0x1f78a) == NO {
            let parent = heap.word(node.wrapping_add(4), 0x1f78f);
            if parent != NO {
                unlink_25860(heap, tree, parent, index);
                heap.set_word(node.wrapping_add(4), NO, 0x1f79f);
            }
        }
        return Ok(notify(ctx, heap, 0xb4, area, id));
    }

    let ids = heap.word(tree.wrapping_add(0x24), 0x1f7cc);
    let vtable = heap.word(tree, 0x1f7d2);
    let nodes = heap.word(tree.wrapping_add(0x10), 0x1f7d8);
    assert_eq!(
        vtable, 0x100393d0,
        "ArealMap.dll RVA 0x1f7eb: unknown tree vtable"
    );
    let comparison = compare_7940(heap.word(ids, 0x7948), id);
    if heap.word(nodes, 0x1f7ed) == 0 && comparison == 0 {
        return Ok(0);
    }
    let son = if comparison == 1 {
        heap.word(nodes.wrapping_add(8), 0x1f7fb)
    } else {
        heap.word(nodes.wrapping_add(0xc), 0x1f80a)
    };
    if son != NO {
        let index = find_24fc0(heap, tree, id, son);
        if index != NO {
            return Ok(index);
        }
    }

    let diagnostic_id = object_id(ctx, heap, child);
    let log = log_call(ctx, heap, 0x2d360, 0x10043420, 0);
    let log = log_call(ctx, heap, 0x2ced0, log, 0x1003eda4);
    let log = log_call(ctx, heap, 0x2d0f0, log, diagnostic_id);
    log_call(ctx, heap, 0x2ced0, log, 0x1003edac);

    let nodes = heap.word(tree.wrapping_add(0x10), 0x1f858);
    if heap.word(nodes, 0x1f85e) != 0
        && heap.word(nodes.wrapping_add(8), 0x1f863) == NO
        && heap.word(nodes.wrapping_add(0xc), 0x1f868) == NO
    {
        let ids = heap.word(tree.wrapping_add(0x24), 0x1f86d);
        heap.set_word(ids, id, 0x1f873);
        heap.set_word(nodes, 0, 0x1f875);
        return Ok(notify(ctx, heap, 0xb0, area, id));
    }

    let ids = heap.word(tree.wrapping_add(0x24), 0x1f880);
    let vtable = heap.word(tree, 0x1f883);
    assert_eq!(
        vtable, 0x100393d0,
        "ArealMap.dll RVA 0x1f88c: unknown tree vtable"
    );
    let comparison = compare_7940(heap.word(ids, 0x7948), id);
    if comparison == 1 {
        let son = heap.word(nodes.wrapping_add(8), 0x1f893);
        if son != NO {
            insert_24e50(heap, tree, id, son, err, ctx, allocate, delete)?;
        } else {
            let count = heap.word(tree.wrapping_add(8), 0x1f89a);
            let mut index = 1u32;
            while (index as i32) < count as i32 {
                let nodes = heap.word(tree.wrapping_add(0x10), 0x1f8a3);
                let candidate = nodes.wrapping_add(index.wrapping_mul(16));
                if heap.word(candidate, 0x1f8ad) != 0
                    && heap.word(candidate.wrapping_add(8), 0x1f8b2) == NO
                    && heap.word(candidate.wrapping_add(0xc), 0x1f8b7) == NO
                {
                    break;
                }
                index = index.wrapping_add(1);
            }
            if (index as i32) >= count as i32 {
                let ids = tree.wrapping_add(0x18);
                assert_eq!(
                    heap.word(ids, 0x1f8bf),
                    0x10039360,
                    "ArealMap.dll RVA 0x1f8ca: unknown ID array vtable"
                );
                insert_ids_63a0(heap, ids, 0, 1, NO, err, ctx, allocate, delete)?;
                let nodes = tree.wrapping_add(4);
                assert_eq!(
                    heap.word(nodes, 0x1f8cd),
                    0x10039224,
                    "ArealMap.dll RVA 0x1f8d8: unknown node array vtable"
                );
                insert_nodes_37e0(heap, nodes, 0, 1, NO, err, ctx, allocate, delete)?;
                index = heap.word(tree.wrapping_add(8), 0x1f8db).wrapping_sub(1);
            }
            let nodes = heap.word(tree.wrapping_add(0x10), 0x1f8df);
            let ids = heap.word(tree.wrapping_add(0x24), 0x1f8e2);
            let node = nodes.wrapping_add(index.wrapping_mul(16));
            heap.set_word(ids.wrapping_add(index.wrapping_mul(4)), id, 0x1f8ef);
            heap.set_word(node, 0, 0x1f8f2);
            heap.set_word(node.wrapping_add(4), 0, 0x1f8f8);
            heap.set_word(node.wrapping_add(8), NO, 0x1f8ff);
            heap.set_word(node.wrapping_add(0xc), NO, 0x1f902);
            heap.set_word(nodes.wrapping_add(8), index, 0x1f905);
        }
    } else {
        let son = heap.word(nodes.wrapping_add(0xc), 0x1f911);
        if son != NO {
            insert_24e50(heap, tree, id, son, err, ctx, allocate, delete)?;
        } else {
            let index = unused_12690(heap, tree, err, ctx, allocate, delete)?;
            let nodes = heap.word(tree.wrapping_add(0x10), 0x1f91f);
            let ids = heap.word(tree.wrapping_add(0x24), 0x1f922);
            let node = nodes.wrapping_add(index.wrapping_mul(16));
            heap.set_word(ids.wrapping_add(index.wrapping_mul(4)), id, 0x1f92f);
            heap.set_word(node, 0, 0x1f932);
            heap.set_word(node.wrapping_add(4), 0, 0x1f938);
            heap.set_word(node.wrapping_add(8), NO, 0x1f93f);
            heap.set_word(node.wrapping_add(0xc), NO, 0x1f942);
            heap.set_word(nodes.wrapping_add(0xc), index, 0x1f945);
        }
    }
    Ok(notify(ctx, heap, 0xb0, area, id))
}
