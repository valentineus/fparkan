//! Behavior's embedded constructor at +0x23e80.

use super::super::{
    copy::{read, write},
    timer::write_word,
};
use crate::ngi32::driver::Heap;

/// Behavior.dll +0x260f0. Both source words are read before either store.
pub fn copy_pair_260f0(heap: &mut Heap, destination: u32, source: u32) -> u32 {
    let first = read(heap, source, 0x260f6);
    let second = read(heap, source.wrapping_add(4), 0x260f8);
    write(heap, destination, first, 0x260fb);
    write(heap, destination.wrapping_add(4), second, 0x260fd);
    destination
}

/// Behavior.dll +0x23e80. The outgoing argument is read from its live slot.
pub fn construct_region_23e80(heap: &mut Heap, this: u32, argument_slot: u32, image: u32) -> u32 {
    let constants = image.wrapping_add(0x66cb4);
    copy_pair_260f0(heap, this.wrapping_add(4), constants);
    let third = read(heap, constants.wrapping_add(8), 0x23e93);
    let fourth = read(heap, constants.wrapping_add(12), 0x23e98);
    let fifth = read(heap, constants.wrapping_add(16), 0x23e9e);
    write(heap, this.wrapping_add(0xc), third, 0x23ea4);
    write(heap, this.wrapping_add(0x10), fourth, 0x23ea7);
    let argument = read(heap, argument_slot, 0x23eaa);
    for (offset, value, site) in [
        (0x14, fifth, 0x23eb0),
        (0x20, 0, 0x23eb3),
        (0x1c, 0, 0x23eb6),
        (0x18, 0, 0x23eb9),
        (0x24, argument, 0x23ebc),
        (0x28, 2, 0x23ec2),
        (0x2c, u32::MAX, 0x23ec9),
        (0x30, 0x3f00_0000, 0x23ecc),
        (0x34, 0, 0x23ed8),
    ] {
        write(heap, this.wrapping_add(offset), value, site);
    }
    write_word(heap, this.wrapping_add(0x3c), 1, 0x23edb);
    write_word(heap, this.wrapping_add(0x3e), 1, 0x23edf);
    write(heap, this.wrapping_add(0x38), 0, 0x23ee8);
    write(heap, this.wrapping_add(0x40), 0, 0x23eeb);
    write_word(heap, this.wrapping_add(0x44), 31, 0x23eee);
    write_word(heap, this.wrapping_add(0x46), 15, 0x23ef4);
    write(heap, this.wrapping_add(0x48), 0, 0x23ef8);
    write_word(heap, this.wrapping_add(0x4c), 15, 0x23efb);
    write_word(heap, this.wrapping_add(0x4e), 0, 0x23eff);
    for (offset, value, site) in [
        (0x54, 0, 0x23f03),
        (0x58, 0, 0x23f06),
        (0x5c, 0, 0x23f09),
        (0x60, 0, 0x23f0c),
        (0x6c, 0, 0x23f0f),
        (0x70, 0, 0x23f12),
        (0x50, u32::MAX, 0x23f15),
        (0x68, u32::MAX, 0x23f18),
        (0, image.wrapping_add(0x5956c), 0x23f1b),
    ] {
        write(heap, this.wrapping_add(offset), value, site);
    }
    this
}
