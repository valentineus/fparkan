//! Nested current-area branch of ArealMap.dll RVA 0x23240.

use super::{difference, half, insert_link, store_half, LinkError, SystemAreaLinkHost};
use crate::arealmap::area_record::length::horizontal_length_17660;
use crate::arealmap::arrays::player_rows::{throw, PlayerRowCall};
use crate::arealmap::system_position::system_reference_24110;
use crate::ngi32::driver::Heap;
use crate::X87Stack;

mod geometry;

fn log_line(
    heap: &mut Heap,
    image: u32,
    open: u32,
    parts: &[(u32, u32, u32)],
    host: &mut impl SystemAreaLinkHost,
) -> u32 {
    let mut stream = host.link_log(heap, 0x2d360, image.wrapping_add(0x43420), 0, open);
    for &(rva, arg, site) in parts {
        let arg = if rva == 0x2ced0 {
            image.wrapping_add(arg)
        } else {
            arg
        };
        stream = host.link_log(heap, rva, stream, arg, site);
    }
    stream
}

fn clear_records(
    heap: &mut Heap,
    group: u32,
    site: u32,
    call: PlayerRowCall,
    host: &mut impl SystemAreaLinkHost,
) -> Result<(), LinkError> {
    if heap.word(group, site) != call.image.wrapping_add(0x392a8) {
        return Err(LinkError::Unported(site));
    }
    heap.set_word(group, call.image.wrapping_add(0x392a8), 0x4283);
    let data = heap.word(group.wrapping_add(0xc), 0x4289);
    if data != 0 {
        host.delete(heap, data, 0x2e1ce);
    }
    for (offset, at) in [(0xc, 0x4289), (8, 0x4299), (4, 0x42a0)] {
        heap.set_word(group.wrapping_add(offset), 0, at);
    }
    Ok(())
}

// The pair array's virtual resize is 0x4610. It discards the old storage.
fn resize_pairs(
    heap: &mut Heap,
    group: u32,
    size: u32,
    call: PlayerRowCall,
    host: &mut impl SystemAreaLinkHost,
) -> Result<(), LinkError> {
    if heap.word(group, 0x237f7) != call.image.wrapping_add(0x39290) {
        return Err(LinkError::Unported(0x237f7));
    }
    let old = heap.word(group.wrapping_add(0xc), 0x461a);
    if old != 0 {
        host.delete(heap, old, 0x2e1ce);
    }
    heap.set_word(group.wrapping_add(0xc), 0, 0x4631);
    let capacity = heap
        .word(group.wrapping_add(0x10), 0x4638)
        .wrapping_add(size);
    heap.set_word(group.wrapping_add(8), 0, 0x463b);
    heap.set_word(group.wrapping_add(4), 0, 0x4642);
    if heap.word(group.wrapping_add(0xc), 0x4649) != 0 {
        return Err(LinkError::Exception(throw(heap, call, 9, 0x3d27c)));
    }
    if (capacity as i32) > 0 {
        let data = host.allocate(heap, capacity.wrapping_mul(8), 0x2e244);
        heap.set_word(group.wrapping_add(0xc), data, 0x4685);
        if data == 0 {
            return Err(LinkError::Exception(throw(heap, call, 8, 0x3d264)));
        }
    }
    heap.set_word(group.wrapping_add(4), size, 0x46ae);
    let capacity = heap
        .word(group.wrapping_add(0x10), 0x46ab)
        .wrapping_add(size);
    heap.set_word(group.wrapping_add(8), capacity, 0x46b3);
    Ok(())
}

fn init_child(
    heap: &mut Heap,
    child: u32,
    child_index: u32,
    area_index: u32,
    call: PlayerRowCall,
    host: &mut impl SystemAreaLinkHost,
) -> Result<(), LinkError> {
    store_half(heap, child.wrapping_add(0x40), 0xfff2, 0x237c0);
    store_half(heap, child.wrapping_add(0x42), child_index as u16, 0x237c6);
    for (offset, value, site) in [
        (0x44, area_index, 0x237ca),
        (0x48, 0, 0x237d4),
        (0x4c, 0, 0x237d7),
        (0x30, u32::MAX, 0x237da),
        (0x34, 0, 0x237e1),
        (0x38, 0xbf80_0000, 0x237e4),
        (0x3c, 0xbf80_0000, 0x237e7),
    ] {
        heap.set_word(child.wrapping_add(offset), value, site);
    }
    clear_records(heap, child.wrapping_add(0x8c), 0x237ea, call, host)?;
    let size = heap.word(child.wrapping_add(0x68), 0x237ed);
    resize_pairs(heap, child.wrapping_add(0x78), size, call, host)
}

