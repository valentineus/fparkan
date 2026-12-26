//! Insertion into ArealMap's two 16-byte record arrays.

use super::{exception_2c950, player_rows::PlayerRowCall};
use crate::ngi32::driver::Heap;
use fparkan_binary::arealmap::cxx_throw_exception;

#[derive(Clone, Copy)]
enum Records {
    Nodes,
    System(u32),
}

impl Records {
    fn site(self, nodes: u32, system: u32) -> u32 {
        match self {
            Self::Nodes => nodes,
            Self::System(_) => system,
        }
    }

    fn image(self) -> u32 {
        match self {
            Self::Nodes => 0x1000_0000,
            Self::System(image) => image,
        }
    }
}

fn throw(heap: &mut Heap, kind: Records, err: u32, code: u32, message: u32) -> [u32; 6] {
    let image = kind.image();
    let message = image.wrapping_add(message);
    if matches!(kind, Records::Nodes) {
        exception_2c950(heap, err, code, message);
    } else {
        heap.bytes_mut(err, 0x2c959)[..4]
            .copy_from_slice(&image.wrapping_add(0x39be0).to_le_bytes());
        let text = err.wrapping_add(8);
        for index in 0..63u32 {
            heap.bytes_mut(text.wrapping_add(index * 4), 0x2c966)[..4].fill(0);
        }
        heap.bytes_mut(text.wrapping_add(252), 0x2c968)[..2].fill(0);
        heap.set_byte(text.wrapping_add(254), 0, 0x2c96a);
        heap.bytes_mut(err.wrapping_add(4), 0x2c973)[..4].copy_from_slice(&code.to_le_bytes());
        if message != 0 {
            for index in 0..255u32 {
                let byte = heap.byte(message.wrapping_add(index), 0x2c97c);
                if byte == 0 {
                    break;
                }
                heap.set_byte(text.wrapping_add(index), byte, 0x2c983);
            }
        }
    }
    let mut record = [0; 6];
    cxx_throw_exception(
        err,
        image.wrapping_add(0x3a53c),
        |code, flags, count, info| {
            record = [code, flags, count, info[0], info[1], info[2]];
        },
    );
    record
}

fn copy_word(heap: &mut Heap, from: u32, to: u32, read: u32, write: u32) {
    let word = u32::from_le_bytes(heap.bytes(from, read)[..4].try_into().unwrap());
    heap.bytes_mut(to, write)[..4].copy_from_slice(&word.to_le_bytes());
}

