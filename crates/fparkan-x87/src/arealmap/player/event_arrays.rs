use super::throw;
use crate::arealmap::arrays::player_rows::{set_array_size_4990, PlayerRowCall, PlayerRowMemory};
use crate::ngi32::driver::Heap;
use fparkan_binary::crt::{eh_vector_constructor_iterator, eh_vector_destructor_iterator};

/// ArealMap.dll RVA 0x2ad0. Initialize one 0x54-byte event row.
pub fn construct_event_row_2ad0(heap: &mut Heap, this: u32, image: u32) -> u32 {
    for i in 0..10u32 {
        heap.set_word(this.wrapping_add(4 + i * 4), 0, 0x2ad9 + i * 3);
    }
    for (offset, value, site) in [
        (0x30, 0, 0x2af7),
        (0x34, 0, 0x2afa),
        (0x38, 0, 0x2afd),
        (0x3c, 16, 0x2b00),
        (0x2c, image.wrapping_add(0x3920c), 0x2b03),
        (0x44, 0, 0x2b0a),
        (0x48, 0, 0x2b0d),
        (0x4c, 0, 0x2b10),
        (0x50, 16, 0x2b13),
        (0x40, image.wrapping_add(0x391f4), 0x2b16),
        (0, image.wrapping_add(0x391ec), 0x2b1d),
    ] {
        heap.set_word(this.wrapping_add(offset), value, site);
    }
    this
}

/// ArealMap.dll RVA 0x2b30. Clear the logical size of an array descriptor.
pub(in crate::arealmap) fn clear_array_2b30(heap: &mut Heap, this: u32) {
    heap.set_word(this.wrapping_add(4), 0, 0x2b30);
}

/// ArealMap.dll RVA 0x6d60. Clear both nested arrays in order.
pub fn clear_event_arrays_6d60(heap: &mut Heap, this: u32, image: u32) {
    assert_eq!(
        heap.word(this.wrapping_add(0x2c), 0x6d63),
        image.wrapping_add(0x3920c)
    );
    clear_array_2b30(heap, this.wrapping_add(0x2c));
    assert_eq!(
        heap.word(this.wrapping_add(0x40), 0x6d6c),
        image.wrapping_add(0x391f4)
    );
    clear_array_2b30(heap, this.wrapping_add(0x40));
}

/// ArealMap.dll RVA 0x2dd0. Destroy the event row's two owned buffers.
pub fn destroy_event_row_2dd0(
    heap: &mut Heap,
    this: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) {
    heap.set_word(this, call.image.wrapping_add(0x391ec), 0x2dee);
    clear_event_arrays_6d60(heap, this, call.image);
    heap.set_word(
        this.wrapping_add(0x40),
        call.image.wrapping_add(0x391f4),
        0x2e01,
    );
    let second = heap.word(this.wrapping_add(0x4c), 0x2e08);
    if second != 0 {
        memory.delete(heap, second, 0x2e16);
    }
    for (offset, site) in [(0x4c, 0x2e1e), (0x48, 0x2e21), (0x44, 0x2e24)] {
        heap.set_word(this.wrapping_add(offset), 0, site);
    }
    heap.set_word(
        this.wrapping_add(0x2c),
        call.image.wrapping_add(0x3920c),
        0x2e27,
    );
    let first = heap.word(this.wrapping_add(0x38), 0x2e2e);
    if first != 0 {
        memory.delete(heap, first, 0x2e3e);
    }
    for (offset, site) in [(0x38, 0x2e4a), (0x34, 0x2e4d), (0x30, 0x2e50)] {
        heap.set_word(this.wrapping_add(offset), 0, site);
    }
}

