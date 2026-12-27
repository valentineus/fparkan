//! ArealMap's two arrays of player-indexed system rows.

use super::player_rows::{set_array_size_4990, throw, PlayerRowCall, PlayerRowMemory};
use crate::ngi32::driver::Heap;
use fparkan_binary::crt::eh_vector_destructor_iterator;

/// ArealMap.dll RVA 0x2c890. Initialize a 0x14-byte system row.
pub fn construct_system_row_2c890(heap: &mut Heap, this: u32, image: u32) -> u32 {
    for (offset, rva) in [(4, 0x2c894), (8, 0x2c897), (0xc, 0x2c89a)] {
        heap.set_word(this.wrapping_add(offset), 0, rva);
    }
    heap.set_word(this.wrapping_add(0x10), 16, 0x2c89d);
    heap.set_word(this, image.wrapping_add(0x392dc), 0x2c8a4);
    this
}

fn row_vtable(heap: &Heap, row: u32, image: u32, site: u32) {
    assert_eq!(
        heap.word(row, site),
        image.wrapping_add(0x392dc),
        "ArealMap.dll RVA {site:#x}: unsupported system-row vtable"
    );
}

/// ArealMap.dll RVA 0x54a0. Replace the row's 16-byte records.
pub fn grow_system_row_54a0(
    heap: &mut Heap,
    this: u32,
    size: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<u32, [u32; 6]> {
    let old = heap.word(this.wrapping_add(0xc), 0x54aa);
    if old != 0 {
        memory.delete(heap, old, 0x54b2);
    }
    heap.set_word(this.wrapping_add(0xc), 0, 0x54c1);
    let capacity = heap
        .word(this.wrapping_add(0x10), 0x54c8)
        .wrapping_add(size);
    heap.set_word(this.wrapping_add(8), 0, 0x54cb);
    heap.set_word(this.wrapping_add(4), 0, 0x54d2);
    if heap.word(this.wrapping_add(0xc), 0x54d9) != 0 {
        return Err(throw(heap, call, 9, 0x3d27c));
    }
    let eax = if (capacity as i32) > 0 {
        let data = memory.allocate(heap, capacity.wrapping_mul(16), 0x5509);
        heap.set_word(this.wrapping_add(0xc), data, 0x5511);
        if data == 0 {
            return Err(throw(heap, call, 8, 0x3d264));
        }
        data
    } else {
        capacity
    };
    let capacity = heap
        .word(this.wrapping_add(0x10), 0x5537)
        .wrapping_add(size);
    heap.set_word(this.wrapping_add(4), size, 0x553a);
    heap.set_word(this.wrapping_add(8), capacity, 0x553f);
    Ok(eax)
}

/// ArealMap.dll RVA 0x4990, with the system row's +0x54a0 grow slot.
pub fn set_system_row_size_4990(
    heap: &mut Heap,
    this: u32,
    size: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<u32, [u32; 6]> {
    set_array_size_4990(heap, this, size, |heap, this, size| {
        row_vtable(heap, this, call.image, 0x49a1);
        grow_system_row_54a0(heap, this, size, call, memory)
    })
}

/// ArealMap.dll RVA 0x5470. Destroy one system row.
fn destroy_system_row_5470(
    heap: &mut Heap,
    this: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) {
    heap.set_word(this, call.image.wrapping_add(0x392dc), 0x5473);
    let data = heap.word(this.wrapping_add(0xc), 0x5479);
    if data != 0 {
        memory.delete(heap, data, 0x5481);
    }
    for (offset, rva) in [(0xc, 0x5489), (8, 0x5490), (4, 0x5497)] {
        heap.set_word(this.wrapping_add(offset), 0, rva);
    }
}

/// ArealMap.dll RVA 0x5400. Delete a row or a cookie-prefixed vector.
pub fn delete_system_rows_5400(
    heap: &mut Heap,
    this: u32,
    flags: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> u32 {
    if flags & 2 != 0 {
        let base = this.wrapping_sub(4);
        let count = heap.word(base, 0x540e);
        let mut state = (heap, memory);
        eh_vector_destructor_iterator(this, 0x14, count, &mut state, |(heap, memory), row| {
            destroy_system_row_5470(heap, row, call, *memory);
        });
        if flags & 1 != 0 {
            state.1.delete(state.0, base, 0x5428);
        }
        base
    } else {
        heap.set_word(this, call.image.wrapping_add(0x392dc), 0x5438);
        let data = heap.word(this.wrapping_add(0xc), 0x543e);
        if data != 0 {
            memory.delete(heap, data, 0x5448);
        }
        for (offset, rva) in [(0xc, 0x5450), (8, 0x5453), (4, 0x5459)] {
            heap.set_word(this.wrapping_add(offset), 0, rva);
        }
        if flags & 1 != 0 {
            memory.delete(heap, this, 0x545f);
        }
        this
    }
}

/// ArealMap.dll RVA 0x2c0a0. Allocate system rows and optionally copy a source row.
fn build_system_rows_2c0a0(
    heap: &mut Heap,
    slot: u32,
    count: u32,
    source: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<u32, [u32; 6]> {
    if heap.word(slot, 0x2c0c3) != 0 {
        return Err(throw(heap, call, 9, 0x3d27c));
    }
    if (count as i32) <= 0 {
        // The prologue left the previous SEH-chain head in EAX.
        return Ok(call.seh);
    }
    let base = memory.allocate(heap, count.wrapping_mul(0x14).wrapping_add(4), 0x2c0fa);
    let first = if base == 0 {
        0
    } else {
        heap.set_word(base, count, 0x2c126);
        let first = base.wrapping_add(4);
        for index in 0..count {
            construct_system_row_2c890(
                heap,
                first.wrapping_add(index.wrapping_mul(0x14)),
                call.image,
            );
        }
        first
    };
    heap.set_word(slot, first, 0x2c13e);
    if first == 0 {
        return Err(throw(heap, call, 8, 0x3d264));
    }
    if source == 0 {
        // The vector constructor iterator leaves its final counter in EAX.
        return Ok(count);
    }
    for index in 0..count {
        let row = first.wrapping_add(index.wrapping_mul(0x14));
        let step = heap.word(source.wrapping_add(0x10), 0x2c17a);
        row_vtable(heap, row, call.image, 0x2c17d);
        heap.set_word(row.wrapping_add(0x10), step, 0x2c17f);
        let size = heap.word(source.wrapping_add(4), 0x2c182);
        set_system_row_size_4990(heap, row, size, call, memory)?;
        let size = heap.word(row.wrapping_add(4), 0x2c18b);
        if (size as i32) > 0 {
            let to = heap.word(row.wrapping_add(0xc), 0x2c192);
            let from = heap.word(source.wrapping_add(0xc), 0x2c195);
            for word in 0..(size & 0x0fff_ffff).wrapping_shl(2) {
                let offset = word.wrapping_mul(4);
                let value = heap.word(from.wrapping_add(offset), 0x2c1a1);
                heap.set_word(to.wrapping_add(offset), value, 0x2c1a1);
            }
        }
    }
    // The final copy-loop counter reaches zero.
    Ok(0)
}

fn delete_row_vector(
    heap: &mut Heap,
    data: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
    site: u32,
) {
    if data != 0 {
        row_vtable(heap, data, call.image, site);
        delete_system_rows_5400(heap, data, 3, call, memory);
    }
}

/// ArealMap.dll RVA 0x2bc10. Replace the embedded array with count + step rows.
fn replace_system_rows_2bc10(
    heap: &mut Heap,
    this: u32,
    count: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<u32, [u32; 6]> {
    let slot = this.wrapping_add(0xc);
    let old = heap.word(slot, 0x2bc14);
    delete_row_vector(heap, old, call, memory, 0x2bc21);
    heap.set_word(slot, 0, 0x2bc27);
    let capacity = heap
        .word(this.wrapping_add(0x10), 0x2bc29)
        .wrapping_add(count);
    heap.set_word(this.wrapping_add(8), 0, 0x2bc2c);
    heap.set_word(this.wrapping_add(4), 0, 0x2bc2f);
    let eax = build_system_rows_2c0a0(heap, slot, capacity, 0, call, memory)?;
    let capacity = heap
        .word(this.wrapping_add(0x10), 0x2bc40)
        .wrapping_add(count);
    heap.set_word(this.wrapping_add(4), count, 0x2bc43);
    heap.set_word(this.wrapping_add(8), capacity, 0x2bc49);
    Ok(eax)
}

/// ArealMap.dll RVA 0x2bb10. Unwind one embedded array.
fn clear_system_rows_2bb10(
    heap: &mut Heap,
    this: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) {
    heap.set_word(this, call.image.wrapping_add(0x39ba8), 0x2bb13);
    let data = heap.word(this.wrapping_add(0xc), 0x2bb19);
    delete_row_vector(heap, data, call, memory, 0x2bb20);
    for (offset, rva) in [(0xc, 0x2bb26), (8, 0x2bb2d), (4, 0x2bb34)] {
        heap.set_word(this.wrapping_add(offset), 0, rva);
    }
}

/// ArealMap.dll RVA 0x2b0c0. Construct both arrays and publish the net-player tag.
pub fn construct_system_rows_2b0c0(
    heap: &mut Heap,
    this: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
    get_net_player_num: impl FnOnce() -> u32,
) -> Result<u32, [u32; 6]> {
    let first = this.wrapping_add(4);
    let second = this.wrapping_add(0x18);
    for (group, rvas) in [
        (first, [0x2b0ec, 0x2b0ef, 0x2b0f2, 0x2b0f5, 0x2b0f8]),
        (second, [0x2b105, 0x2b108, 0x2b10b, 0x2b10e, 0x2b111]),
    ] {
        for ((offset, value), rva) in [
            (4, 0),
            (8, 0),
            (0xc, 0),
            (0x10, 16),
            (0, call.image.wrapping_add(0x39ba8)),
        ]
        .into_iter()
        .zip(rvas)
        {
            heap.set_word(group.wrapping_add(offset), value, rva);
        }
    }
    heap.set_word(this, call.image.wrapping_add(0x39ba4), 0x2b120);
    heap.set_word(first.wrapping_add(0x10), 1, 0x2b126);
    let result = (|| {
        for (group, count, site, step_site, clear_site) in [
            (first, 32, 0x2b117, 0x2b13b, 0x2b150),
            (second, 128, 0x2b15d, 0x2b178, 0x2b188),
        ] {
            if group == second {
                heap.set_word(second.wrapping_add(0x10), 1, 0x2b166);
            }
            assert_eq!(
                heap.word(group, site),
                call.image.wrapping_add(0x39ba8),
                "ArealMap.dll RVA {site:#x}: unsupported system-array vtable"
            );
            replace_system_rows_2bc10(heap, group, count, call, memory)?;
            let mut row = heap.word(
                group.wrapping_add(0xc),
                if group == first { 0x2b130 } else { 0x2b170 },
            );
            for _ in 0..count {
                heap.set_word(row.wrapping_add(0x10), 4, step_site);
                row_vtable(
                    heap,
                    row,
                    call.image,
                    if group == first { 0x2b142 } else { 0x2b17f },
                );
                grow_system_row_54a0(heap, row, 4, call, memory)?;
                heap.set_word(row.wrapping_add(4), 0, clear_site);
                row = row.wrapping_add(0x14);
            }
        }
        Ok(())
    })();
    if let Err(error) = result {
        // The constructor's EH map unwinds the second embedded array first.
        clear_system_rows_2bb10(heap, second, call, memory);
        clear_system_rows_2bb10(heap, first, call, memory);
        return Err(error);
    }
    for (offset, value, rva) in [
        (0x2c, 31, 0x2b191),
        (0x30, 127, 0x2b198),
        (0x34, 0, 0x2b19f),
        (0x38, 0, 0x2b1a2),
    ] {
        heap.set_word(this.wrapping_add(offset), value, rva);
    }
    let player = get_net_player_num();
    heap.set_word(this.wrapping_add(0x3c), (player & 0x7f) << 24, 0x2b1b4);
    Ok(this)
}

/// ArealMap.dll RVA 0x2b1d0. Release the second vector, then the first.
pub fn destroy_system_rows_2b1d0(
    heap: &mut Heap,
    this: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> u32 {
    heap.set_word(this, call.image.wrapping_add(0x39ba4), 0x2b1ee);
    heap.set_word(
        this.wrapping_add(0x18),
        call.image.wrapping_add(0x39ba8),
        0x2b1f4,
    );
    let second = heap.word(this.wrapping_add(0x24), 0x2b1fb);
    delete_row_vector(heap, second, call, memory, 0x2b208);
    for (offset, rva) in [(0x24, 0x2b20e), (0x20, 0x2b211), (0x1c, 0x2b214)] {
        heap.set_word(this.wrapping_add(offset), 0, rva);
    }
    heap.set_word(
        this.wrapping_add(4),
        call.image.wrapping_add(0x39ba8),
        0x2b217,
    );
    let first = heap.word(this.wrapping_add(0x10), 0x2b21e);
    delete_row_vector(heap, first, call, memory, 0x2b22d);
    for (offset, rva) in [(0x10, 0x2b237), (0xc, 0x2b23a), (8, 0x2b23d)] {
        heap.set_word(this.wrapping_add(offset), 0, rva);
    }
    if first != 0 {
        first.wrapping_sub(4)
    } else if second != 0 {
        second.wrapping_sub(4)
    } else {
        call.seh
    }
}

#[cfg(test)]
mod tests;