fn copy_record(heap: &mut Heap, from: u32, to: u32, sites: [(u32, u32); 4]) {
    for (index, (read, write)) in sites.into_iter().enumerate() {
        let offset = index as u32 * 4;
        copy_word(
            heap,
            from.wrapping_add(offset),
            to.wrapping_add(offset),
            read,
            write,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn grow_records<C>(
    kind: Records,
    heap: &mut Heap,
    slot: u32,
    size: u32,
    src: u32,
    n: u32,
    mut pos: u32,
    step: u32,
    err: u32,
    ctx: &mut C,
    allocate: &mut impl FnMut(&mut C, &mut Heap, u32, u32) -> u32,
    delete: &mut impl FnMut(&mut C, &mut Heap, u32, u32) -> u32,
) -> Result<u32, [u32; 6]> {
    if (pos as i32) < 0 {
        pos = size;
    }
    if (pos as i32) < 0 || (pos as i32) > (size as i32) {
        return Err(throw(heap, kind, err, 3, 0x3d2a8));
    }
    if (n as i32) < 1 {
        return Ok(n);
    }

    let end = size.wrapping_add(n);
    let capacity = end.wrapping_add(step);
    let dst = allocate(
        ctx,
        heap,
        capacity.wrapping_shl(4),
        kind.site(0x3c57, 0x4e57),
    );
    if dst == 0 {
        return Err(throw(heap, kind, err, 8, 0x3d2a8));
    }
    if (capacity.wrapping_sub(1) as i32) >= 0 {
        for index in 0..capacity {
            let record = dst.wrapping_add(index.wrapping_mul(16));
            match kind {
                Records::Nodes => {
                    for (offset, value, site) in [
                        (0, 1u32, 0x3c77),
                        (4, u32::MAX, 0x3c7e),
                        (8, u32::MAX, 0x3c81),
                        (12, u32::MAX, 0x3c83),
                    ] {
                        heap.bytes_mut(record.wrapping_add(offset), site)[..4]
                            .copy_from_slice(&value.to_le_bytes());
                    }
                }
                Records::System(_) => {
                    heap.bytes_mut(record, 0x4e7e)[..2].copy_from_slice(&0xfff0u16.to_le_bytes());
                    heap.bytes_mut(record.wrapping_add(2), 0x4e84)[..2]
                        .copy_from_slice(&0xffffu16.to_le_bytes());
                    for (offset, value, site) in [
                        (4, u32::MAX, 0x4e88),
                        (8, 0xffff, 0x4e8e),
                        (12, 0x6753c21c, 0x4e91),
                    ] {
                        heap.bytes_mut(record.wrapping_add(offset), site)[..4]
                            .copy_from_slice(&value.to_le_bytes());
                    }
                }
            }
        }
    }

    if (pos as i32) > 0 {
        let data = heap.word(slot, kind.site(0x3c9a, 0x4ea8));
        let sites = [
            (kind.site(0x3ca6, 0x4eb4), kind.site(0x3ca8, 0x4eb6)),
            (kind.site(0x3caa, 0x4eb8), kind.site(0x3cad, 0x4ebb)),
            (kind.site(0x3cb0, 0x4ebe), kind.site(0x3cb3, 0x4ec1)),
            (kind.site(0x3cb6, 0x4ec4), kind.site(0x3cb9, 0x4ec7)),
        ];
        for index in 0..pos {
            let offset = index.wrapping_mul(16);
            copy_record(
                heap,
                data.wrapping_add(offset),
                dst.wrapping_add(offset),
                sites,
            );
        }
    }

    let tail = pos.wrapping_add(n);
    if src != 0 && (pos as i32) < (tail as i32) {
        let words = tail.wrapping_sub(pos).wrapping_shl(2) & 0x3fff_fffc;
        let to = dst.wrapping_add(pos.wrapping_mul(16));
        for index in 0..words {
            let offset = index.wrapping_mul(4);
            let site = kind.site(0x3cfa, 0x4f0c);
            copy_word(
                heap,
                src.wrapping_add(offset),
                to.wrapping_add(offset),
                site,
                site,
            );
        }
    }
    if (tail as i32) < (end as i32) {
        let data = heap.word(slot, kind.site(0x3d1b, 0x4f2f));
        let sites = [
            (kind.site(0x3d33, 0x4f49), kind.site(0x3d36, 0x4f4c)),
            (kind.site(0x3d38, 0x4f4e), kind.site(0x3d3b, 0x4f51)),
            (kind.site(0x3d3e, 0x4f54), kind.site(0x3d41, 0x4f57)),
            (kind.site(0x3d44, 0x4f5a), kind.site(0x3d47, 0x4f5d)),
        ];
        for index in 0..end.wrapping_sub(tail) {
            let from = data.wrapping_add(pos.wrapping_add(index).wrapping_mul(16));
            let to = dst.wrapping_add(tail.wrapping_add(index).wrapping_mul(16));
            copy_record(heap, from, to, sites);
        }
    }

    let old = heap.word(slot, kind.site(0x3d50, 0x4f66));
    let eax = if old != 0 {
        delete(ctx, heap, old, kind.site(0x3d57, 0x4f6d))
    } else {
        0
    };
    heap.set_word(slot, dst, kind.site(0x3d5f, 0x4f75));
    Ok(eax)
}

/// ArealMap.dll RVA 0x3c00. Grow the 16-byte node storage.
#[allow(clippy::too_many_arguments)]
pub fn grow_nodes_3c00<C>(
    heap: &mut Heap,
    slot: u32,
    size: u32,
    src: u32,
    n: u32,
    pos: u32,
    step: u32,
    err: u32,
    ctx: &mut C,
    allocate: &mut impl FnMut(&mut C, &mut Heap, u32, u32) -> u32,
    delete: &mut impl FnMut(&mut C, &mut Heap, u32, u32) -> u32,
) -> Result<u32, [u32; 6]> {
    grow_records(
        Records::Nodes,
        heap,
        slot,
        size,
        src,
        n,
        pos,
        step,
        err,
        ctx,
        allocate,
        delete,
    )
}

/// ArealMap.dll RVA 0x4e00. Grow the 16-byte system-area record storage.
#[allow(clippy::too_many_arguments)]
pub fn grow_system_records_4e00<C>(
    heap: &mut Heap,
    slot: u32,
    size: u32,
    src: u32,
    n: u32,
    pos: u32,
    step: u32,
    call: PlayerRowCall,
    ctx: &mut C,
    allocate: &mut impl FnMut(&mut C, &mut Heap, u32, u32) -> u32,
    delete: &mut impl FnMut(&mut C, &mut Heap, u32, u32) -> u32,
) -> Result<u32, [u32; 6]> {
    grow_records(
        Records::System(call.image),
        heap,
        slot,
        size,
        src,
        n,
        pos,
        step,
        call.exception,
        ctx,
        allocate,
        delete,
    )
}

#[allow(clippy::too_many_arguments)]
fn insert_records<C>(
    kind: Records,
    heap: &mut Heap,
    this: u32,
    src: u32,
    n: u32,
    mut pos: u32,
    err: u32,
    ctx: &mut C,
    allocate: &mut impl FnMut(&mut C, &mut Heap, u32, u32) -> u32,
    delete: &mut impl FnMut(&mut C, &mut Heap, u32, u32) -> u32,
) -> Result<u32, [u32; 6]> {
    let size_slot = this.wrapping_add(4);
    let cap_slot = this.wrapping_add(8);
    let data_slot = this.wrapping_add(0xc);
    let step_slot = this.wrapping_add(0x10);
    if (pos as i32) < 0 {
        pos = heap.word(size_slot, kind.site(0x37f7, 0x49c7));
    }
    let size = heap.word(size_slot, kind.site(0x37fa, 0x49ca));
    if (pos as i32) > (size as i32) {
        return Err(throw(heap, kind, err, 3, 0x3d23c));
    }

    let capacity = heap.word(cap_slot, kind.site(0x3827, 0x49f7));
    let new = size.wrapping_add(n);
    if (new as i32) > (capacity as i32) {
        let step = heap.word(step_slot, kind.site(0x38c1, 0x4a91));
        grow_records(
            kind, heap, data_slot, size, src, n, pos, step, err, ctx, allocate, delete,
        )?;
        let size = heap
            .word(size_slot, kind.site(0x38d9, 0x4aa9))
            .wrapping_add(n);
        let step = heap.word(step_slot, kind.site(0x38dc, 0x4aac));
        heap.set_word(size_slot, size, kind.site(0x38e4, 0x4ab4));
        heap.set_word(cap_slot, size.wrapping_add(step), kind.site(0x38ea, 0x4aba));
        return Ok(size);
    }

    let mut eax = size.wrapping_sub(1);
    if (eax as i32) >= (pos as i32) {
        let data = heap.word(data_slot, kind.site(0x383e, 0x4a0e));
        let sites = [
            (kind.site(0x3861, 0x4a31), kind.site(0x3863, 0x4a33)),
            (kind.site(0x3865, 0x4a35), kind.site(0x3868, 0x4a38)),
            (kind.site(0x386b, 0x4a3b), kind.site(0x386e, 0x4a3e)),
            (kind.site(0x3871, 0x4a41), kind.site(0x3874, 0x4a44)),
        ];
        let mut index = eax;
        loop {
            let from = data.wrapping_add(index.wrapping_mul(16));
            let to = data.wrapping_add(index.wrapping_add(n).wrapping_mul(16));
            copy_record(heap, from, to, sites);
            if index == pos {
                break;
            }
            index = index.wrapping_sub(1);
        }
        eax = 0;
    }
    if src != 0 && (n as i32) > 0 {
        eax = heap.word(data_slot, kind.site(0x389c, 0x4a6c));
        let to = eax.wrapping_add(pos.wrapping_mul(16));
        for index in 0..((n & 0x0fff_ffff) << 2) {
            let offset = index.wrapping_mul(4);
            let site = kind.site(0x38af, 0x4a7f);
            copy_word(
                heap,
                src.wrapping_add(offset),
                to.wrapping_add(offset),
                site,
                site,
            );
        }
    }
    heap.set_word(size_slot, new, kind.site(0x38b3, 0x4a83));
    Ok(eax)
}

/// ArealMap.dll RVA 0x37e0. Insert node records through the array descriptor.
#[allow(clippy::too_many_arguments)]
pub fn insert_nodes_37e0<C>(
    heap: &mut Heap,
    this: u32,
    src: u32,
    n: u32,
    pos: u32,
    err: u32,
    ctx: &mut C,
    allocate: &mut impl FnMut(&mut C, &mut Heap, u32, u32) -> u32,
    delete: &mut impl FnMut(&mut C, &mut Heap, u32, u32) -> u32,
) -> Result<u32, [u32; 6]> {
    insert_records(
        Records::Nodes,
        heap,
        this,
        src,
        n,
        pos,
        err,
        ctx,
        allocate,
        delete,
    )
}

/// ArealMap.dll RVA 0x49b0. Insert system-area records through the descriptor.
#[allow(clippy::too_many_arguments)]
pub fn insert_system_records_49b0<C>(
    heap: &mut Heap,
    this: u32,
    src: u32,
    n: u32,
    pos: u32,
    call: PlayerRowCall,
    ctx: &mut C,
    allocate: &mut impl FnMut(&mut C, &mut Heap, u32, u32) -> u32,
    delete: &mut impl FnMut(&mut C, &mut Heap, u32, u32) -> u32,
) -> Result<u32, [u32; 6]> {
    insert_records(
        Records::System(call.image),
        heap,
        this,
        src,
        n,
        pos,
        call.exception,
        ctx,
        allocate,
        delete,
    )
}

#[cfg(test)]
mod tests;
