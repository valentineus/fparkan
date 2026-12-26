use crate::ngi32::driver::Heap;
use fparkan_binary::arealmap::cxx_throw_exception;

pub mod player_rows;

/// ArealMap.dll RVA 0x2c950, construct an exception with a bounded message copy.
pub fn exception_2c950(heap: &mut Heap, this: u32, code: u32, message: u32) -> u32 {
    heap.bytes_mut(this, 0x2c959)[..4].copy_from_slice(&0x10039be0u32.to_le_bytes());
    let text = this.wrapping_add(8);
    for index in 0..63u32 {
        let address = text.wrapping_add(index.wrapping_mul(4));
        heap.bytes_mut(address, 0x2c966)[..4].fill(0);
    }
    heap.bytes_mut(text.wrapping_add(252), 0x2c968)[..2].fill(0);
    heap.set_byte(text.wrapping_add(254), 0, 0x2c96a);
    heap.bytes_mut(this.wrapping_add(4), 0x2c973)[..4].copy_from_slice(&code.to_le_bytes());

    if message != 0 {
        for index in 0..255u32 {
            let byte = heap.byte(message.wrapping_add(index), 0x2c97c);
            if byte == 0 {
                break;
            }
            heap.set_byte(text.wrapping_add(index), byte, 0x2c983);
        }
    }
    this
}

/// ArealMap.dll RVA 0x3c00, grow the storage for an insertion of 16-byte nodes.
#[allow(clippy::too_many_arguments)]
pub fn grow_nodes_3c00<C>(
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
    let throw = |heap: &mut Heap, code| {
        exception_2c950(heap, err, code, 0x1003d2a8);
        let mut record = [0; 6];
        cxx_throw_exception(err, 0x1003a53c, |code, flags, count, info| {
            record = [code, flags, count, info[0], info[1], info[2]];
        });
        Err(record)
    };
    let copy = |heap: &mut Heap, from, to, read, write| {
        let word = u32::from_le_bytes(heap.bytes(from, read)[..4].try_into().unwrap());
        heap.bytes_mut(to, write)[..4].copy_from_slice(&word.to_le_bytes());
    };

    if (pos as i32) < 0 {
        pos = size;
    }
    if (pos as i32) < 0 || (pos as i32) > (size as i32) {
        return throw(heap, 3);
    }
    if (n as i32) < 1 {
        return Ok(n);
    }

    let end = size.wrapping_add(n);
    let capacity = end.wrapping_add(step);
    let dst = allocate(ctx, heap, capacity.wrapping_shl(4), 0x3c57);
    if dst == 0 {
        return throw(heap, 8);
    }
    if (capacity.wrapping_sub(1) as i32) >= 0 {
        for index in 0..capacity {
            let node = dst.wrapping_add(index.wrapping_mul(16));
            for (offset, word, rva) in [
                (0, 1u32, 0x3c77),
                (4, u32::MAX, 0x3c7e),
                (8, u32::MAX, 0x3c81),
                (12, u32::MAX, 0x3c83),
            ] {
                heap.bytes_mut(node.wrapping_add(offset), rva)[..4]
                    .copy_from_slice(&word.to_le_bytes());
            }
        }
    }

    if (pos as i32) > 0 {
        let data = heap.word(slot, 0x3c9a);
        for index in 0..pos {
            let offset = index.wrapping_mul(16);
            let from = data.wrapping_add(offset);
            let to = dst.wrapping_add(offset);
            for (offset, read, write) in [
                (0, 0x3ca6, 0x3ca8),
                (4, 0x3caa, 0x3cad),
                (8, 0x3cb0, 0x3cb3),
                (12, 0x3cb6, 0x3cb9),
            ] {
                copy(
                    heap,
                    from.wrapping_add(offset),
                    to.wrapping_add(offset),
                    read,
                    write,
                );
            }
        }
    }

    let tail = pos.wrapping_add(n);
    if src != 0 && (pos as i32) < (tail as i32) {
        let words = tail.wrapping_sub(pos).wrapping_shl(2) & 0x3fff_fffc;
        let to = dst.wrapping_add(pos.wrapping_mul(16));
        for index in 0..words {
            let offset = index.wrapping_mul(4);
            copy(
                heap,
                src.wrapping_add(offset),
                to.wrapping_add(offset),
                0x3cfa,
                0x3cfa,
            );
        }
    }
    if (tail as i32) < (end as i32) {
        let data = heap.word(slot, 0x3d1b);
        for index in 0..end.wrapping_sub(tail) {
            let from = data.wrapping_add(pos.wrapping_add(index).wrapping_mul(16));
            let to = dst.wrapping_add(tail.wrapping_add(index).wrapping_mul(16));
            for (offset, read, write) in [
                (0, 0x3d33, 0x3d36),
                (4, 0x3d38, 0x3d3b),
                (8, 0x3d3e, 0x3d41),
                (12, 0x3d44, 0x3d47),
            ] {
                copy(
                    heap,
                    from.wrapping_add(offset),
                    to.wrapping_add(offset),
                    read,
                    write,
                );
            }
        }
    }

    let old = heap.word(slot, 0x3d50);
    let eax = if old != 0 {
        delete(ctx, heap, old, 0x3d57)
    } else {
        0
    };
    heap.set_word(slot, dst, 0x3d5f);
    Ok(eax)
}

