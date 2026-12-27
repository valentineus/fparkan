//! The nested-area branches of ArealMap.dll RVA 0x23240.

use super::{difference, half, insert_link, store_half, LinkError, SystemAreaLinkHost};
use crate::arealmap::area_record::length::horizontal_length_17660;
use crate::arealmap::arrays::player_rows::PlayerRowCall;
use crate::ngi32::driver::Heap;
use crate::X87Stack;

fn log_parts(
    heap: &mut Heap,
    image: u32,
    open: u32,
    parts: &[(u32, u32, u32)],
    host: &mut impl SystemAreaLinkHost,
) {
    let mut stream = host.link_log(heap, 0x2d360, image.wrapping_add(0x43420), 0, open);
    for &(rva, arg, site) in parts {
        let arg = if rva == 0x2ced0 {
            image.wrapping_add(arg)
        } else {
            arg
        };
        stream = host.link_log(heap, rva, stream, arg, site);
    }
}

// 0x23304 and 0x23883 select the child associated with a neighbor's edge.
fn child_for_edge(heap: &Heap, aux: u32, part: u32) -> Option<u32> {
    let group = heap
        .word(aux.wrapping_add(0x78), 0x23310)
        .wrapping_add(part.wrapping_mul(0x14));
    if heap.word(group.wrapping_add(4), 0x23316) != 1 {
        return None;
    }
    let entries = heap.word(group.wrapping_add(0xc), 0x23357);
    Some(u32::from(half(heap, entries, 0x2335c)))
}

fn record_target(heap: &Heap, records: u32, count: u32, target: u32) -> Option<u32> {
    let mut index = 0u32;
    while (index as i32) < (count as i32) {
        let record = records.wrapping_add(index.wrapping_mul(16));
        let kind = half(heap, record, 0x2336b) & 15;
        if matches!(kind, 1 | 2 | 4 | 5 | 8 | 9 | 10)
            && heap.word(record.wrapping_add(4), 0x233a2) == target
        {
            return Some(if matches!(kind, 2 | 5) {
                u32::from(half(heap, record.wrapping_add(2), 0x234f5))
            } else {
                u32::MAX
            });
        }
        index = index.wrapping_add(1);
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn make_neighbor_record(
    heap: &mut Heap,
    stack: &mut X87Stack,
    source: u32,
    target: u32,
    target_id: u32,
    child: Option<u32>,
    scratch: u32,
    sites: [u32; 6],
) {
    heap.set_word(scratch.wrapping_add(12), 0x6753_c21c, sites[0]);
    heap.set_word(scratch.wrapping_add(8), 0xffff, sites[1]);
    store_half(
        heap,
        scratch.wrapping_add(2),
        child.unwrap_or(0xffff) as u16,
        sites[2],
    );
    store_half(
        heap,
        scratch,
        if child.is_some() { 0xfff2 } else { 0xfff1 },
        sites[3],
    );
    heap.set_word(scratch.wrapping_add(4), target_id, sites[4]);
    let vector = difference(heap, stack, source, target, [sites[5]; 6]);
    horizontal_length_17660(stack, &vector);
    stack.fadd_m32(0x3f80_0000);
    heap.set_word(scratch.wrapping_add(12), stack.fstp_m32(), sites[5]);
}

/// Resolve one primary row's neighbor, including a neighbor with nested areas.
#[allow(clippy::too_many_arguments)]
pub(super) fn primary_neighbor(
    heap: &mut Heap,
    stack: &mut X87Stack,
    row: u32,
    area_index: u32,
    neighbor: u32,
    neighbor_id: u32,
    edge_address: u32,
    edge: u32,
    scratch: u32,
    call: PlayerRowCall,
    host: &mut impl SystemAreaLinkHost,
) -> Result<(), LinkError> {
    let aux = heap.word(neighbor.wrapping_add(0x4c), 0x232fd);
    let child = if aux == 0 {
        None
    } else {
        let part = heap.word(edge_address.wrapping_add(4), 0x23306);
        let Some(child) = child_for_edge(heap, aux, part) else {
            log_parts(
                heap,
                call.image,
                0x2333f,
                &[
                    (0x2ced0, 0x3f730, 0x23346),
                    (0x2cfe0, area_index, 0x2334d),
                    (0x2ced0, 0x3f758, 0x2351e),
                    (0x2cfe0, edge, 0x23525),
                    (0x2ced0, 0x3f760, 0x2352c),
                    (0x2cfe0, neighbor_id, 0x23533),
                ],
                host,
            );
            return Ok(());
        };
        Some(child)
    };
    let count = heap.word(row.wrapping_add(0x54), 0x2335f);
    let records = heap.word(row.wrapping_add(0x5c), 0x23368);
    if let Some(existing) = record_target(heap, records, count, neighbor_id) {
        if existing != child.unwrap_or(u32::MAX) {
            log_parts(
                heap,
                call.image,
                0x23517,
                &[
                    (0x2ced0, 0x3f788, 0x2351e),
                    (0x2cfe0, area_index, 0x23525),
                    (0x2ced0, 0x3f7ac, 0x2352c),
                    (0x2cfe0, neighbor_id, 0x23533),
                ],
                host,
            );
        }
        return Ok(());
    }
    let source = heap.word(row.wrapping_add(4), 0x23476);
    let target = match child {
        Some(index) => heap
            .word(aux.wrapping_add(0x3c), 0x23404)
            .wrapping_add(index.wrapping_mul(0xa0))
            .wrapping_add(4),
        None => heap.word(neighbor.wrapping_add(4), 0x232f1),
    };
    let sites = if child.is_some() {
        [0x233e4, 0x233d6, 0x233fc, 0x233f2, 0x233cc, 0x234c7]
    } else {
        [0x2345c, 0x23467, 0x2346e, 0x23479, 0x23483, 0x234c7]
    };
    make_neighbor_record(
        heap,
        stack,
        source,
        target,
        neighbor_id,
        child,
        scratch,
        sites,
    );
    let array = row.wrapping_add(0x50);
    let (table_read, insert_call) = if child.is_some() {
        (0x23436, 0x2344f)
    } else {
        (0x234b5, 0x234ce)
    };
    if heap.word(array, table_read) != call.image.wrapping_add(0x392a8) {
        return Err(LinkError::Unported(insert_call));
    }
    insert_link(heap, array, scratch, call, host)
}
