//! ArealMap's 16-byte system-area buffers and inline descriptors.

use super::exception_2c950;
use super::player_rows::{PlayerRowCall, PlayerRowMemory};
use crate::ngi32::driver::Heap;
use fparkan_binary::arealmap::cxx_throw_exception;

fn throw(heap: &mut Heap, call: PlayerRowCall, code: u32, message: u32) -> [u32; 6] {
    exception_2c950(heap, call.exception, code, call.image.wrapping_add(message));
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

/// ArealMap.dll RVA 0x4d10. Allocate and optionally repeat one 16-byte source.
pub fn allocate_system_area_buffer_4d10(
    heap: &mut Heap,
    slot: u32,
    count: u32,
    source: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<u32, [u32; 6]> {
    if heap.word(slot, 0x4d1e) != 0 {
        return Err(throw(heap, call, 9, 0x3d27c));
    }
    if (count as i32) <= 0 {
        return Ok(0);
    }
    let base = memory.allocate(heap, count.wrapping_shl(4), 0x4d55);
    if base != 0 {
        for index in 0..count {
            let row = base.wrapping_add(index.wrapping_mul(16));
            heap.bytes_mut(row, 0x4d7b)[..2].copy_from_slice(&0xfff0u16.to_le_bytes());
            heap.bytes_mut(row.wrapping_add(2), 0x4d7f)[..2]
                .copy_from_slice(&0xffffu16.to_le_bytes());
            heap.bytes_mut(row.wrapping_add(4), 0x4d83)[..4]
                .copy_from_slice(&u32::MAX.to_le_bytes());
            heap.bytes_mut(row.wrapping_add(8), 0x4d89)[..4]
                .copy_from_slice(&0x0000ffffu32.to_le_bytes());
            heap.bytes_mut(row.wrapping_add(12), 0x4d8c)[..4]
                .copy_from_slice(&0x6753c21cu32.to_le_bytes());
        }
    }
    heap.set_word(slot, base, 0x4d9f);
    if base == 0 {
        return Err(throw(heap, call, 8, 0x3d264));
    }
    if source == 0 {
        return Ok(base);
    }
    let mut destination = base;
    for _ in 0..count {
        for (offset, read, write) in [
            (0, 0x4ddb, 0x4ddd),
            (4, 0x4ddf, 0x4de2),
            (8, 0x4de5, 0x4de8),
            (12, 0x4deb, 0x4dee),
        ] {
            let value: [u8; 4] = heap.bytes(source.wrapping_add(offset), read)[..4]
                .try_into()
                .expect("four source bytes");
            heap.bytes_mut(destination.wrapping_add(offset), write)[..4].copy_from_slice(&value);
        }
        destination = destination.wrapping_add(16);
    }
    Ok(destination)
}

/// ArealMap.dll RVA 0x4940. Replace a 16-byte buffer, retaining the step.
pub fn replace_system_area_buffer_4940(
    heap: &mut Heap,
    this: u32,
    size: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<u32, [u32; 6]> {
    let slot = this.wrapping_add(0x0c);
    let old = heap.word(slot, 0x4947);
    if old != 0 {
        memory.delete(heap, old, 0x4952);
    }
    heap.set_word(slot, 0, 0x495a);
    let step = heap.word(this.wrapping_add(0x10), 0x495c);
    heap.set_word(this.wrapping_add(8), 0, 0x495f);
    heap.set_word(this.wrapping_add(4), 0, 0x4962);
    allocate_system_area_buffer_4d10(heap, slot, step.wrapping_add(size), 0, call, memory)?;
    let step = heap.word(this.wrapping_add(0x10), 0x4973);
    heap.set_word(this.wrapping_add(4), size, 0x4976);
    let capacity = step.wrapping_add(size);
    heap.set_word(this.wrapping_add(8), capacity, 0x497c);
    Ok(capacity)
}

fn delete_descriptor(
    heap: &mut Heap,
    this: u32,
    flags: u32,
    image: u32,
    table: u32,
    entry: u32,
    memory: &mut impl PlayerRowMemory,
) -> u32 {
    heap.set_word(this, image.wrapping_add(table), entry + 3);
    let data = heap.word(this.wrapping_add(0x0c), entry + 9);
    if data != 0 {
        memory.delete(heap, data, entry + 0x11);
    }
    heap.set_word(this.wrapping_add(0x0c), 0, entry + 0x1d);
    heap.set_word(this.wrapping_add(8), 0, entry + 0x26);
    heap.set_word(this.wrapping_add(4), 0, entry + 0x2d);
    if flags & 1 != 0 {
        memory.delete(heap, this, entry + 0x37);
    }
    this
}

/// ArealMap.dll RVA 0x4280. Release the primary 16-byte descriptor.
pub fn delete_system_area_buffer_4280(
    heap: &mut Heap,
    this: u32,
    flags: u32,
    image: u32,
    memory: &mut impl PlayerRowMemory,
) -> u32 {
    delete_descriptor(heap, this, flags, image, 0x392a8, 0x4280, memory)
}

/// ArealMap.dll RVA 0x6350. Release the secondary 16-byte descriptor.
pub fn delete_system_area_buffer_6350(
    heap: &mut Heap,
    this: u32,
    flags: u32,
    image: u32,
    memory: &mut impl PlayerRowMemory,
) -> u32 {
    delete_descriptor(heap, this, flags, image, 0x39340, 0x6350, memory)
}

#[cfg(test)]
mod tests;
