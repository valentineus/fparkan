use crate::ngi32::driver::Heap;
use fparkan_binary::arealmap::cxx_throw_exception;

pub mod area_refs;
mod insert_records;
pub mod player_rows;
pub mod system_area_buffers;
pub mod system_area_groups;
pub mod system_areas;
pub mod system_rows;
pub use insert_records::{
    grow_nodes_3c00, grow_system_records_4e00, insert_nodes_37e0, insert_system_records_49b0,
};

/// ArealMap.dll RVA 0x2c950, construct an exception with a bounded message copy.
pub fn exception_2c950(heap: &mut Heap, this: u32, code: u32, message: u32) -> u32 {
    exception_at_2c950(heap, this, code, message, 0x1000_0000)
}

/// ArealMap.dll RVA 0x2c950 with the loaded image base for the vtable operand.
pub(crate) fn exception_at_2c950(
    heap: &mut Heap,
    this: u32,
    code: u32,
    message: u32,
    image: u32,
) -> u32 {
    heap.bytes_mut(this, 0x2c959)[..4].copy_from_slice(&image.wrapping_add(0x39be0).to_le_bytes());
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