/// ArealMap.dll RVA 0x37e0, insert nodes through slot +0x10 of the 0x39224 table.
#[allow(clippy::too_many_arguments)]
pub fn insert_nodes_37e0<C>(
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
        pos = heap.word(size_slot, 0x37f7);
    }
    let size = heap.word(size_slot, 0x37fa);
    if (pos as i32) > (size as i32) {
        exception_2c950(heap, err, 3, 0x1003d23c);
        let mut record = [0; 6];
        cxx_throw_exception(err, 0x1003a53c, |code, flags, count, info| {
            record = [code, flags, count, info[0], info[1], info[2]];
        });
        return Err(record);
    }

    let capacity = heap.word(cap_slot, 0x3827);
    let new = size.wrapping_add(n);
    if (new as i32) > (capacity as i32) {
        let step = heap.word(step_slot, 0x38c1);
        grow_nodes_3c00(
            heap, data_slot, size, src, n, pos, step, err, ctx, allocate, delete,
        )?;
        let size = heap.word(size_slot, 0x38d9).wrapping_add(n);
        let step = heap.word(step_slot, 0x38dc);
        heap.set_word(size_slot, size, 0x38e4);
        heap.set_word(cap_slot, size.wrapping_add(step), 0x38ea);
        return Ok(size);
    }

    let mut eax = size.wrapping_sub(1);
    if (eax as i32) >= (pos as i32) {
        let data = heap.word(data_slot, 0x383e);
        let mut index = eax;
        loop {
            let from = data.wrapping_add(index.wrapping_mul(16));
            let to = data.wrapping_add(index.wrapping_add(n).wrapping_mul(16));
            for (offset, read, write) in [
                (0, 0x3861, 0x3863),
                (4, 0x3865, 0x3868),
                (8, 0x386b, 0x386e),
                (12, 0x3871, 0x3874),
            ] {
                let word = u32::from_le_bytes(
                    heap.bytes(from.wrapping_add(offset), read)[..4]
                        .try_into()
                        .unwrap(),
                );
                heap.bytes_mut(to.wrapping_add(offset), write)[..4]
                    .copy_from_slice(&word.to_le_bytes());
            }
            if index == pos {
                break;
            }
            index = index.wrapping_sub(1);
        }
        eax = 0;
    }
    if src != 0 && (n as i32) > 0 {
        eax = heap.word(data_slot, 0x389c);
        let to = eax.wrapping_add(pos.wrapping_mul(16));
        for index in 0..((n & 0x0fff_ffff) << 2) {
            let offset = index.wrapping_mul(4);
            let word = u32::from_le_bytes(
                heap.bytes(src.wrapping_add(offset), 0x38af)[..4]
                    .try_into()
                    .unwrap(),
            );
            heap.bytes_mut(to.wrapping_add(offset), 0x38af)[..4]
                .copy_from_slice(&word.to_le_bytes());
        }
    }
    heap.set_word(size_slot, new, 0x38b3);
    Ok(eax)
}

