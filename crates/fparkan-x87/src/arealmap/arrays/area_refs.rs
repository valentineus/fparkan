//! ArealMap's arrays of eight-byte area references.

use super::exception_2c950;
use super::player_rows::{set_array_size_4990, PlayerRowCall, PlayerRowMemory};
use crate::ngi32::driver::Heap;
use fparkan_binary::arealmap::cxx_throw_exception;

fn throw(heap: &mut Heap, call: PlayerRowCall, code: u32, message: u32) -> [u32; 6] {
    exception_2c950(heap, call.exception, code, call.image.wrapping_add(message));
    let mut record = [0; 6];
    cxx_throw_exception(
        call.exception,
        call.image.wrapping_add(0x3a53c),
        |code, flags, count, info| record = [code, flags, count, info[0], info[1], info[2]],
    );
    record
}

fn read(heap: &Heap, address: u32, site: u32) -> u32 {
    u32::from_le_bytes(heap.bytes(address, site)[..4].try_into().unwrap())
}

fn write(heap: &mut Heap, address: u32, value: u32, site: u32) {
    heap.bytes_mut(address, site)[..4].copy_from_slice(&value.to_le_bytes());
}

fn copy_pair(heap: &mut Heap, from: u32, to: u32, sites: [(u32, u32); 2]) {
    for (i, (load, store)) in sites.into_iter().enumerate() {
        let offset = (i as u32) * 4;
        let value = read(heap, from.wrapping_add(offset), load);
        write(heap, to.wrapping_add(offset), value, store);
    }
}

