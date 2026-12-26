//! ArealMap's system-area links before class 3 registration.

use crate::arealmap::arrays::insert_system_records_49b0;
use crate::arealmap::arrays::player_rows::{PlayerRowCall, PlayerRowMemory};
use crate::ngi32::driver::Heap;
use crate::X87Stack;

use super::length::horizontal_length_17660;

/// External calls made while building a system area's links.
pub trait SystemAreaLinkHost: PlayerRowMemory {
    /// World3D.dll RVA 0x5230, GetQueue.
    fn get_queue_5230(&mut self, heap: &mut Heap, site: u32) -> u32;

    /// World3D.dll RVA 0x7a00, the queue's class-object slot.
    fn class_objects_7a00(
        &mut self,
        heap: &mut Heap,
        queue: u32,
        class: u32,
        count: &mut u32,
        site: u32,
    ) -> u32;
}

/// A native exception or an unported branch of the link builder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkError {
    Exception([u32; 6]),
    Unported(u32),
}

fn half(heap: &Heap, address: u32, site: u32) -> u16 {
    u16::from_le_bytes([
        heap.byte(address, site),
        heap.byte(address.wrapping_add(1), site),
    ])
}

fn store_half(heap: &mut Heap, address: u32, value: u16, site: u32) {
    heap.bytes_mut(address, site)[..2].copy_from_slice(&value.to_le_bytes());
}

// The three FSUBs leave Z, Y, X on the x87 stack. The original then
// stores X, Y, Z as m32 before calling 0x17660.
fn difference(heap: &Heap, stack: &mut X87Stack, a: u32, b: u32, sites: [u32; 6]) -> [u32; 3] {
    for (offset, load, subtract) in [
        (8, sites[0], sites[1]),
        (4, sites[2], sites[3]),
        (0, sites[4], sites[5]),
    ] {
        stack.fld_m32(heap.word(a.wrapping_add(offset), load));
        stack.fsub_m32(heap.word(b.wrapping_add(offset), subtract));
    }
    [stack.fstp_m32(), stack.fstp_m32(), stack.fstp_m32()]
}

fn row_at(rows: u32, index: u32) -> u32 {
    rows.wrapping_add(index.wrapping_mul(0x78))
}

