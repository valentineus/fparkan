//! The system's two object tables and their entry lookup.

use super::system_labels::LabelError;
use crate::ngi32::driver::Heap;

// x86 permits an unaligned DWORD, including one crossing a word boundary.
fn read_dword(heap: &Heap, address: u32, site: u32) -> u32 {
    u32::from_le_bytes(std::array::from_fn(|i| {
        heap.byte(address.wrapping_add(i as u32), site)
    }))
}

/// ArealMap.dll RVA 0x2b250. Return the address of the first matching
/// 16-byte entry, or zero. The sign bit selects one of the two tables.
pub fn object_entry_2b250(heap: &Heap, tables: u32, id: u32) -> u32 {
    let high = id & 0x8000_0000 != 0;
    let (mask_offset, table_offset, mask_site, table_site, count_site, entries_site, key_site) =
        if high {
            (0x2c, 0x10, 0x2b264, 0x2b267, 0x2b274, 0x2b27b, 0x2b280)
        } else {
            (0x30, 0x24, 0x2b293, 0x2b296, 0x2b2a3, 0x2b2aa, 0x2b2af)
        };
    let mask = read_dword(heap, tables.wrapping_add(mask_offset), mask_site);
    let base = read_dword(heap, tables.wrapping_add(table_offset), table_site);
    let bucket = base.wrapping_add((mask & id).wrapping_mul(0x14));
    let count = read_dword(heap, bucket.wrapping_add(4), count_site) as i32;
    if count <= 0 {
        return 0;
    }
    let entries = read_dword(heap, bucket.wrapping_add(0xc), entries_site);
    for index in 0..count as u32 {
        let entry = entries.wrapping_add(index.wrapping_shl(4));
        if read_dword(heap, entry, key_site) == id {
            return entry;
        }
    }
    0
}

/// ArealMap.dll RVA 0x21070. Return the entry's second word, or 0xffffffff
/// when the lookup returns a null address.
pub fn system_object_value_21070(heap: &Heap, system: u32, id: u32) -> u32 {
    let entry = object_entry_2b250(heap, system.wrapping_add(0x1cc), id);
    if entry == 0 {
        u32::MAX
    } else {
        read_dword(heap, entry.wrapping_add(4), 0x2108e)
    }
}

/// Calls through the queue and the resulting object's interface table.
pub trait SystemZoneHost {
    fn get_object(
        &mut self,
        heap: &mut Heap,
        queue: u32,
        method: u32,
        id: u32,
        site: u32,
    ) -> Result<u32, LabelError>;

    fn query(
        &mut self,
        heap: &mut Heap,
        object: u32,
        method: u32,
        iid: u32,
        out: &mut u32,
        site: u32,
    ) -> Result<u32, LabelError>;
}

/// ArealMap.dll RVA 0x21020. Resolve the system's object through its queue,
/// then query interface 0x10. The original reuses the first stack argument
/// as the query's output word, initially containing `system`.
pub fn system_zone_21020(
    heap: &mut Heap,
    system: u32,
    id: u32,
    image: u32,
    host: &mut impl SystemZoneHost,
) -> Result<u32, LabelError> {
    let table = read_dword(heap, system, 0x2102b);
    let method = read_dword(heap, table.wrapping_add(0x58), 0x2102d);
    if method != image.wrapping_add(0x21070) {
        return Err(LabelError::Unported(0x2102d));
    }
    let value = system_object_value_21070(heap, system, id);
    if value == 0 || value == u32::MAX {
        return Ok(0);
    }
    let queue = read_dword(heap, system.wrapping_add(0x14), 0x21039);
    let table = read_dword(heap, queue, 0x2103e);
    let method = read_dword(heap, table.wrapping_add(0x2c), 0x21040);
    let object = host.get_object(heap, queue, method, value, 0x21040)?;
    if object == 0 {
        return Ok(0);
    }
    let table = read_dword(heap, object, 0x21047);
    let method = read_dword(heap, table, 0x21055);
    let mut out = system;
    let eax = host.query(heap, object, method, 0x10, &mut out, 0x21055)?;
    Ok(if eax == 0 { 0 } else { out })
}

#[cfg(test)]
mod tests;
