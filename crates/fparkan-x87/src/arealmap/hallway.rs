//! HallWay interface queries and item access in ArealMap.dll.

use crate::ngi32::driver::Heap;

pub mod position;

/// Secondary and primary HallWay interface tables in the GOG image.
pub const SECONDARY_TABLE: u32 = 0x1003_9420;
pub const PRIMARY_TABLE: u32 = 0x1003_9418;

/// ArealMap.dll 0xab10. The secondary interface delegates to its outer object
/// or queries the primary interface at +4.
pub fn query_ab10(
    heap: &mut Heap,
    interface: u32,
    iid: u32,
    out: &mut u32,
    query: impl FnOnce(&mut Heap, u32, u32, u32, &mut u32) -> u32,
) -> u32 {
    let outer = heap.word(interface.wrapping_add(8), 0xab10);
    if outer != 0 {
        let table = heap.word(outer, 0xab18);
        let method = heap.word(table, 0xab21);
        return query(heap, outer, method, iid, out);
    }
    let primary = interface.wrapping_add(4);
    let table = heap.word(primary, 0xab2b);
    let method = heap.word(table, 0xab32);
    if method == 0x1000_aab0 {
        query_aab0(primary, iid, out)
    } else {
        query(heap, primary, method, iid, out)
    }
}

/// ArealMap.dll 0xaab0. A successful query returns the secondary interface.
pub fn query_aab0(primary: u32, iid: u32, out: &mut u32) -> u32 {
    if iid == 0 || iid == 0x303 {
        *out = primary.wrapping_sub(4);
        1
    } else {
        *out = 0;
        0
    }
}

/// ArealMap.dll 0xb320, HallWay slot +0x18.
pub fn count_b320(heap: &Heap, interface: u32) -> u32 {
    heap.word(interface.wrapping_add(0x48), 0xb324)
}

/// ArealMap.dll 0xb330, HallWay slot +0x1c. Returns an item address.
pub fn item_b330(heap: &Heap, interface: u32, index: u32) -> u32 {
    heap.word(interface.wrapping_add(0x50), 0xb341)
        .wrapping_add(index.wrapping_mul(0x38))
}

/// ArealMap.dll 0xbad0, resolve a provider record for a HallWay reference.
pub fn zone_provider_bad0(heap: &Heap, interface: u32, reference: [u32; 2]) -> u32 {
    let index = reference[0] >> 16;
    match reference[0] & 0xf {
        3 => heap
            .word(interface.wrapping_add(0x50), 0xbb30)
            .wrapping_add(index.wrapping_mul(0x38))
            .wrapping_add(4),
        6 => heap
            .word(interface.wrapping_add(0x28), 0xbb08)
            .wrapping_add(index.wrapping_mul(0x5c))
            .wrapping_add(0x2c),
        _ => 0,
    }
}

/// ArealMap.dll 0xbc60, resolve the writable label for a HallWay reference.
pub fn zone_label_bc60(heap: &Heap, interface: u32, reference: [u32; 2]) -> u32 {
    let index = reference[0] >> 16;
    let row = match reference[0] & 0xf {
        3 => {
            let rows = heap.word(interface.wrapping_add(0x50), 0xbcc0);
            heap.word(rows.wrapping_add(index.wrapping_mul(0x38)), 0xbcc3)
        }
        6 => index,
        _ => return 0,
    };
    heap.word(interface.wrapping_add(0x28), 0xbcce)
        .wrapping_add(row.wrapping_mul(0x5c))
        .wrapping_add(0x50)
}

#[cfg(test)]
mod tests;
