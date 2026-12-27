//! The two vector owners constructed by Behavior's +0x20660.

use super::super::copy::{read, write};
use super::{reset_pair_e5b0, VectorDispatch};
use crate::{behavior::log::LogError, ngi32::driver::Heap, X87Stack};

/// Addresses of the image and the temporary exception object in the caller's
/// frame. The latter is used only on the native error paths.
#[derive(Clone, Copy)]
pub struct VectorCall {
    pub image: u32,
    pub temporary: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VectorError {
    Dispatch(LogError),
    Exception([u32; 6]),
}

impl From<LogError> for VectorError {
    fn from(error: LogError) -> Self {
        Self::Dispatch(error)
    }
}

/// Original allocation, deletion, and an unknown virtual resize method.
/// All calls share the caller's memory and x87 state.
pub trait VectorMemory: VectorDispatch {
    fn allocate(&mut self, heap: &mut Heap, stack: &mut X87Stack, bytes: u32, site: u32) -> u32;
    fn free(&mut self, heap: &mut Heap, stack: &mut X87Stack, address: u32, site: u32);
    fn resize(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        receiver: u32,
        method: u32,
        size: u32,
        site: u32,
    ) -> Result<u32, LogError>;
}

fn byte_write(heap: &mut Heap, address: u32, value: u8, site: u32) {
    if let Err(address) = heap.try_store_u8(address, value) {
        panic!("Behavior.dll RVA {site:#x}: write to unmapped address {address:#x}");
    }
}

fn word_write(heap: &mut Heap, address: u32, value: u16, site: u32) {
    for offset in 0..2 {
        let at = address.checked_add(offset).unwrap_or(0);
        if at == 0 || !heap.is_writable(at) {
            panic!("Behavior.dll RVA {site:#x}: write to unmapped address {at:#x}");
        }
    }
    for (offset, byte) in value.to_le_bytes().into_iter().enumerate() {
        byte_write(heap, address + offset as u32, byte, site);
    }
}

fn throw(heap: &mut Heap, call: VectorCall, code: u32, text: u32) -> VectorError {
    // +45780 constructs the fixed-size exception message on the stack.
    let temp = call.temporary;
    write(heap, temp, call.image.wrapping_add(0x5a068), 0x45789);
    for offset in (8..260).step_by(4) {
        write(heap, temp.wrapping_add(offset), 0, 0x45796);
    }
    word_write(heap, temp.wrapping_add(260), 0, 0x45798);
    byte_write(heap, temp.wrapping_add(262), 0, 0x4579a);
    write(heap, temp.wrapping_add(4), code, 0x457a3);
    for offset in 0..255 {
        let value = heap.byte(call.image.wrapping_add(text).wrapping_add(offset), 0x457ac);
        if value == 0 {
            break;
        }
        byte_write(heap, temp.wrapping_add(8 + offset), value, 0x457b3);
    }
    let mut record = [0; 6];
    fparkan_binary::behavior::cxx_throw_exception(
        temp,
        call.image.wrapping_add(0x5a878),
        |code, flags, count, info| record = [code, flags, count, info[0], info[1], info[2]],
    );
    VectorError::Exception(record)
}

/// Behavior.dll +0x11870 allocates and initializes 16-byte records, then
/// optionally copies a source record for each entry.
pub fn allocate_records_11870(
    heap: &mut Heap,
    stack: &mut X87Stack,
    slot: u32,
    count: u32,
    source: u32,
    call: VectorCall,
    memory: &mut impl VectorMemory,
) -> Result<(), VectorError> {
    if read(heap, slot, 0x1187e) != 0 {
        return Err(throw(heap, call, 9, 0x5d2ec));
    }
    if (count as i32) <= 0 {
        return Ok(());
    }
    let base = memory.allocate(heap, stack, count.wrapping_shl(4), 0x118b1);
    if base != 0 {
        for index in 0..count {
            let row = base.wrapping_add(index.wrapping_mul(16));
            for (offset, value, site) in [
                (0, 1, 0x118d0),
                (4, u32::MAX, 0x118d3),
                (8, u32::MAX, 0x118d6),
                (12, u32::MAX, 0x118d8),
            ] {
                write(heap, row.wrapping_add(offset), value, site);
            }
        }
    }
    write(heap, slot, base, 0x118e7);
    if base == 0 {
        return Err(throw(heap, call, 8, 0x5d2d4));
    }
    if source != 0 {
        for index in 0..count {
            let dst = base.wrapping_add(index.wrapping_mul(16));
            for (offset, load, store) in [
                (0, 0x11924, 0x11926),
                (4, 0x11928, 0x1192b),
                (8, 0x1192e, 0x11931),
                (12, 0x11934, 0x11937),
            ] {
                let value = read(heap, source.wrapping_add(offset), load);
                write(heap, dst.wrapping_add(offset), value, store);
            }
        }
    }
    Ok(())
}

/// Behavior.dll +0xe7a0 replaces the 16-byte record buffer.
pub fn resize_records_e7a0(
    heap: &mut Heap,
    stack: &mut X87Stack,
    this: u32,
    size: u32,
    call: VectorCall,
    memory: &mut impl VectorMemory,
) -> Result<u32, VectorError> {
    let slot = this.wrapping_add(0xc);
    let old = read(heap, slot, 0xe7a7);
    if old != 0 {
        memory.free(heap, stack, old, 0xe7b2);
    }
    write(heap, slot, 0, 0xe7ba);
    let step = read(heap, this.wrapping_add(0x10), 0xe7bc);
    write(heap, this.wrapping_add(8), 0, 0xe7bf);
    write(heap, this.wrapping_add(4), 0, 0xe7c2);
    allocate_records_11870(heap, stack, slot, step.wrapping_add(size), 0, call, memory)?;
    let step = read(heap, this.wrapping_add(0x10), 0xe7d3);
    write(heap, this.wrapping_add(4), size, 0xe7d6);
    let capacity = step.wrapping_add(size);
    write(heap, this.wrapping_add(8), capacity, 0xe7dc);
    Ok(capacity)
}

/// Behavior.dll +0x101e0 replaces the DWORD buffer.
pub fn resize_words_101e0(
    heap: &mut Heap,
    stack: &mut X87Stack,
    this: u32,
    size: u32,
    call: VectorCall,
    memory: &mut impl VectorMemory,
) -> Result<u32, VectorError> {
    let slot = this.wrapping_add(0xc);
    let old = read(heap, slot, 0x101ea);
    if old != 0 {
        memory.free(heap, stack, old, 0x101f2);
    }
    write(heap, slot, 0, 0x10201);
    let step = read(heap, this.wrapping_add(0x10), 0x10208);
    write(heap, this.wrapping_add(8), 0, 0x1020b);
    write(heap, this.wrapping_add(4), 0, 0x10212);
    let ptr = read(heap, slot, 0x10219);
    if ptr != 0 {
        return Err(throw(heap, call, 9, 0x5d2ec));
    }
    let capacity = step.wrapping_add(size);
    if (capacity as i32) > 0 {
        let base = memory.allocate(heap, stack, capacity.wrapping_shl(2), 0x1024d);
        write(heap, slot, base, 0x10255);
        if base == 0 {
            return Err(throw(heap, call, 8, 0x5d2d4));
        }
    }
    let step = read(heap, this.wrapping_add(0x10), 0x1027b);
    write(heap, this.wrapping_add(4), size, 0x1027e);
    let capacity = step.wrapping_add(size);
    write(heap, this.wrapping_add(8), capacity, 0x10283);
    Ok(capacity)
}

fn resize_virtual(
    heap: &mut Heap,
    stack: &mut X87Stack,
    this: u32,
    table: u32,
    size: u32,
    site: u32,
    call: VectorCall,
    memory: &mut impl VectorMemory,
) -> Result<u32, VectorError> {
    let method = read(heap, table.wrapping_add(8), site);
    if method == call.image.wrapping_add(0xe7a0) {
        resize_records_e7a0(heap, stack, this, size, call, memory)
    } else if method == call.image.wrapping_add(0x101e0) {
        resize_words_101e0(heap, stack, this, size, call, memory)
    } else {
        Ok(memory.resize(heap, stack, this, method, size, site)?)
    }
}

pub(in crate::behavior::construct) fn destroy_vector(
    heap: &mut Heap,
    stack: &mut X87Stack,
    this: u32,
    table: u32,
    site: u32,
    memory: &mut impl VectorMemory,
) {
    write(heap, this, table, site + 3);
    let data = read(heap, this.wrapping_add(0xc), site + 9);
    if data != 0 {
        memory.free(heap, stack, data, site + 0x11);
    }
    for (offset, ip) in [(12, 0x19), (8, 0x20), (4, 0x27)] {
        write(heap, this.wrapping_add(offset), 0, site + ip);
    }
}

/// Behavior.dll +0x20660 constructs the paired vectors and their first record.
pub fn construct_vectors_20660(
    heap: &mut Heap,
    stack: &mut X87Stack,
    this: u32,
    call: VectorCall,
    memory: &mut impl VectorMemory,
) -> Result<u32, VectorError> {
    let first = this.wrapping_add(8);
    let second = this.wrapping_add(0x1c);
    for (object, table, sites) in [
        (
            first,
            0x59674,
            [0x20691, 0x20694, 0x20697, 0x2069a, 0x2069d],
        ),
        (
            second,
            0x59618,
            [0x206aa, 0x206ad, 0x206b0, 0x206b3, 0x206b6],
        ),
    ] {
        for ((offset, value), site) in [
            (4, 0),
            (8, 0),
            (12, 0),
            (16, 16),
            (0, call.image.wrapping_add(table)),
        ]
        .into_iter()
        .zip(sites)
        {
            write(heap, object.wrapping_add(offset), value, site);
        }
    }
    let pair = this.wrapping_add(4);
    write(heap, pair, call.image.wrapping_add(0x5968c), 0x206c3);
    let result = (|| -> Result<(), VectorError> {
        let method = read(heap, call.image.wrapping_add(0x59694), 0x206c9);
        if method == call.image.wrapping_add(0xe5b0) {
            reset_pair_e5b0(heap, stack, pair, call.image, memory)?;
        } else {
            memory.call(heap, stack, pair, method, 0x10, 0x206c9)?;
        }
        for (object, load1, call1, clear, load2, step, call2) in [
            (first, 0x206cf, 0x206d8, 0x206db, 0x206de, 0x206e4, 0x206eb),
            (second, 0x206ee, 0x206f7, 0x206fa, 0x206fd, 0x20703, 0x2070a),
        ] {
            let table = read(heap, object, load1);
            resize_virtual(heap, stack, object, table, 0x80, call1, call, memory)?;
            write(heap, object.wrapping_add(4), 0, clear);
            let table = read(heap, object, load2);
            write(heap, object.wrapping_add(0x10), 0x40, step);
            resize_virtual(heap, stack, object, table, 1, call2, call, memory)?;
        }
        let data = read(heap, first.wrapping_add(0xc), 0x2070d);
        for (offset, value, site) in [
            (0, 1, 0x20715),
            (4, u32::MAX, 0x2071b),
            (8, u32::MAX, 0x2071e),
            (12, u32::MAX, 0x20721),
        ] {
            write(heap, data.wrapping_add(offset), value, site);
        }
        write(heap, pair, call.image.wrapping_add(0x598a0), 0x2072c);
        write(heap, this, call.image.wrapping_add(0x59698), 0x20733);
        Ok(())
    })();
    if let Err(error @ VectorError::Exception(_)) = result {
        // +57cbb then +57cb0 unwind the completed members in reverse order.
        destroy_vector(
            heap,
            stack,
            second,
            call.image.wrapping_add(0x59618),
            0x20e80,
            memory,
        );
        destroy_vector(
            heap,
            stack,
            first,
            call.image.wrapping_add(0x59674),
            0xe580,
            memory,
        );
        return Err(error);
    }
    result?;
    Ok(this)
}

#[cfg(test)]
mod tests;
