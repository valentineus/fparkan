//! The first section of the Behavior constructor.

use crate::{ngi32::driver::Heap, X87Stack};

pub mod chain;
pub mod copy;
pub mod owner;
pub mod timer;
pub mod vector;

use copy::{copy_12_da70, copy_20_da90, read, write};

/// Behavior.dll +0x3626 through +0x36ef, after the +0x3600 stack/SEH
/// prologue. Stops before preparing the call to +0x36290. The destination
/// is still a partially constructed object.
pub fn construct_prefix_3600(
    heap: &mut Heap,
    stack: &mut X87Stack,
    object: u32,
    owner: u32,
    image: u32,
) {
    let at = |offset| object.wrapping_add(offset);
    let constants = image.wrapping_add(0x66b88);
    write(heap, at(0), image.wrapping_add(0x59488), 0x3626);
    write(heap, at(4), image.wrapping_add(0x5945c), 0x3632);
    copy_12_da70(heap, at(0x10), constants);
    let fourth = read(heap, constants.wrapping_add(0xc), 0x363e);
    let fifth = read(heap, constants.wrapping_add(0x10), 0x3643);
    write(heap, at(0x1c), fourth, 0x364f);
    write(heap, at(0x20), fifth, 0x3652);
    for (offset, site) in [
        (0x2c, 0x3655),
        (0x28, 0x3658),
        (0x24, 0x365b),
        (0x30, 0x365e),
    ] {
        write(heap, at(offset), 0, site);
    }
    write(heap, at(8), image.wrapping_add(0x59448), 0x3667);
    write(heap, at(0xc), image.wrapping_add(0x59440), 0x366e);
    for (offset, site) in [
        (0x34, 0x367c),
        (0x38, 0x367f),
        (0x3c, 0x3682),
        (0x40, 0x3685),
        (0x44, 0x3688),
        (0x48, 0x368b),
        (0x4c, 0x368e),
        (0x50, 0x3691),
        (0x54, 0x3694),
    ] {
        write(heap, at(offset), 0, site);
    }
    write(heap, at(0x58), owner, 0x3697);
    for (offset, site) in [
        (0x5c, 0x369a),
        (0x64, 0x369d),
        (0x68, 0x36a0),
        (0x6c, 0x36a3),
        (0x70, 0x36a6),
        (0x74, 0x36a9),
        (0x78, 0x36ac),
    ] {
        write(heap, at(offset), 0, site);
    }
    copy_20_da90(heap, at(0x80), constants);
    for (offset, site) in [
        (0x9c, 0x36b9),
        (0x98, 0x36bc),
        (0x94, 0x36bf),
        (0xa0, 0x36cd),
    ] {
        write(heap, at(offset), 0, site);
    }
    timer::configure_df60(heap, stack, at(0xa4), 0x4000_0000, 0x4000_0000, image);
    write(heap, at(0xac), 0xbf80_0000, 0x36d5);
    write(heap, at(0xb0), u32::MAX, 0x36df);
    write(heap, at(0xb4), 0, 0x36e9);
    write(heap, at(0x7c), image.wrapping_add(0x5943c), 0x36ef);
}

#[cfg(test)]
mod tests;
