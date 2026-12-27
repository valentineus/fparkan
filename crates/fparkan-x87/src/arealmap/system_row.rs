//! System's indexed primary-area row lookup.

use crate::ngi32::driver::Heap;
use crate::X87Stack;

fn read_word(heap: &Heap, address: u32, site: u32) -> u32 {
    u32::from_le_bytes(heap.bytes(address, site)[..4].try_into().expect("dword"))
}

/// ArealMap.dll RVA 0x20310. Return the address of the row's pointer field.
/// The calculated row address is never dereferenced by this function.
pub fn system_row_20310(
    heap: &mut Heap,
    stack: &mut X87Stack,
    system: u32,
    index: u32,
    image: u32,
    log: &mut impl FnMut(&mut Heap, &mut X87Stack, u32, u32, u32, u32) -> u32,
) -> u32 {
    let count = read_word(heap, system.wrapping_add(0x28), 0x20314);
    let other_count = read_word(heap, system.wrapping_add(0x3c), 0x20317);
    if count != other_count {
        let stream = log(
            heap,
            stack,
            0x2d360,
            image.wrapping_add(0x43420),
            0,
            0x2032a,
        );
        log(
            heap,
            stack,
            0x2ced0,
            stream,
            image.wrapping_add(0x3e6c0),
            0x20331,
        );
        return 0;
    }
    if index >= count {
        return 0;
    }
    let base = read_word(heap, system.wrapping_add(0x30), 0x20343);
    let offset = index.wrapping_mul(3).wrapping_mul(5).wrapping_mul(8);
    let row = base.wrapping_add(offset);
    if row == 0 {
        0
    } else {
        row.wrapping_add(4)
    }
}

#[cfg(test)]
mod tests;