/// ArealMap.dll RVA 0x63a0, insert IDs through slot +0x10 of the 0x39360 table.
#[allow(clippy::too_many_arguments)]
pub fn insert_ids_63a0<C>(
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
    let throw = |heap: &mut Heap, code, message| {
        exception_2c950(heap, err, code, message);
        let mut record = [0; 6];
        cxx_throw_exception(err, 0x1003a53c, |code, flags, count, info| {
            record = [code, flags, count, info[0], info[1], info[2]];
        });
        Err(record)
    };
    let copy = |heap: &mut Heap, from, to, read, write| {
        let word = u32::from_le_bytes(heap.bytes(from, read)[..4].try_into().unwrap());
        heap.bytes_mut(to, write)[..4].copy_from_slice(&word.to_le_bytes());
    };
    let size_slot = this.wrapping_add(4);
    let cap_slot = this.wrapping_add(8);
    let data_slot = this.wrapping_add(0xc);
    let step_slot = this.wrapping_add(0x10);

    if (pos as i32) < 0 {
        pos = heap.word(size_slot, 0x63b7);
    }
    let size = heap.word(size_slot, 0x63ba);
    if (pos as i32) > (size as i32) {
        return throw(heap, 3, 0x1003d23c);
    }
    let capacity = heap.word(cap_slot, 0x63e7);
    let new = size.wrapping_add(n);
    if (new as i32) <= (capacity as i32) {
        let mut eax = size.wrapping_sub(1);
        if (eax as i32) >= (pos as i32) {
            let data = heap.word(data_slot, 0x63fa);
            let mut index = eax;
            loop {
                let from = data.wrapping_add(index.wrapping_mul(4));
                let to = data.wrapping_add(index.wrapping_add(n).wrapping_mul(4));
                copy(heap, from, to, 0x6409, 0x640e);
                if index == pos {
                    break;
                }
                index = index.wrapping_sub(1);
            }
            eax = 0;
        }
        if src != 0 && (n as i32) > 0 {
            eax = heap.word(data_slot, 0x6429);
            let to = eax.wrapping_add(pos.wrapping_mul(4));
            for index in 0..n {
                let offset = index.wrapping_mul(4);
                copy(
                    heap,
                    src.wrapping_add(offset),
                    to.wrapping_add(offset),
                    0x6433,
                    0x6433,
                );
            }
        }
        heap.set_word(size_slot, new, 0x6437);
        return Ok(eax);
    }

    let step = heap.word(step_slot, 0x6445);
    if (pos as i32) < 0 {
        pos = size;
    }
    if (pos as i32) < 0 || (pos as i32) > (size as i32) {
        return throw(heap, 3, 0x1003d2a8);
    }

    if (n as i32) >= 1 {
        let dst = allocate(
            ctx,
            heap,
            size.wrapping_add(step).wrapping_add(n).wrapping_shl(2),
            0x6486,
        );
        if dst == 0 {
            return throw(heap, 8, 0x1003d2a8);
        }
        if (pos as i32) > 0 {
            let data = heap.word(data_slot, 0x64bb);
            for index in 0..pos {
                let offset = index.wrapping_mul(4);
                copy(
                    heap,
                    data.wrapping_add(offset),
                    dst.wrapping_add(offset),
                    0x64c6,
                    0x64c9,
                );
            }
        }

        let mut index = pos.wrapping_add(n);
        if src != 0 && (pos as i32) < (index as i32) {
            let to = dst.wrapping_add(pos.wrapping_mul(4));
            for word in 0..n {
                let offset = word.wrapping_mul(4);
                copy(
                    heap,
                    src.wrapping_add(offset),
                    to.wrapping_add(offset),
                    0x64f0,
                    0x64f0,
                );
            }
        }
        let end = heap.word(size_slot, 0x64f9).wrapping_add(n);
        if (index as i32) < (end as i32) {
            let data = heap.word(data_slot, 0x6506);
            while (index as i32) < (end as i32) {
                let from = data.wrapping_add(index.wrapping_sub(n).wrapping_mul(4));
                let to = dst.wrapping_add(index.wrapping_mul(4));
                copy(heap, from, to, 0x6511, 0x6516);
                index = index.wrapping_add(1);
            }
        }
        let old = heap.word(data_slot, 0x651e);
        if old != 0 {
            delete(ctx, heap, old, 0x6526);
        }
        heap.set_word(data_slot, dst, 0x6532);
    }

    let size = heap.word(size_slot, 0x6535).wrapping_add(n);
    heap.set_word(size_slot, size, 0x653b);
    let step = heap.word(step_slot, 0x6540);
    heap.set_word(cap_slot, size.wrapping_add(step), 0x6547);
    Ok(size)
}

#[cfg(test)]
mod tests;
