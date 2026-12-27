//! Behavior's embedded constructor at +0x1f290.

use super::super::copy::{copy_12_da70, read, write};
use crate::ngi32::driver::Heap;

/// Behavior.dll +0x1f290. The argument is read from its live stack slot
/// after the constant copies, as in the original constructor.
pub fn construct_embedded_1f290(heap: &mut Heap, this: u32, argument_slot: u32, image: u32) -> u32 {
    let constants = image.wrapping_add(0x66c48);
    copy_12_da70(heap, this.wrapping_add(4), constants);
    let fourth = read(heap, constants.wrapping_add(12), 0x1f2a3);
    let fifth = read(heap, constants.wrapping_add(16), 0x1f2a8);
    let argument = read(heap, argument_slot, 0x1f2ae);
    write(heap, this.wrapping_add(0x10), fourth, 0x1f2b2);
    write(heap, this.wrapping_add(0x14), fifth, 0x1f2b7);
    for (offset, value, site) in [
        (0x20, 0, 0x1f2ba),
        (0x1c, 0, 0x1f2bd),
        (0x18, 0, 0x1f2c0),
        (0x24, argument, 0x1f2c3),
    ] {
        write(heap, this.wrapping_add(offset), value, site);
    }
    for (offset, value, site) in [
        (0x28, 0, 0x1f2c6),
        (0x30, 0, 0x1f2c9),
        (0x34, 0, 0x1f2cc),
        (0x38, 0, 0x1f2cf),
        (0x3c, 0x10, 0x1f2d2),
        (0x2c, image.wrapping_add(0x59888), 0x1f2d9),
        (0x48, 0, 0x1f2e0),
        (0x44, 0, 0x1f2e3),
        (0x40, 0, 0x1f2e6),
        (0x54, 0, 0x1f2e9),
        (0x50, 0, 0x1f2ec),
        (0x4c, 0, 0x1f2ef),
        (0x58, 0, 0x1f2f2),
        (0x5c, 0, 0x1f2f5),
        (0x68, 0, 0x1f2f8),
        (0x64, 0, 0x1f2fb),
        (0x60, 0, 0x1f2fe),
        (0x74, 0, 0x1f301),
        (0x70, 0, 0x1f304),
        (0x6c, 0, 0x1f307),
        (0x78, 0, 0x1f30f),
        (0x7c, 0, 0x1f312),
        (0x80, 0, 0x1f315),
        (0x84, 0, 0x1f31b),
        (0x88, 0, 0x1f321),
        (0x8c, 0, 0x1f327),
        (0x90, 0, 0x1f32d),
        (0x98, 0, 0x1f338),
        (0x9c, 0, 0x1f33e),
        (0xa0, 0, 0x1f344),
        (0xa4, 0, 0x1f34a),
        (0x94, image.wrapping_add(0x59884), 0x1f350),
        (0xac, 0, 0x1f356),
        (0xb0, 0, 0x1f35c),
        (0xb4, 0, 0x1f362),
        (0xb8, 0, 0x1f368),
        (0xa8, image.wrapping_add(0x59880), 0x1f36e),
        (0xc0, 0, 0x1f374),
        (0xc4, 0, 0x1f37a),
        (0xc8, 0, 0x1f380),
        (0xcc, 0, 0x1f386),
        (0xbc, image.wrapping_add(0x59880), 0x1f38c),
        (0xd4, 0, 0x1f392),
        (0xd8, 0, 0x1f398),
        (0xdc, 0, 0x1f39e),
        (0xe0, 0, 0x1f3a4),
        (0xd0, image.wrapping_add(0x59884), 0x1f3aa),
        (0xe4, 0, 0x1f3b0),
        (0xe8, 0, 0x1f3b6),
        (0xf0, 0, 0x1f3bc),
        (0xf4, 0, 0x1f3c2),
        (0xf8, 0, 0x1f3c8),
        (0xfc, 0, 0x1f3ce),
        (0x100, 0, 0x1f3d4),
        (0x104, 0, 0x1f3da),
        (0x108, 0, 0x1f3e3),
        (0x10c, 0, 0x1f3e9),
        (0x110, 0, 0x1f3ef),
        (0x114, 0, 0x1f3f5),
        (0x118, u32::MAX, 0x1f3fb),
        (0x11c, u32::MAX, 0x1f401),
        (0x120, u32::MAX, 0x1f407),
        (0x124, u32::MAX, 0x1f40d),
        (0x128, 0, 0x1f413),
        (0x12c, 0, 0x1f419),
        (0x130, 0, 0x1f41f),
    ] {
        write(heap, this.wrapping_add(offset), value, site);
    }
    if let Err(address) = heap.try_store_u8(this.wrapping_add(0x134), 0) {
        panic!("Behavior.dll RVA 0x1f425: write to unmapped address {address:#x}");
    }
    if let Err(address) = heap.try_store_u8(this.wrapping_add(0x135), 0) {
        panic!("Behavior.dll RVA 0x1f42b: write to unmapped address {address:#x}");
    }
    for (offset, value, site) in [
        (0xec, 0, 0x1f431),
        (0x138, 0, 0x1f437),
        (0x0, image.wrapping_add(0x5987c), 0x1f43d),
    ] {
        write(heap, this.wrapping_add(offset), value, site);
    }
    this
}

#[cfg(test)]
mod tests;
