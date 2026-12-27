//! The system's two object tables and their entry lookup.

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

#[cfg(test)]
mod tests;
