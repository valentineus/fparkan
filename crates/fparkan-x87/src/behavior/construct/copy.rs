//! Behavior's fixed-size structure copies.

use crate::ngi32::driver::Heap;

pub(super) fn read(heap: &Heap, address: u32, site: u32) -> u32 {
    u32::from_le_bytes(std::array::from_fn(|i| {
        heap.byte(address.wrapping_add(i as u32), site)
    }))
}

pub(super) fn write(heap: &mut Heap, address: u32, value: u32, site: u32) {
    if let Err(address) = heap.try_store_u32(address, value) {
        panic!("Behavior.dll RVA {site:#x}: write to unmapped address {address:#x}");
    }
}

/// Behavior.dll +0xda70. The last two source words are read before either
/// is written, which matters when the ranges overlap.
pub fn copy_12_da70(heap: &mut Heap, destination: u32, source: u32) -> u32 {
    let first = read(heap, source, 0xda76);
    write(heap, destination, first, 0xda78);
    let second = read(heap, source.wrapping_add(4), 0xda7a);
    let third = read(heap, source.wrapping_add(8), 0xda7d);
    write(heap, destination.wrapping_add(4), second, 0xda80);
    write(heap, destination.wrapping_add(8), third, 0xda83);
    destination
}

/// Behavior.dll +0xda90. Preserve the instruction's read and write order.
pub fn copy_20_da90(heap: &mut Heap, destination: u32, source: u32) -> u32 {
    for (offset, load, store) in [
        (0, 0xda96, 0xda98),
        (4, 0xda9a, 0xda9d),
        (8, 0xdaa0, 0xdaa3),
    ] {
        let value = read(heap, source.wrapping_add(offset), load);
        write(heap, destination.wrapping_add(offset), value, store);
    }
    let fourth = read(heap, source.wrapping_add(12), 0xdaa6);
    let fifth = read(heap, source.wrapping_add(16), 0xdaa9);
    write(heap, destination.wrapping_add(12), fourth, 0xdaac);
    write(heap, destination.wrapping_add(16), fifth, 0xdaaf);
    destination
}
