use super::super::exception_at_2c950;
use super::{construct_player_row_2c8b0, destroy_player_row_58d0};
use crate::ngi32::driver::Heap;
use fparkan_binary::{
    arealmap::cxx_throw_exception,
    crt::{eh_vector_constructor_iterator, eh_vector_destructor_iterator},
};

/// The original operator new/delete boundary. The caller owns the mapped blocks.
pub trait PlayerRowMemory {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> u32;
    fn delete(&mut self, heap: &mut Heap, address: u32, rva: u32) -> u32;
}

/// Addresses and the entry SEH-chain word of the emulated ArealMap call.
#[derive(Clone, Copy)]
pub struct PlayerRowCall {
    pub image: u32,
    pub exception: u32,
    pub seh: u32,
}

pub(crate) fn throw(heap: &mut Heap, call: PlayerRowCall, code: u32, message: u32) -> [u32; 6] {
    exception_at_2c950(
        heap,
        call.exception,
        code,
        call.image.wrapping_add(message),
        call.image,
    );
    let mut record = [0; 6];
    cxx_throw_exception(
        call.exception,
        call.image.wrapping_add(0x3a53c),
        |code, flags, count, info| {
            record = [code, flags, count, info[0], info[1], info[2]];
        },
    );
    record
}

fn row_vtable(heap: &Heap, row: u32, image: u32, rva: u32) {
    assert_eq!(
        heap.word(row, rva),
        image.wrapping_add(0x392f4),
        "ArealMap.dll RVA {rva:#x}: unsupported player-row vtable"
    );
}

/// ArealMap.dll RVA 0x4990. Set the size or tail-call the row's grow slot.
pub(crate) fn set_array_size_4990(
    heap: &mut Heap,
    this: u32,
    size: u32,
    grow: impl FnOnce(&mut Heap, u32, u32) -> Result<u32, [u32; 6]>,
) -> Result<u32, [u32; 6]> {
    let capacity = heap.word(this.wrapping_add(8), 0x4994);
    if (size as i32) <= (capacity as i32) {
        heap.set_word(this.wrapping_add(4), size, 0x499b);
        Ok(size)
    } else {
        grow(heap, this, size)
    }
}

