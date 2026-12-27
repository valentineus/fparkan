//! Control.dll collision manager release and deleting destructor.

use crate::ngi32::driver::Heap;

#[cfg(test)]
mod tests;

/// Control.dll +0x1cdf0. Release the primary interface through its +0x20 slot.
pub fn release_1cdf0(
    heap: &mut Heap,
    this: u32,
    release: impl FnOnce(&mut Heap, u32, u32, u32, u32),
) -> u32 {
    if this != 0 {
        let table = heap.word(this, 0x1cdf4);
        release(heap, this, table, 1, 0x1cdf8);
    }
    0
}

/// Control.dll +0x1d5d0. Destroy the two owned allocations in native order.
pub fn destroy_1d5d0(
    heap: &mut Heap,
    this: u32,
    flags: u32,
    image: u32,
    mut delete: impl FnMut(&mut Heap, u32, u32),
) -> u32 {
    heap.set_word(this, image.wrapping_add(0x3c178), 0x1d5d3);
    heap.set_word(this.wrapping_add(4), image.wrapping_add(0x3c170), 0x1d5d9);
    let second = heap.word(this.wrapping_add(0x30), 0x1d5e0);
    heap.set_word(
        this.wrapping_add(0x2c),
        image.wrapping_add(0x3c19c),
        0x1d5e3,
    );
    if second != 0 {
        delete(heap, second, 0x1d5ef);
    }
    let first = heap.word(this.wrapping_add(0x20), 0x1d5f7);
    heap.set_word(
        this.wrapping_add(0x1c),
        image.wrapping_add(0x3c1a0),
        0x1d5fa,
    );
    if first != 0 {
        delete(heap, first, 0x1d606);
    }
    if flags & 1 != 0 {
        delete(heap, this, 0x1d616);
    }
    this
}