/// ArealMap.dll RVA 0x23240. Build links for one primary system-area row.
///
/// `scratch` names the caller's 16-byte stack local. It is not an operator-new
/// allocation. The caller keeps it mapped for the duration of the call.
#[allow(clippy::too_many_arguments)]
pub fn link_system_area_23240(
    heap: &mut Heap,
    stack: &mut X87Stack,
    system: u32,
    index: u32,
    scratch: u32,
    call: PlayerRowCall,
    host: &mut impl SystemAreaLinkHost,
) -> Result<u32, LinkError> {
    let rows = heap.word(system.wrapping_add(0x30), 0x23249);
    let row = row_at(rows, index);
    let aux = heap.word(row.wrapping_add(0x4c), 0x2326e);
    store_half(heap, row.wrapping_add(0x3a), 0xffff, 0x23271);
    if aux != 0 {
        return Err(LinkError::Unported(0x2372c));
    }
    heap.set_word(row.wrapping_add(0x3c), index, 0x2327f);
    store_half(heap, row.wrapping_add(0x38), 0xfff1, 0x23285);
    let array = row.wrapping_add(0x50);
    let table = heap.word(array, 0x23290);
    heap.set_word(row.wrapping_add(0x40), 0, 0x23292);
    heap.set_word(row.wrapping_add(0x44), 0, 0x23295);
    heap.set_word(row.wrapping_add(0x28), u32::MAX, 0x23298);
    heap.set_word(row.wrapping_add(0x2c), 0, 0x2329f);
    heap.set_word(row.wrapping_add(0x30), 0xbf80_0000, 0x232a2);
    heap.set_word(row.wrapping_add(0x34), 0xbf80_0000, 0x232a5);
    if table != call.image.wrapping_add(0x392a8) {
        return Err(LinkError::Unported(0x232a8));
    }
    heap.set_word(array.wrapping_add(4), 0, 0x2b30);

    let raw = heap.word(row.wrapping_add(4), 0x232ab);
    if heap.word(raw.wrapping_add(0x20), 0x232ae) == 0 {
        return Ok(raw);
    }

    let mut source_index = 0u32;
    while (source_index as i32) < (heap.word(row.wrapping_add(8), 0x232ba) as i32) {
        let links = heap.word(row.wrapping_add(0x10), 0x232cc);
        let neighbor_index = heap.word(links.wrapping_add(source_index.wrapping_mul(8)), 0x232dd);
        if neighbor_index != u32::MAX {
            let neighbor = row_at(rows, neighbor_index);
            let neighbor_raw = heap.word(neighbor.wrapping_add(4), 0x232f1);
            if heap.word(neighbor_raw.wrapping_add(0x20), 0x232f4) != 0 {
                if heap.word(neighbor.wrapping_add(0x4c), 0x232fd) != 0 {
                    return Err(LinkError::Unported(0x23304));
                }
                let mut record_index = 0u32;
                let mut found = false;
                while (record_index as i32) < (heap.word(row.wrapping_add(0x54), 0x2335f) as i32) {
                    let records = heap.word(row.wrapping_add(0x5c), 0x23368);
                    let record = records.wrapping_add(record_index.wrapping_mul(16));
                    let kind = half(heap, record, 0x2336b) & 15;
                    let id = if matches!(kind, 1 | 2 | 4 | 5 | 8 | 9 | 10) {
                        heap.word(record.wrapping_add(4), 0x233a2)
                    } else {
                        u32::MAX
                    };
                    if id == neighbor_index {
                        if matches!(kind, 2 | 5) {
                            return Err(LinkError::Unported(0x234fd));
                        }
                        found = true;
                        break;
                    }
                    record_index = record_index.wrapping_add(1);
                }
                if !found {
                    // The stock branch builds a type-1 record on the stack.
                    heap.set_word(scratch.wrapping_add(12), 0x6753_c21c, 0x2345c);
                    heap.set_word(scratch.wrapping_add(8), 0x0000_ffff, 0x23467);
                    store_half(heap, scratch.wrapping_add(2), 0xffff, 0x2346e);
                    store_half(heap, scratch, 0xfff1, 0x23479);
                    heap.set_word(scratch.wrapping_add(4), neighbor_index, 0x23483);
                    let current_raw = heap.word(row.wrapping_add(4), 0x23476);
                    let vector = difference(
                        heap,
                        stack,
                        current_raw,
                        neighbor_raw,
                        [0x2348e, 0x23491, 0x23494, 0x23497, 0x2349a, 0x2349c],
                    );
                    horizontal_length_17660(stack, &vector);
                    stack.fadd_m32(0x3f80_0000);
                    let weight = stack.fstp_m32();
                    heap.set_word(scratch.wrapping_add(12), weight, 0x234c7);
                    let table = heap.word(array, 0x234b5);
                    if table != call.image.wrapping_add(0x392a8) {
                        return Err(LinkError::Unported(0x234ce));
                    }
                    insert_system_records_49b0(
                        heap,
                        array,
                        scratch,
                        1,
                        u32::MAX,
                        call,
                        host,
                        &mut |host, heap, bytes, site| host.allocate(heap, bytes, site),
                        &mut |host, heap, address, site| host.delete(heap, address, site),
                    )
                    .map_err(LinkError::Exception)?;
                }
            }
        }
        source_index = source_index.wrapping_add(1);
    }

    let queue = host.get_queue_5230(heap, 0x2354e);
    // The native code dereferences the queue before its virtual call.
    let _table = heap.word(queue, 0x23553);
    let mut count = 0;
    let _objects = host.class_objects_7a00(heap, queue, 3, &mut count, 0x2355d);
    if (count as i32) > 0 {
        return Err(LinkError::Unported(0x23576));
    }
    let length = heap.word(row.wrapping_add(0x54), 0x236fd);
    heap.set_word(row.wrapping_add(0x40), length, 0x23702);
    let result = if (length as i32) > 0 {
        heap.word(row.wrapping_add(0x5c), 0x23719)
    } else {
        0
    };
    heap.set_word(
        row.wrapping_add(0x44),
        result,
        if (length as i32) > 0 {
            0x2371c
        } else {
            0x23709
        },
    );
    Ok(result)
}

#[cfg(test)]
mod tests;
