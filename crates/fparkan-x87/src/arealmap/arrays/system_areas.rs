//! ArealMap's primary and secondary system-area rows.

use super::player_rows::PlayerRowMemory;
use crate::ngi32::driver::Heap;
use fparkan_binary::crt::eh_vector_destructor_iterator;

/// The native operator delete and the optional owned object's virtual release.
pub trait SystemAreaMemory: PlayerRowMemory {
    fn release_aux(
        &mut self,
        heap: &mut Heap,
        address: u32,
        vtable: u32,
        flags: u32,
        rva: u32,
    ) -> u32;
}

/// ArealMap.dll RVA 0x29900. Initialize a 0x78-byte primary row.
pub fn construct_system_area_29900(heap: &mut Heap, this: u32, image: u32) -> u32 {
    for (offset, value, rva) in [
        (0x04, 0, 0x29907),
        (0x08, 0, 0x2990a),
        (0x0c, 0, 0x2990d),
        (0x10, 0, 0x29910),
        (0x24, u32::MAX, 0x29913),
    ] {
        heap.set_word(this.wrapping_add(offset), value, rva);
    }
    heap.bytes_mut(this.wrapping_add(0x38), 0x29916)[..2].copy_from_slice(&0xfff0u16.to_le_bytes());
    heap.bytes_mut(this.wrapping_add(0x3a), 0x2991c)[..2].copy_from_slice(&0xffffu16.to_le_bytes());
    for (offset, value, rva) in [
        (0x3c, u32::MAX, 0x29922),
        (0x40, 0, 0x29925),
        (0x44, 0, 0x29928),
        (0x48, 0, 0x2992b),
        (0x4c, 0, 0x29933),
        (0x54, 0, 0x29936),
        (0x58, 0, 0x29939),
        (0x5c, 0, 0x2993c),
        (0x60, 16, 0x2993f),
        (0x50, image.wrapping_add(0x392a8), 0x29942),
        (0x68, 0, 0x29949),
        (0x6c, 0, 0x2994c),
        (0x70, 0, 0x2994f),
        (0x74, 16, 0x29952),
        (0x64, image.wrapping_add(0x39340), 0x29955),
        (0, image.wrapping_add(0x39358), 0x2995c),
    ] {
        heap.set_word(this.wrapping_add(offset), value, rva);
    }
    this
}

/// ArealMap.dll RVA 0x29eb0. Initialize a 0x2c-byte secondary row.
pub fn construct_system_area_29eb0(heap: &mut Heap, this: u32, image: u32) -> u32 {
    for (offset, value, rva) in [
        (0x08, 0, 0x29eb9),
        (0x0c, 0, 0x29ebc),
        (0x10, 0, 0x29ebf),
        (0x14, 16, 0x29ec2),
        (0x04, image.wrapping_add(0x39360), 0x29ec9),
        (0x1c, 0, 0x29ecc),
        (0x20, 0, 0x29ecf),
        (0x24, 0, 0x29ed2),
        (0x28, 16, 0x29ed5),
        (0x18, image.wrapping_add(0x39360), 0x29edc),
        (0, image.wrapping_add(0x39378), 0x29edf),
    ] {
        heap.set_word(this.wrapping_add(offset), value, rva);
    }
    this
}

fn clear_group(heap: &mut Heap, group: u32, table: u32, expected: u32, rva: u32) {
    assert_eq!(
        table, expected,
        "ArealMap.dll RVA {rva:#x}: unsupported array vtable"
    );
    // ArealMap.dll RVA 0x2b30, slot +4 of the array table.
    heap.set_word(group.wrapping_add(4), 0, 0x2b30);
}

/// ArealMap.dll RVA 0x7590. Release the optional auxiliary and clear both arrays.
pub fn clear_system_area_7590(
    heap: &mut Heap,
    this: u32,
    image: u32,
    memory: &mut impl SystemAreaMemory,
) -> u32 {
    let aux = heap.word(this.wrapping_add(0x4c), 0x7593);
    if aux != 0 {
        let table = heap.word(aux, 0x759a);
        memory.release_aux(heap, aux, table, 1, 0x759e);
    }
    let second = heap.word(this.wrapping_add(0x64), 0x75a0);
    heap.set_word(this.wrapping_add(0x4c), 0, 0x75a6);
    heap.set_word(this.wrapping_add(0x48), 0, 0x75ad);
    clear_group(
        heap,
        this.wrapping_add(0x64),
        second,
        image.wrapping_add(0x39340),
        0x75b4,
    );
    let first = heap.word(this.wrapping_add(0x50), 0x75b7);
    clear_group(
        heap,
        this.wrapping_add(0x50),
        first,
        image.wrapping_add(0x392a8),
        0x75be,
    );
    first
}