/// ArealMap.dll RVA 0x4990. Set the size or tail-call the player-row grow slot.
pub fn set_player_row_size_4990(
    heap: &mut Heap,
    this: u32,
    size: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<u32, [u32; 6]> {
    set_array_size_4990(heap, this, size, |heap, this, size| {
        row_vtable(heap, this, call.image, 0x49a1);
        grow_player_row_5900(heap, this, size, call, memory)
    })
}

/// ArealMap.dll RVA 0x5900. Delete the old records and allocate the new capacity.
pub fn grow_player_row_5900(
    heap: &mut Heap,
    this: u32,
    size: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<u32, [u32; 6]> {
    let old = heap.word(this.wrapping_add(0xc), 0x590a);
    if old != 0 {
        memory.delete(heap, old, 0x5912);
    }
    heap.set_word(this.wrapping_add(0xc), 0, 0x5921);
    let capacity = heap
        .word(this.wrapping_add(0x10), 0x5928)
        .wrapping_add(size);
    heap.set_word(this.wrapping_add(8), 0, 0x592b);
    heap.set_word(this.wrapping_add(4), 0, 0x5932);
    if heap.word(this.wrapping_add(0xc), 0x5939) != 0 {
        return Err(throw(heap, call, 9, 0x3d27c));
    }
    if (capacity as i32) > 0 {
        let data = memory.allocate(heap, capacity.wrapping_mul(12), 0x596c);
        heap.set_word(this.wrapping_add(0xc), data, 0x5974);
        if data == 0 {
            return Err(throw(heap, call, 8, 0x3d264));
        }
    }
    let capacity = heap
        .word(this.wrapping_add(0x10), 0x599a)
        .wrapping_add(size);
    heap.set_word(this.wrapping_add(4), size, 0x599d);
    heap.set_word(this.wrapping_add(8), capacity, 0x59a2);
    Ok(capacity)
}

/// ArealMap.dll RVA 0x5860. The low flag byte selects array and storage deletion.
pub fn delete_player_rows_5860(
    heap: &mut Heap,
    this: u32,
    flags: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> u32 {
    if flags & 2 != 0 {
        let base = this.wrapping_sub(4);
        let count = heap.word(base, 0x586e);
        let mut state = (heap, memory);
        eh_vector_destructor_iterator(this, 0x14, count, &mut state, |(heap, memory), row| {
            destroy_player_row_58d0(heap, row, call.image, |heap, data, rva| {
                memory.delete(heap, data, rva)
            });
        });
        if flags & 1 != 0 {
            state.1.delete(state.0, base, 0x5888);
        }
        base
    } else {
        heap.set_word(this, call.image.wrapping_add(0x392f4), 0x5898);
        let data = heap.word(this.wrapping_add(0xc), 0x589e);
        if data != 0 {
            memory.delete(heap, data, 0x58a8);
        }
        heap.set_word(this.wrapping_add(0xc), 0, 0x58b0);
        heap.set_word(this.wrapping_add(8), 0, 0x58b3);
        heap.set_word(this.wrapping_add(4), 0, 0x58b9);
        if flags & 1 != 0 {
            memory.delete(heap, this, 0x58bf);
        }
        this
    }
}

/// ArealMap.dll RVA 0x2c4a0. Construct an array and optionally copy the first source row.
pub fn build_player_rows_2c4a0(
    heap: &mut Heap,
    slot: u32,
    count: u32,
    source: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<u32, [u32; 6]> {
    if heap.word(slot, 0x2c4c3) != 0 {
        return Err(throw(heap, call, 9, 0x3d27c));
    }
    if (count as i32) <= 0 {
        return Ok(call.seh);
    }
    let base = memory.allocate(heap, count.wrapping_mul(0x14).wrapping_add(4), 0x2c4fa);
    let first = if base != 0 {
        heap.set_word(base, count, 0x2c526);
        let first = base.wrapping_add(4);
        eh_vector_constructor_iterator(
            first,
            0x14,
            count,
            heap,
            |heap, row| {
                construct_player_row_2c8b0(heap, row, call.image);
            },
            |heap, row| {
                destroy_player_row_58d0(heap, row, call.image, |heap, data, rva| {
                    memory.delete(heap, data, rva)
                });
            },
        );
        first
    } else {
        0
    };
    heap.set_word(slot, first, 0x2c53e);
    if first == 0 {
        return Err(throw(heap, call, 8, 0x3d264));
    }
    if source == 0 {
        return Ok(count);
    }
    for index in 0..count {
        let row = first.wrapping_add(index.wrapping_mul(0x14));
        let step = heap.word(source.wrapping_add(0x10), 0x2c57a);
        row_vtable(heap, row, call.image, 0x2c57d);
        heap.set_word(row.wrapping_add(0x10), step, 0x2c57f);
        let size = heap.word(source.wrapping_add(4), 0x2c582);
        set_player_row_size_4990(heap, row, size, call, memory)?;
        let size = heap.word(row.wrapping_add(4), 0x2c58b);
        if (size as i32) > 0 {
            let to = heap.word(row.wrapping_add(0xc), 0x2c592);
            let from = heap.word(source.wrapping_add(0xc), 0x2c595);
            let words = size.wrapping_mul(3) & 0x3fff_ffff;
            for word in 0..words {
                let offset = word.wrapping_mul(4);
                let value = heap.word(from.wrapping_add(offset), 0x2c5a1);
                heap.set_word(to.wrapping_add(offset), value, 0x2c5a1);
            }
        }
    }
    Ok(0)
}

/// ArealMap.dll RVA 0x2bec0. Delete and replace the nested row array.
pub fn replace_player_rows_2bec0(
    heap: &mut Heap,
    this: u32,
    size: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<u32, [u32; 6]> {
    let slot = this.wrapping_add(0xc);
    let old = heap.word(slot, 0x2bec4);
    if old != 0 {
        row_vtable(heap, old, call.image, 0x2bed1);
        delete_player_rows_5860(heap, old, 3, call, memory);
    }
    heap.set_word(slot, 0, 0x2bed7);
    let step = heap.word(this.wrapping_add(0x10), 0x2bed9);
    heap.set_word(this.wrapping_add(8), 0, 0x2bedc);
    heap.set_word(this.wrapping_add(4), 0, 0x2bedf);
    let eax = build_player_rows_2c4a0(heap, slot, step.wrapping_add(size), 0, call, memory)?;
    let step = heap.word(this.wrapping_add(0x10), 0x2bef0);
    heap.set_word(this.wrapping_add(4), size, 0x2bef3);
    heap.set_word(this.wrapping_add(8), step.wrapping_add(size), 0x2bef9);
    Ok(eax)
}

#[cfg(test)]
mod tests;
