//! Behavior's embedded owner constructor.

use super::copy::{copy_12_da70, read, write};
use super::timer::write_word;
use super::vector::storage::{
    construct_vectors_20660, destroy_vector, VectorCall, VectorError, VectorMemory,
};
use crate::{ngi32::driver::Heap, X87Stack};

/// Behavior.dll +0x36290, following the live +0x20660 constructor and its
/// unwind. The caller supplies the owner and the original image addresses.
pub fn construct_owner_36290(
    heap: &mut Heap,
    stack: &mut X87Stack,
    this: u32,
    owner: u32,
    call: VectorCall,
    memory: &mut impl VectorMemory,
) -> Result<u32, VectorError> {
    let at = |offset| this.wrapping_add(offset);
    let constants = call.image.wrapping_add(0x66f2c);
    copy_12_da70(heap, at(4), constants);
    let fourth = read(heap, constants.wrapping_add(12), 0x362be);
    let fifth = read(heap, constants.wrapping_add(16), 0x362c3);
    for (offset, value, site) in [
        (0x10, fourth, 0x362cf),
        (0x14, fifth, 0x362d2),
        (0x20, 0, 0x362d5),
        (0x1c, 0, 0x362d8),
        (0x18, 0, 0x362db),
        (0x24, owner, 0x362de),
        (0x28, 0, 0x362e4),
        (0x2c, 0, 0x362e7),
        (0x3c, u32::MAX, 0x362ea),
        (0x40, u32::MAX, 0x362ed),
        (0x44, 0, 0x362f0),
        (0x48, 0, 0x362f3),
        (0x4c, u32::MAX, 0x362f6),
        (0x50, u32::MAX, 0x362f9),
        (0x54, 0, 0x362fc),
        (0x58, u32::MAX, 0x362ff),
        (0x5c, u32::MAX, 0x36302),
        (0x60, u32::MAX, 0x36305),
        (0x64, 0, 0x36308),
    ] {
        write(heap, at(offset), value, site);
    }
    write_word(heap, at(0x68), 15, 0x3630b);
    write_word(heap, at(0x6a), 7, 0x36311);
    for (offset, value, site) in [
        (0x78, u32::MAX, 0x36317),
        (0x7c, u32::MAX, 0x3631a),
        (0x80, 0, 0x3631d),
        (0x84, 0, 0x36323),
        (0x88, u32::MAX, 0x36329),
        (0x8c, u32::MAX, 0x3632f),
        (0x9c, u32::MAX, 0x36335),
        (0xa0, u32::MAX, 0x3633b),
        (0xa4, 0, 0x36341),
        (0xa8, 0, 0x36347),
        (0xac, u32::MAX, 0x3634d),
        (0xb0, u32::MAX, 0x36353),
        (0xb4, 0, 0x36359),
        (0xc4, u32::MAX, 0x3635f),
        (0xc8, u32::MAX, 0x36365),
        (0xd4, u32::MAX, 0x3636b),
        (0xd8, u32::MAX, 0x36371),
        (0xcc, 0, 0x36377),
        (0xd0, 0, 0x3637d),
        (0xdc, 0, 0x3638d),
        (0xe0, 0xbf80_0000, 0x36393),
        (0xe4, 0x40a0_0000, 0x3639d),
        (0xec, 0, 0x363a7),
        (0xf0, 0, 0x363ad),
        (0xf4, 0, 0x363b3),
        (0xf8, 16, 0x363b9),
        (0xe8, call.image.wrapping_add(0x59538), 0x363bf),
        (0x100, 0, 0x363c9),
        (0x104, 0, 0x363cf),
        (0x108, 0, 0x363d5),
        (0x10c, 16, 0x363db),
        (0xfc, call.image.wrapping_add(0x59538), 0x363e1),
        (0x114, 0, 0x363e7),
        (0x118, 0, 0x363ed),
        (0x11c, 0, 0x363f3),
        (0x120, 16, 0x363f9),
        (0x110, call.image.wrapping_add(0x59550), 0x363ff),
        (0x124, 0, 0x3640e),
    ] {
        write(heap, at(offset), value, site);
    }
    let result = construct_vectors_20660(heap, stack, at(0x128), call, memory);
    if let Err(error @ VectorError::Exception(_)) = result {
        for (offset, table, site) in [
            (0x110, 0x59550, 0xdbe0),
            (0xfc, 0x59538, 0xdbb0),
            (0xe8, 0x59538, 0xdbb0),
        ] {
            destroy_vector(
                heap,
                stack,
                at(offset),
                call.image.wrapping_add(table),
                site,
                memory,
            );
        }
        return Err(error);
    }
    result?;
    write(heap, at(0x158), 0, 0x36425);
    write(heap, at(0x15c), 0, 0x36428);
    write(heap, at(0x160), 0x3f33_3333, 0x3642b);
    write(heap, at(0x128), call.image.wrapping_add(0x59f94), 0x36432);
    write(heap, at(0x164), 0, 0x36438);
    write(heap, this, call.image.wrapping_add(0x59568), 0x3643e);
    Ok(this)
}

#[cfg(test)]
mod tests;