/// ArealMap.dll RVA 0x6260. Destroy a primary row and its two owned buffers.
pub fn destroy_system_area_6260(
    heap: &mut Heap,
    this: u32,
    image: u32,
    memory: &mut impl SystemAreaMemory,
) -> u32 {
    heap.set_word(this, image.wrapping_add(0x39358), 0x627e);
    clear_system_area_7590(heap, this, image, memory);
    heap.set_word(this.wrapping_add(0x64), image.wrapping_add(0x39340), 0x6291);
    let second = heap.word(this.wrapping_add(0x70), 0x6298);
    if second != 0 {
        memory.delete(heap, second, 0x62a6);
    }
    for (offset, rva) in [(0x70, 0x62ae), (0x6c, 0x62b1), (0x68, 0x62b4)] {
        heap.set_word(this.wrapping_add(offset), 0, rva);
    }
    heap.set_word(this.wrapping_add(0x50), image.wrapping_add(0x392a8), 0x62b7);
    let first = heap.word(this.wrapping_add(0x5c), 0x62be);
    let eax = if first == 0 {
        0
    } else {
        memory.delete(heap, first, 0x62ce)
    };
    for (offset, rva) in [(0x5c, 0x62da), (0x58, 0x62dd), (0x54, 0x62e0)] {
        heap.set_word(this.wrapping_add(offset), 0, rva);
    }
    eax
}

/// ArealMap.dll RVA 0x65d0. Destroy the secondary row's two owned buffers.
pub fn destroy_system_area_65d0(
    heap: &mut Heap,
    this: u32,
    image: u32,
    memory: &mut impl SystemAreaMemory,
) -> u32 {
    heap.set_word(this, image.wrapping_add(0x39378), 0x65ee);
    heap.set_word(this.wrapping_add(0x18), image.wrapping_add(0x39360), 0x65f4);
    let second = heap.word(this.wrapping_add(0x24), 0x65fb);
    if second != 0 {
        memory.delete(heap, second, 0x6609);
    }
    for (offset, rva) in [(0x24, 0x6611), (0x20, 0x6614), (0x1c, 0x6617)] {
        heap.set_word(this.wrapping_add(offset), 0, rva);
    }
    heap.set_word(this.wrapping_add(4), image.wrapping_add(0x39360), 0x661a);
    let first = heap.word(this.wrapping_add(0x10), 0x6621);
    let eax = if first == 0 {
        0
    } else {
        memory.delete(heap, first, 0x6631)
    };
    for (offset, rva) in [(0x10, 0x663d), (0x0c, 0x6640), (0x08, 0x6643)] {
        heap.set_word(this.wrapping_add(offset), 0, rva);
    }
    eax
}

/// ArealMap.dll RVA 0x6200. Delete one primary row or a cookie-prefixed vector.
pub fn delete_system_areas_6200(
    heap: &mut Heap,
    this: u32,
    flags: u32,
    image: u32,
    memory: &mut impl SystemAreaMemory,
) -> u32 {
    if flags & 2 != 0 {
        let base = this.wrapping_sub(4);
        let count = heap.word(base, 0x620d);
        eh_vector_destructor_iterator(this, 0x78, count, heap, |heap, row| {
            destroy_system_area_6260(heap, row, image, memory);
        });
        if flags & 1 != 0 {
            memory.delete(heap, base, 0x6228);
        }
        base
    } else {
        destroy_system_area_6260(heap, this, image, memory);
        if flags & 1 != 0 {
            memory.delete(heap, this, 0x6245);
        }
        this
    }
}

/// ArealMap.dll RVA 0x6570. Delete one secondary row or a cookie-prefixed vector.
pub fn delete_system_areas_6570(
    heap: &mut Heap,
    this: u32,
    flags: u32,
    image: u32,
    memory: &mut impl SystemAreaMemory,
) -> u32 {
    if flags & 2 != 0 {
        let base = this.wrapping_sub(4);
        let count = heap.word(base, 0x657d);
        eh_vector_destructor_iterator(this, 0x2c, count, heap, |heap, row| {
            destroy_system_area_65d0(heap, row, image, memory);
        });
        if flags & 1 != 0 {
            memory.delete(heap, base, 0x6598);
        }
        base
    } else {
        destroy_system_area_65d0(heap, this, image, memory);
        if flags & 1 != 0 {
            memory.delete(heap, this, 0x65b5);
        }
        this
    }
}

#[cfg(test)]
mod tests;