/// ArealMap.dll RVA 0x2ae50. Fill a vacant slot with area-reference storage.
/// A non-null source repeats its first pair for every slot.
fn build_storage_2ae50(
    heap: &mut Heap,
    slot: u32,
    capacity: u32,
    source: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<(), [u32; 6]> {
    if heap.word(slot, 0x2ae5c) != 0 {
        return Err(throw(heap, call, 9, 0x3d27c));
    }
    if (capacity as i32) <= 0 {
        return Ok(());
    }
    let data = memory.allocate(heap, capacity.wrapping_mul(8), 0x2ae91);
    if data != 0 {
        for i in 0..capacity {
            let at = data.wrapping_add(i.wrapping_mul(8));
            heap.bytes_mut(at, 0x2aea7)[..2].copy_from_slice(&0xfff0u16.to_le_bytes());
            heap.bytes_mut(at.wrapping_add(2), 0x2aeac)[..2]
                .copy_from_slice(&0xffffu16.to_le_bytes());
            write(heap, at.wrapping_add(4), u32::MAX, 0x2aeb2);
        }
    }
    heap.set_word(slot, data, 0x2aec5);
    if data == 0 {
        return Err(throw(heap, call, 8, 0x3d264));
    }
    if source != 0 {
        for i in 0..capacity {
            copy_pair(
                heap,
                source,
                data.wrapping_add(i.wrapping_mul(8)),
                [(0x2aefa, 0x2aefc), (0x2aefe, 0x2af01)],
            );
        }
    }
    Ok(())
}

/// ArealMap.dll RVA 0x28140. Delete the old storage before allocating the new one.
pub fn grow_area_refs_28140(
    heap: &mut Heap,
    this: u32,
    size: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<u32, [u32; 6]> {
    let slot = this.wrapping_add(0xc);
    let old = heap.word(slot, 0x28147);
    if old != 0 {
        memory.delete(heap, old, 0x28152);
    }
    heap.set_word(slot, 0, 0x2815a);
    let step = heap.word(this.wrapping_add(0x10), 0x2815c);
    heap.set_word(this.wrapping_add(8), 0, 0x2815f);
    heap.set_word(this.wrapping_add(4), 0, 0x28162);
    build_storage_2ae50(heap, slot, step.wrapping_add(size), 0, call, memory)?;
    let capacity = heap
        .word(this.wrapping_add(0x10), 0x28173)
        .wrapping_add(size);
    heap.set_word(this.wrapping_add(4), size, 0x28176);
    heap.set_word(this.wrapping_add(8), capacity, 0x2817c);
    Ok(capacity)
}

/// ArealMap.dll RVA 0x4990, with the area-reference grow slot at 0x28140.
pub fn set_area_ref_size_4990(
    heap: &mut Heap,
    this: u32,
    size: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<u32, [u32; 6]> {
    set_array_size_4990(heap, this, size, |heap, this, size| {
        assert_eq!(
            heap.word(this, 0x49a1),
            call.image.wrapping_add(0x39ae4),
            "ArealMap.dll RVA 0x49a7: unsupported area-reference vtable"
        );
        grow_area_refs_28140(heap, this, size, call, memory)
    })
}

/// ArealMap.dll RVA 0x2af20. Allocate, copy the prefix and insertion and
/// suffix, delete the old storage, and publish the replacement slot.
#[allow(clippy::too_many_arguments)]
fn insert_storage_2af20(
    heap: &mut Heap,
    slot: u32,
    size: u32,
    source: u32,
    count: u32,
    mut position: u32,
    step: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<(), [u32; 6]> {
    if (position as i32) < 0 {
        if (size as i32) < 0 {
            return Err(throw(heap, call, 3, 0x3d2a8));
        }
        position = size;
    } else if (position as i32) > (size as i32) {
        return Err(throw(heap, call, 3, 0x3d2a8));
    }
    if (count as i32) < 1 {
        return Ok(());
    }
    let end = size.wrapping_add(count);
    let capacity = end.wrapping_add(step);
    let data = memory.allocate(heap, capacity.wrapping_mul(8), 0x2af79);
    if data == 0 {
        return Err(throw(heap, call, 8, 0x3d2a8));
    }
    if (capacity.wrapping_sub(1) as i32) >= 0 {
        for i in 0..capacity {
            let at = data.wrapping_add(i.wrapping_mul(8));
            heap.bytes_mut(at, 0x2af9b)[..2].copy_from_slice(&0xfff0u16.to_le_bytes());
            heap.bytes_mut(at.wrapping_add(2), 0x2afa0)[..2]
                .copy_from_slice(&0xffffu16.to_le_bytes());
            write(heap, at.wrapping_add(4), u32::MAX, 0x2afa4);
        }
    }
    if (position as i32) > 0 {
        let old = heap.word(slot, 0x2afb9);
        for i in 0..position {
            let offset = i.wrapping_mul(8);
            copy_pair(
                heap,
                old.wrapping_add(offset),
                data.wrapping_add(offset),
                [(0x2afbd, 0x2afc0), (0x2afc2, 0x2afc6)],
            );
        }
    }
    let tail = position.wrapping_add(count);
    if source != 0 && (position as i32) < (tail as i32) {
        let dest = data.wrapping_add(position.wrapping_mul(8));
        let words = tail.wrapping_sub(position).wrapping_mul(2) & 0x3fff_fffe;
        for i in 0..words {
            let offset = i.wrapping_mul(4);
            let value = read(heap, source.wrapping_add(offset), 0x2aff7);
            write(heap, dest.wrapping_add(offset), value, 0x2aff7);
        }
    }
    if (tail as i32) < (end as i32) {
        let old = heap.word(slot, 0x2b019);
        let mut from = old.wrapping_add(position.wrapping_mul(8));
        let mut to = data.wrapping_add(tail.wrapping_mul(8));
        for _ in 0..end.wrapping_sub(tail) {
            copy_pair(heap, from, to, [(0x2b020, 0x2b025), (0x2b027, 0x2b02a)]);
            from = from.wrapping_add(8);
            to = to.wrapping_add(8);
        }
    }
    let old = heap.word(slot, 0x2b033);
    if old != 0 {
        memory.delete(heap, old, 0x2b03a);
    }
    heap.set_word(slot, data, 0x2b042);
    Ok(())
}

/// ArealMap.dll RVA 0x28190. Insert pairs into the area-reference array.
#[allow(clippy::too_many_arguments)]
pub fn insert_area_refs_28190(
    heap: &mut Heap,
    this: u32,
    source: u32,
    count: u32,
    mut position: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<u32, [u32; 6]> {
    if (position as i32) < 0 {
        position = heap.word(this.wrapping_add(4), 0x281a6);
    }
    let size = heap.word(this.wrapping_add(4), 0x281a9);
    if (position as i32) > (size as i32) {
        return Err(throw(heap, call, 3, 0x3d23c));
    }
    let capacity = heap.word(this.wrapping_add(8), 0x281d6);
    let new_size = size.wrapping_add(count);
    if (new_size as i32) > (capacity as i32) {
        let step = heap.word(this.wrapping_add(0x10), 0x28243);
        insert_storage_2af20(
            heap,
            this.wrapping_add(0xc),
            size,
            source,
            count,
            position,
            step,
            call,
            memory,
        )?;
        let size = heap.word(this.wrapping_add(4), 0x2825b).wrapping_add(count);
        heap.set_word(this.wrapping_add(4), size, 0x28262);
        let capacity = heap
            .word(this.wrapping_add(0x10), 0x28267)
            .wrapping_add(size);
        heap.set_word(this.wrapping_add(8), capacity, 0x2826c);
        return Ok(size);
    }
    let mut index = size.wrapping_sub(1);
    if (index as i32) >= (position as i32) {
        let data = heap.word(this.wrapping_add(0xc), 0x281e9);
        loop {
            let from = data.wrapping_add(index.wrapping_mul(8));
            let to = data.wrapping_add(index.wrapping_add(count).wrapping_mul(8));
            copy_pair(heap, from, to, [(0x281f9, 0x281fe), (0x28200, 0x28203)]);
            if index == position {
                break;
            }
            index = index.wrapping_sub(1);
        }
    }
    if source != 0 && (count as i32) > 0 {
        let data = heap.word(this.wrapping_add(0xc), 0x28220);
        let dest = data.wrapping_add(position.wrapping_mul(8));
        for i in 0..((count & 0x1fff_ffff) << 1) {
            let offset = i.wrapping_mul(4);
            let value = read(heap, source.wrapping_add(offset), 0x28232);
            write(heap, dest.wrapping_add(offset), value, 0x28232);
        }
    }
    heap.set_word(this.wrapping_add(4), new_size, 0x28235);
    Ok(source)
}

#[cfg(test)]
mod tests;