fn existing_link(heap: &Heap, child: u32, area: u32, nested: Option<u32>) -> bool {
    let count = heap.word(child.wrapping_add(0x90), 0x23b38);
    if (count as i32) <= 0 {
        return false;
    }
    let records = heap.word(child.wrapping_add(0x98), 0x23b48);
    let mut index = 0_u32;
    while (index as i32) < (count as i32) {
        let record = records.wrapping_add(index.wrapping_mul(16));
        let kind = half(heap, record, 0x23b59) & 15;
        let target = if matches!(kind, 1 | 2 | 4 | 5 | 8 | 9 | 10) {
            heap.word(record.wrapping_add(4), 0x23b8f)
        } else {
            u32::MAX
        };
        if target == area {
            let other = if matches!(kind, 2 | 5) {
                u32::from(half(heap, record.wrapping_add(2), 0x23bb2))
            } else {
                u32::MAX
            };
            if nested.is_none() || nested == Some(other) {
                return true;
            }
        }
        index = index.wrapping_add(1);
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn add_neighbor_link(
    heap: &mut Heap,
    stack: &mut X87Stack,
    child: u32,
    target: u32,
    area: u32,
    nested: Option<u32>,
    scratch: u32,
    call: PlayerRowCall,
    host: &mut impl SystemAreaLinkHost,
) -> Result<(), LinkError> {
    if existing_link(heap, child, area, nested) {
        return Ok(());
    }
    heap.set_word(scratch.wrapping_add(12), 0x6753_c21c, 0x23bfb);
    heap.set_word(scratch.wrapping_add(8), 0xffff, 0x23bf0);
    store_half(
        heap,
        scratch.wrapping_add(2),
        nested.unwrap_or(u32::MAX) as u16,
        0x23bd7,
    );
    store_half(
        heap,
        scratch,
        if nested.is_some() { 0xfff2 } else { 0xfff1 },
        0x23c03,
    );
    heap.set_word(scratch.wrapping_add(4), area, 0x23be9);
    let vector = difference(
        heap,
        stack,
        child.wrapping_add(4),
        target,
        [0x23be2, 0x23c0a, 0x23c0e, 0x23c11, 0x23c20, 0x23c23],
    );
    horizontal_length_17660(stack, &vector);
    stack.fadd_m32(0x3f80_0000);
    heap.set_word(scratch.wrapping_add(12), stack.fstp_m32(), 0x23c49);
    let group = child.wrapping_add(0x8c);
    if heap.word(group, 0x23c4d) != call.image.wrapping_add(0x392a8) {
        return Err(LinkError::Unported(0x23c5e));
    }
    insert_link(heap, group, scratch, call, host)
}

#[allow(clippy::too_many_arguments)]
fn find_neighbor(
    heap: &mut Heap,
    stack: &mut X87Stack,
    system: u32,
    row: u32,
    child: u32,
    edge: u32,
    scratch: u32,
    call: PlayerRowCall,
    host: &mut impl SystemAreaLinkHost,
) -> Result<(), LinkError> {
    let pair = heap
        .word(child.wrapping_add(0x84), 0x23815)
        .wrapping_add(edge.wrapping_mul(8));
    store_half(heap, pair, 0xffff, 0x2381b);
    store_half(heap, pair.wrapping_add(2), 0xffff, 0x23821);
    heap.set_word(pair.wrapping_add(4), u32::MAX, 0x23828);
    let neighbors = heap.word(child.wrapping_add(0x70), 0x23830);
    let area = heap.word(neighbors.wrapping_add(edge.wrapping_mul(4)), 0x2383a);
    if area == u32::MAX {
        return Ok(());
    }
    let links = heap.word(row.wrapping_add(0x10), 0x2384d);
    let side = heap.word(
        links.wrapping_add(area.wrapping_mul(8)).wrapping_add(4),
        0x23850,
    );
    let area = heap.word(links.wrapping_add(area.wrapping_mul(8)), 0x23857);
    if area == u32::MAX || side == u32::MAX {
        return Ok(());
    }
    let rows = heap.word(system.wrapping_add(0x30), 0x23876);
    let neighbor = rows.wrapping_add(area.wrapping_mul(0x78));
    let raw = heap.word(neighbor.wrapping_add(4), 0x2387c);
    if heap.word(raw.wrapping_add(0x20), 0x23883) == 0 {
        return Ok(());
    }
    let owner = heap.word(neighbor.wrapping_add(0x4c), 0x2388e);
    if owner == 0 {
        store_half(heap, pair, area as u16, 0x2389d);
        store_half(heap, pair.wrapping_add(2), 0xffff, 0x238a0);
        heap.set_word(pair.wrapping_add(4), side, 0x238a6);
        return add_neighbor_link(heap, stack, child, raw, area, None, scratch, call, host);
    }
    let groups = heap.word(owner.wrapping_add(0x78), 0x239ce);
    let group = groups.wrapping_add(side.wrapping_mul(0x14));
    let mut candidate = 0u32;
    while (candidate as i32) < (heap.word(group.wrapping_add(4), 0x239e4) as i32) {
        let choices = heap.word(group.wrapping_add(0xc), 0x239ef);
        let choice = heap.word(choices.wrapping_add(candidate.wrapping_mul(4)), 0x239fc);
        let target_index = choice & 0xffff;
        let target_edge = choice >> 16;
        let targets = heap.word(owner.wrapping_add(0x3c), 0x239f2);
        let target = targets.wrapping_add(target_index.wrapping_mul(0xa0));
        if geometry::matching_edges(heap, stack, child, edge, target, target_edge) {
            store_half(heap, pair, area as u16, 0x23b29);
            store_half(heap, pair.wrapping_add(2), target_index as u16, 0x23b31);
            heap.set_word(pair.wrapping_add(4), target_edge, 0x23b35);
            return add_neighbor_link(
                heap,
                stack,
                child,
                target.wrapping_add(4),
                area,
                Some(target_index),
                scratch,
                call,
                host,
            );
        }
        candidate = candidate.wrapping_add(1);
    }
    Ok(())
}

fn link_objects(
    heap: &mut Heap,
    stack: &mut X87Stack,
    system: u32,
    child: u32,
    area_index: u32,
    child_index: u32,
    scratch: u32,
    call: PlayerRowCall,
    host: &mut impl SystemAreaLinkHost,
) -> Result<(), LinkError> {
    let queue = host.get_queue_5230(heap, 0x23c80);
    let _table = heap.word(queue, 0x23c85);
    let mut count = 0;
    let objects = host.class_objects_7a00(heap, queue, 3, &mut count, 0x23c8f);
    let mut object_index = 0u32;
    while (object_index as i32) < (count as i32) {
        let object = host.class_object_at(heap, objects, object_index, 0x23cac);
        if object != 0 {
            let mut items = 0;
            if host.link_query(heap, object, 0x303, &mut items, 0x23cc5) != 0 {
                let mut identity = 0;
                if host.link_query(heap, object, 0x10, &mut identity, 0x23cdd) != 0 {
                    let id = host.link_id(heap, identity, 0x23cee);
                    if id != u32::MAX {
                        let count = host.link_count(heap, items, 0x23d03);
                        let mut item_index = 0u32;
                        while (item_index as i32) < (count as i32) {
                            let slot = host.link_item(heap, items, item_index, 0x23d1c);
                            let item = heap.word(slot, 0x23d1f);
                            let mut position = [0; 4];
                            host.link_position(heap, stack, items, item, &mut position, 0x23d2f);
                            let reference = system_reference_24110(
                                heap,
                                stack,
                                system,
                                [position[0], position[1]],
                                call.image,
                                host,
                            );
                            if reference[0] & 15 == 2
                                && reference[1] == area_index
                                && reference[0] >> 16 == child_index & 0xffff
                                && position[3] & 1 != 0
                            {
                                heap.set_word(scratch.wrapping_add(8), 0xffff, 0x23daa);
                                store_half(heap, scratch, 0xfff3, 0x23db5);
                                store_half(
                                    heap,
                                    scratch.wrapping_add(2),
                                    item_index as u16,
                                    0x23dbf,
                                );
                                heap.set_word(scratch.wrapping_add(4), id, 0x23dc7);
                                heap.set_word(scratch.wrapping_add(12), 0x3f80_0000, 0x23dce);
                                let group = child.wrapping_add(0x8c);
                                if heap.word(group, 0x23d92) != call.image.wrapping_add(0x392a8) {
                                    return Err(LinkError::Unported(0x23dd9));
                                }
                                insert_link(heap, group, scratch, call, host)?;
                                log_line(
                                    heap,
                                    call.image,
                                    0x23e07,
                                    &[
                                        (0x2ced0, 0x3f834, 0x23e0e),
                                        (0x2d0f0, area_index, 0x23e15),
                                        (0x2ced0, 0x3f846, 0x23e1c),
                                        (0x2cfe0, child_index, 0x23e23),
                                        (0x2ced0, 0x3f848, 0x23e2a),
                                        (0x2d0f0, id, 0x23e31),
                                        (0x2ced0, 0x3f84e, 0x23e38),
                                        (0x2cfe0, item_index, 0x23e3f),
                                        (0x2ced0, 0x3f850, 0x23e46),
                                    ],
                                    host,
                                );
                            }
                            item_index = item_index.wrapping_add(1);
                        }
                    }
                }
            }
        }
        object_index = object_index.wrapping_add(1);
    }
    Ok(())
}

/// 0x2372c–0x24109. Build links and recompute centers of the nested areas.
#[allow(clippy::too_many_arguments)]
pub(super) fn build(
    heap: &mut Heap,
    stack: &mut X87Stack,
    system: u32,
    row: u32,
    index: u32,
    owner: u32,
    scratch: u32,
    call: PlayerRowCall,
    host: &mut impl SystemAreaLinkHost,
) -> Result<u32, LinkError> {
    store_half(heap, row.wrapping_add(0x38), 0xfff0, 0x23732);
    for (offset, value, site) in [
        (0x3c, u32::MAX, 0x23738),
        (0x28, u32::MAX, 0x2373d),
        (0x40, 0, 0x23745),
        (0x44, 0, 0x23748),
        (0x2c, 0, 0x2374b),
        (0x30, 0xbf80_0000, 0x2374e),
        (0x34, 0xbf80_0000, 0x23751),
    ] {
        heap.set_word(row.wrapping_add(offset), value, site);
    }
    clear_records(heap, row.wrapping_add(0x50), 0x23754, call, host)?;
    let raw = heap.word(row.wrapping_add(4), 0x23757);
    if heap.word(raw.wrapping_add(0x20), 0x2375a) == 0 {
        let result = log_line(
            heap,
            call.image,
            0x2376a,
            &[(0x2ced0, 0x3f800, 0x23771)],
            host,
        );
        return Ok(result);
    }
    let mut child_index = 0u32;
    while (child_index as i32) < (heap.word(owner.wrapping_add(0x34), 0x2378e) as i32) {
        let children = heap.word(owner.wrapping_add(0x3c), 0x237b3);
        let child = children.wrapping_add(child_index.wrapping_mul(0xa0));
        init_child(heap, child, child_index, index, call, host)?;
        let mut count = heap.word(child.wrapping_add(0x68), 0x237fa);
        let mut edge = 0u32;
        while (edge as i32) < (count as i32) {
            find_neighbor(heap, stack, system, row, child, edge, scratch, call, host)?;
            edge = edge.wrapping_add(1);
            count = heap.word(child.wrapping_add(0x68), 0x23c69);
        }
        link_objects(
            heap,
            stack,
            system,
            child,
            index,
            child_index,
            scratch,
            call,
            host,
        )?;
        let length = heap.word(child.wrapping_add(0x90), 0x23e6d);
        heap.set_word(child.wrapping_add(0x48), length, 0x23e75);
        let data = if (length as i32) > 0 {
            heap.word(child.wrapping_add(0x98), 0x23e80)
        } else {
            0
        };
        heap.set_word(child.wrapping_add(0x4c), data, 0x23e8a);
        child_index = child_index.wrapping_add(1);
    }
    let count = heap.word(owner.wrapping_add(0x34), 0x23eb3);
    if (count as i32) > 0 {
        let children = heap.word(owner.wrapping_add(0x3c), 0x23ebe);
        for index in 0..count {
            geometry::update_center(
                heap,
                stack,
                children.wrapping_add(index.wrapping_mul(0xa0)),
                call.image,
            );
        }
    }
    Ok(if (count as i32) > 0 { 0 } else { count })
}
