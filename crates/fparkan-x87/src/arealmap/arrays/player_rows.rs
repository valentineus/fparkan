//! ArealMap's player-row constructor and destructor.

use crate::ngi32::driver::Heap;

mod array;
pub use array::*;

/// ArealMap.dll RVA 0x2c8b0. Initialize a 0x14-byte player row.
pub fn construct_player_row_2c8b0(heap: &mut Heap, this: u32, image: u32) -> u32 {
    heap.set_word(this.wrapping_add(4), 0, 0x2c8b4);
    heap.set_word(this.wrapping_add(8), 0, 0x2c8b7);
    heap.set_word(this.wrapping_add(0xc), 0, 0x2c8ba);
    heap.set_word(this.wrapping_add(0x10), 0x10, 0x2c8bd);
    heap.set_word(this, image.wrapping_add(0x392f4), 0x2c8c4);
    this
}

/// ArealMap.dll RVA 0x58d0. Delete the owned allocation and clear the row.
pub fn destroy_player_row_58d0(
    heap: &mut Heap,
    this: u32,
    image: u32,
    delete: impl FnOnce(&mut Heap, u32, u32) -> u32,
) -> u32 {
    heap.set_word(this, image.wrapping_add(0x392f4), 0x58d3);
    let allocation = heap.word(this.wrapping_add(0xc), 0x58d9);
    let eax = if allocation == 0 {
        0
    } else {
        delete(heap, allocation, 0x58e1)
    };
    heap.set_word(this.wrapping_add(0xc), 0, 0x58e9);
    heap.set_word(this.wrapping_add(8), 0, 0x58f0);
    heap.set_word(this.wrapping_add(4), 0, 0x58f7);
    eax
}

#[cfg(test)]
mod tests;