/// ArealMap.dll RVA 0x6c20. Destroy a row or a cookie-prefixed array of rows.
pub fn delete_event_rows_6c20(
    heap: &mut Heap,
    this: u32,
    flags: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> u32 {
    if flags & 2 != 0 {
        let base = this.wrapping_sub(4);
        let count = heap.word(base, 0x6c2d);
        eh_vector_destructor_iterator(this, 0x54, count, heap, |heap, row| {
            destroy_event_row_2dd0(heap, row, call, memory);
        });
        if flags & 1 != 0 {
            memory.delete(heap, base, 0x6c48);
        }
        base
    } else {
        destroy_event_row_2dd0(heap, this, call, memory);
        if flags & 1 != 0 {
            memory.delete(heap, this, 0x6c65);
        }
        this
    }
}

/// ArealMap.dll RVA 0x3040. Allocate 40-byte records and repeat the source record.
pub fn allocate_event_records_3040(
    heap: &mut Heap,
    slot: u32,
    count: u32,
    source: u32,
    eax_in: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<u32, [u32; 6]> {
    if heap.word(slot, 0x304d) != 0 {
        return Err(throw(heap, call, 9, 0x3d27c));
    }
    if (count as i32) <= 0 {
        return Ok(eax_in);
    }
    let base = memory.allocate(heap, count.wrapping_mul(40), 0x307c);
    heap.set_word(slot, base, 0x3084);
    if base == 0 {
        return Err(throw(heap, call, 8, 0x3d264));
    }
    let mut eax = base;
    if source != 0 {
        for _ in 0..count {
            for word in 0..10 {
                let value = heap.word(source.wrapping_add(word * 4), 0x30c7);
                heap.set_word(eax.wrapping_add(word * 4), value, 0x30c7);
            }
            eax = eax.wrapping_add(40);
        }
    }
    Ok(eax)
}

/// ArealMap.dll RVA 0x2be0. Replace the nested array of 40-byte records.
pub fn grow_event_records_2be0(
    heap: &mut Heap,
    this: u32,
    size: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<u32, [u32; 6]> {
    let old = heap.word(this.wrapping_add(12), 0x2be7);
    if old != 0 {
        memory.delete(heap, old, 0x2bf2);
    }
    heap.set_word(this.wrapping_add(12), 0, 0x2bfa);
    let count = heap.word(this.wrapping_add(16), 0x2bfc).wrapping_add(size);
    heap.set_word(this.wrapping_add(8), 0, 0x2bff);
    heap.set_word(this.wrapping_add(4), 0, 0x2c02);
    allocate_event_records_3040(heap, this.wrapping_add(12), count, 0, old, call, memory)?;
    let capacity = heap.word(this.wrapping_add(16), 0x2c13).wrapping_add(size);
    heap.set_word(this.wrapping_add(4), size, 0x2c16);
    heap.set_word(this.wrapping_add(8), capacity, 0x2c1c);
    Ok(capacity)
}

fn set_event_size(
    heap: &mut Heap,
    group: u32,
    size: u32,
    vtable: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<u32, [u32; 6]> {
    set_array_size_4990(heap, group, size, |heap, group, size| {
        assert_eq!(
            heap.word(group, 0x49a1),
            call.image.wrapping_add(vtable),
            "ArealMap.dll RVA 0x49a7: unsupported event-array vtable"
        );
        grow_event_records_2be0(heap, group, size, call, memory)
    })
}

/// ArealMap.dll RVA 0x2950. Construct event rows, optionally copying the first source.
pub fn build_event_rows_2950(
    heap: &mut Heap,
    slot: u32,
    count: u32,
    source: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<u32, [u32; 6]> {
    if heap.word(slot, 0x2973) != 0 {
        return Err(throw(heap, call, 9, 0x3d27c));
    }
    if (count as i32) <= 0 {
        return Ok(call.seh);
    }
    let base = memory.allocate(heap, count.wrapping_mul(0x54).wrapping_add(4), 0x29b3);
    let first = if base != 0 {
        heap.set_word(base, count, 0x29df);
        let first = base.wrapping_add(4);
        eh_vector_constructor_iterator(
            first,
            0x54,
            count,
            heap,
            |heap, row| {
                construct_event_row_2ad0(heap, row, call.image);
            },
            |heap, row| destroy_event_row_2dd0(heap, row, call, memory),
        );
        first
    } else {
        0
    };
    heap.set_word(slot, first, 0x29f7);
    if first == 0 {
        return Err(throw(heap, call, 8, 0x3d264));
    }
    if source == 0 {
        return Ok(count);
    }
    for i in 0..count {
        let row = first.wrapping_add(i.wrapping_mul(0x54));
        let step = heap.word(source.wrapping_add(0x3c), 0x2a36);
        for word in 0..10 {
            let value = heap.word(source.wrapping_add(4 + word * 4), 0x2a44);
            heap.set_word(row.wrapping_add(4 + word * 4), value, 0x2a44);
        }
        assert_eq!(
            heap.word(row.wrapping_add(0x2c), 0x2a49),
            call.image.wrapping_add(0x3920c)
        );
        heap.set_word(row.wrapping_add(0x3c), step, 0x2a4c);
        let size = heap.word(source.wrapping_add(0x30), 0x2a4f);
        set_event_size(heap, row.wrapping_add(0x2c), size, 0x3920c, call, memory)?;
        copy_event_records(
            heap, row, source, 0x30, 0x38, 0x2a56, 0x2a5c, 0x2a5f, 0x2a6b,
        );

        let step = heap.word(source.wrapping_add(0x50), 0x2a6d);
        assert_eq!(
            heap.word(row.wrapping_add(0x40), 0x2a70),
            call.image.wrapping_add(0x391f4)
        );
        heap.set_word(row.wrapping_add(0x50), step, 0x2a76);
        let size = heap.word(source.wrapping_add(0x44), 0x2a79);
        set_event_size(heap, row.wrapping_add(0x40), size, 0x391f4, call, memory)?;
        copy_event_records(
            heap, row, source, 0x44, 0x4c, 0x2a80, 0x2a87, 0x2a8a, 0x2a96,
        );
    }
    Ok(0)
}

#[allow(clippy::too_many_arguments)]
fn copy_event_records(
    heap: &mut Heap,
    row: u32,
    source: u32,
    size_offset: u32,
    data_offset: u32,
    size_site: u32,
    to_site: u32,
    from_site: u32,
    copy_site: u32,
) {
    let size = heap.word(row.wrapping_add(size_offset), size_site);
    if (size as i32) <= 0 {
        return;
    }
    let to = heap.word(row.wrapping_add(data_offset), to_site);
    let from = heap.word(source.wrapping_add(data_offset), from_site);
    let words = size.wrapping_mul(10) & 0x3fff_ffff;
    for word in 0..words {
        let offset = word.wrapping_mul(4);
        let value = heap.word(from.wrapping_add(offset), copy_site);
        heap.set_word(to.wrapping_add(offset), value, copy_site);
    }
}

/// ArealMap.dll RVA 0x2200. Delete and replace the event-row array.
pub fn replace_event_rows_2200(
    heap: &mut Heap,
    this: u32,
    size: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<u32, [u32; 6]> {
    let old = heap.word(this.wrapping_add(12), 0x2204);
    if old != 0 {
        assert_eq!(heap.word(old, 0x2211), call.image.wrapping_add(0x391ec));
        delete_event_rows_6c20(heap, old, 3, call, memory);
    }
    let slot = this.wrapping_add(12);
    heap.set_word(slot, 0, 0x2217);
    let count = heap.word(this.wrapping_add(16), 0x2219).wrapping_add(size);
    heap.set_word(this.wrapping_add(8), 0, 0x221c);
    heap.set_word(this.wrapping_add(4), 0, 0x221f);
    let eax = build_event_rows_2950(heap, slot, count, 0, call, memory)?;
    let capacity = heap.word(this.wrapping_add(16), 0x2230).wrapping_add(size);
    heap.set_word(this.wrapping_add(4), size, 0x2233);
    heap.set_word(this.wrapping_add(8), capacity, 0x2239);
    Ok(eax)
}

/// ArealMap.dll RVA 0x25e0. Replace the raw byte buffer of an event descriptor.
pub fn grow_event_bytes_25e0(
    heap: &mut Heap,
    this: u32,
    size: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<u32, [u32; 6]> {
    let old = heap.word(this.wrapping_add(12), 0x25ea);
    if old != 0 {
        memory.delete(heap, old, 0x25f2);
    }
    heap.set_word(this.wrapping_add(12), 0, 0x2601);
    let capacity = heap.word(this.wrapping_add(16), 0x2608).wrapping_add(size);
    heap.set_word(this.wrapping_add(8), 0, 0x260b);
    heap.set_word(this.wrapping_add(4), 0, 0x2612);
    if heap.word(this.wrapping_add(12), 0x2619) != 0 {
        return Err(throw(heap, call, 9, 0x3d27c));
    }
    let eax = if (capacity as i32) > 0 {
        let data = memory.allocate(heap, capacity, 0x2646);
        heap.set_word(this.wrapping_add(12), data, 0x264e);
        if data == 0 {
            return Err(throw(heap, call, 8, 0x3d264));
        }
        data
    } else {
        capacity
    };
    let capacity = heap.word(this.wrapping_add(16), 0x2674).wrapping_add(size);
    heap.set_word(this.wrapping_add(4), size, 0x2677);
    heap.set_word(this.wrapping_add(8), capacity, 0x267c);
    Ok(eax)
}

#[cfg(test)]
mod tests;
