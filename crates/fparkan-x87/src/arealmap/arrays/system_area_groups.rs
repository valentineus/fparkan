//! ArealMap's arrays of primary and secondary system-area rows.

use super::system_area_buffers::replace_system_area_buffer_4940;
use super::system_areas::{
    construct_system_area_29900, construct_system_area_29eb0, delete_system_areas_6200,
    delete_system_areas_6570, destroy_system_area_6260, destroy_system_area_65d0, SystemAreaMemory,
};
use super::{
    exception_2c950,
    player_rows::{set_array_size_4990, PlayerRowCall},
};
use crate::{arealmap::player::grow_player_words_42d0, ngi32::driver::Heap};
use fparkan_binary::{arealmap::cxx_throw_exception, crt::eh_vector_constructor_iterator};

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

fn read(heap: &Heap, address: u32, rva: u32) -> u32 {
    u32::from_le_bytes(heap.bytes(address, rva)[..4].try_into().expect("dword"))
}

fn write(heap: &mut Heap, address: u32, value: u32, rva: u32) {
    heap.bytes_mut(address, rva)[..4].copy_from_slice(&value.to_le_bytes());
}

fn copy_words(heap: &mut Heap, dst: u32, src: u32, count: u32, read_rva: u32, write_rva: u32) {
    for index in 0..count {
        let offset = index.wrapping_mul(4);
        let value = read(heap, src.wrapping_add(offset), read_rva);
        write(heap, dst.wrapping_add(offset), value, write_rva);
    }
}

fn set_size(
    heap: &mut Heap,
    group: u32,
    size: u32,
    table: u32,
    call: PlayerRowCall,
    memory: &mut impl SystemAreaMemory,
) -> Result<u32, [u32; 6]> {
    assert!(
        [0x392a8, 0x39340, 0x39360]
            .into_iter()
            .any(|rva| table == call.image.wrapping_add(rva)),
        "ArealMap.dll: unsupported system-area array vtable {table:#x}"
    );
    set_array_size_4990(heap, group, size, |heap, group, size| {
        let table = heap.word(group, 0x49a1);
        if table == call.image.wrapping_add(0x392a8) {
            replace_system_area_buffer_4940(heap, group, size, call, memory)
        } else {
            assert!(
                table == call.image.wrapping_add(0x39340)
                    || table == call.image.wrapping_add(0x39360),
                "ArealMap.dll RVA 0x49a1: unsupported system-area array vtable {table:#x}"
            );
            grow_player_words_42d0(heap, group, size, call, memory)
        }
    })
}

#[allow(clippy::too_many_arguments)]
fn copy_group(
    heap: &mut Heap,
    dst: u32,
    src: u32,
    step_offset: u32,
    size_offset: u32,
    ptr_offset: u32,
    wide: bool,
    sites: [u32; 7],
    call: PlayerRowCall,
    memory: &mut impl SystemAreaMemory,
) -> Result<(), [u32; 6]> {
    let step = read(heap, src.wrapping_add(step_offset), sites[0]);
    let group = dst.wrapping_add(size_offset.wrapping_sub(4));
    let table = heap.word(group, sites[1]);
    write(heap, dst.wrapping_add(step_offset), step, sites[2]);
    let size = read(heap, src.wrapping_add(size_offset), sites[3]);
    set_size(heap, group, size, table, call, memory)?;
    let length = heap.word(dst.wrapping_add(size_offset), sites[4]);
    if (length as i32) > 0 {
        let to = heap.word(dst.wrapping_add(ptr_offset), sites[5]);
        let from = read(heap, src.wrapping_add(ptr_offset), sites[6]);
        let words = if wide {
            (length & 0x0fff_ffff) << 2
        } else {
            length
        };
        copy_words(heap, to, from, words, sites[6], sites[5]);
    }
    Ok(())
}

fn delete_rows(
    heap: &mut Heap,
    rows: u32,
    call: PlayerRowCall,
    memory: &mut impl SystemAreaMemory,
    rva: u32,
) {
    let table = heap.word(rows, rva);
    if table == call.image.wrapping_add(0x39358) {
        delete_system_areas_6200(heap, rows, 3, call.image, memory);
    } else {
        assert_eq!(
            table,
            call.image.wrapping_add(0x39378),
            "ArealMap.dll RVA {rva:#x}: unsupported row vtable"
        );
        delete_system_areas_6570(heap, rows, 3, call.image, memory);
    }
}

/// ArealMap.dll RVA 0x29790. Construct primary rows and optionally copy the first source.
pub fn allocate_primary_system_areas_29790(
    heap: &mut Heap,
    slot: u32,
    count: u32,
    source: u32,
    call: PlayerRowCall,
    memory: &mut impl SystemAreaMemory,
) -> Result<u32, [u32; 6]> {
    if heap.word(slot, 0x297b3) != 0 {
        return Err(throw(heap, call, 9, 0x3d27c));
    }
    if (count as i32) <= 0 {
        return Ok(call.seh);
    }
    let base = memory.allocate(heap, count.wrapping_mul(0x78).wrapping_add(4), 0x297ed);
    let first = if base != 0 {
        heap.set_word(base, count, 0x29819);
        let first = base.wrapping_add(4);
        eh_vector_constructor_iterator(
            first,
            0x78,
            count,
            heap,
            |heap, row| {
                construct_system_area_29900(heap, row, call.image);
            },
            |heap, row| {
                destroy_system_area_6260(heap, row, call.image, memory);
            },
        );
        first
    } else {
        0
    };
    heap.set_word(slot, first, 0x29831);
    if first == 0 {
        return Err(throw(heap, call, 8, 0x3d264));
    }
    if source == 0 {
        return Ok(count);
    }
    for index in 0..count {
        let row = first.wrapping_add(index.wrapping_mul(0x78));
        let aux = read(heap, source.wrapping_add(0x4c), 0x29870);
        copy_words(
            heap,
            row.wrapping_add(4),
            source.wrapping_add(4),
            18,
            0x2987e,
            0x2987e,
        );
        write(heap, row.wrapping_add(0x4c), aux, 0x29880);
        copy_group(
            heap,
            row,
            source,
            0x60,
            0x54,
            0x5c,
            true,
            [
                0x29883, 0x29886, 0x2988c, 0x2988f, 0x29896, 0x2989c, 0x2989f,
            ],
            call,
            memory,
        )?;
        copy_group(
            heap,
            row,
            source,
            0x74,
            0x68,
            0x70,
            false,
            [
                0x298ad, 0x298b0, 0x298b6, 0x298b9, 0x298c0, 0x298c7, 0x298ca,
            ],
            call,
            memory,
        )?;
    }
    Ok(0)
}

/// ArealMap.dll RVA 0x29d60. Construct secondary rows and optionally copy the first source.
pub fn allocate_secondary_system_areas_29d60(
    heap: &mut Heap,
    slot: u32,
    count: u32,
    source: u32,
    call: PlayerRowCall,
    memory: &mut impl SystemAreaMemory,
) -> Result<u32, [u32; 6]> {
    if heap.word(slot, 0x29d83) != 0 {
        return Err(throw(heap, call, 9, 0x3d27c));
    }
    if (count as i32) <= 0 {
        return Ok(call.seh);
    }
    let base = memory.allocate(heap, count.wrapping_mul(0x2c).wrapping_add(4), 0x29dbd);
    let first = if base != 0 {
        heap.set_word(base, count, 0x29de9);
        let first = base.wrapping_add(4);
        eh_vector_constructor_iterator(
            first,
            0x2c,
            count,
            heap,
            |heap, row| {
                construct_system_area_29eb0(heap, row, call.image);
            },
            |heap, row| {
                destroy_system_area_65d0(heap, row, call.image, memory);
            },
        );
        first
    } else {
        0
    };
    heap.set_word(slot, first, 0x29e01);
    if first == 0 {
        return Err(throw(heap, call, 8, 0x3d264));
    }
    if source == 0 {
        return Ok(count);
    }
    for index in 0..count {
        let row = first.wrapping_add(index.wrapping_mul(0x2c));
        copy_group(
            heap,
            row,
            source,
            0x14,
            0x08,
            0x10,
            false,
            [
                0x29e40, 0x29e43, 0x29e49, 0x29e4c, 0x29e53, 0x29e59, 0x29e5c,
            ],
            call,
            memory,
        )?;
        copy_group(
            heap,
            row,
            source,
            0x28,
            0x1c,
            0x24,
            false,
            [
                0x29e61, 0x29e64, 0x29e6a, 0x29e6d, 0x29e74, 0x29e7b, 0x29e7e,
            ],
            call,
            memory,
        )?;
    }
    Ok(0)
}

fn resize_group(
    heap: &mut Heap,
    this: u32,
    size: u32,
    call: PlayerRowCall,
    memory: &mut impl SystemAreaMemory,
    primary: bool,
) -> Result<u32, [u32; 6]> {
    let slot = this.wrapping_add(0x0c);
    let old = heap.word(slot, if primary { 0x27214 } else { 0x275d4 });
    if old != 0 {
        delete_rows(
            heap,
            old,
            call,
            memory,
            if primary { 0x27221 } else { 0x275e1 },
        );
    }
    heap.set_word(slot, 0, if primary { 0x27227 } else { 0x275e7 });
    let step = heap.word(
        this.wrapping_add(0x10),
        if primary { 0x27229 } else { 0x275e9 },
    );
    heap.set_word(
        this.wrapping_add(8),
        0,
        if primary { 0x2722c } else { 0x275ec },
    );
    heap.set_word(
        this.wrapping_add(4),
        0,
        if primary { 0x2722f } else { 0x275ef },
    );
    let eax = if primary {
        allocate_primary_system_areas_29790(heap, slot, step.wrapping_add(size), 0, call, memory)?
    } else {
        allocate_secondary_system_areas_29d60(heap, slot, step.wrapping_add(size), 0, call, memory)?
    };
    let step = heap.word(
        this.wrapping_add(0x10),
        if primary { 0x27240 } else { 0x27600 },
    );
    heap.set_word(
        this.wrapping_add(4),
        size,
        if primary { 0x27243 } else { 0x27603 },
    );
    heap.set_word(
        this.wrapping_add(8),
        step.wrapping_add(size),
        if primary { 0x27249 } else { 0x27609 },
    );
    Ok(eax)
}

/// ArealMap.dll RVA 0x27210. Replace the primary rows, including the spare step.
pub fn resize_primary_system_areas_27210(
    heap: &mut Heap,
    this: u32,
    size: u32,
    call: PlayerRowCall,
    memory: &mut impl SystemAreaMemory,
) -> Result<u32, [u32; 6]> {
    resize_group(heap, this, size, call, memory, true)
}

/// ArealMap.dll RVA 0x275d0. Replace the secondary rows, including the spare step.
pub fn resize_secondary_system_areas_275d0(
    heap: &mut Heap,
    this: u32,
    size: u32,
    call: PlayerRowCall,
    memory: &mut impl SystemAreaMemory,
) -> Result<u32, [u32; 6]> {
    resize_group(heap, this, size, call, memory, false)
}

fn delete_group(
    heap: &mut Heap,
    this: u32,
    flags: u32,
    call: PlayerRowCall,
    memory: &mut impl SystemAreaMemory,
    table: u32,
    entry: u32,
) -> u32 {
    heap.set_word(this, call.image.wrapping_add(table), entry + 3);
    let rows = heap.word(this.wrapping_add(0x0c), entry + 9);
    if rows != 0 {
        delete_rows(heap, rows, call, memory, entry + 0x10);
    }
    for (offset, site) in [(0x0c, 0x1a), (8, 0x23), (4, 0x2a)] {
        heap.set_word(this.wrapping_add(offset), 0, entry + site);
    }
    if flags & 1 != 0 {
        memory.delete(heap, this, entry + 0x34);
    }
    this
}

/// ArealMap.dll RVA 0x25630. Delete the primary row group.
pub fn delete_primary_system_area_group_25630(
    heap: &mut Heap,
    this: u32,
    flags: u32,
    call: PlayerRowCall,
    memory: &mut impl SystemAreaMemory,
) -> u32 {
    delete_group(heap, this, flags, call, memory, 0x39994, 0x25630)
}

/// ArealMap.dll RVA 0x25680. Delete the secondary row group.
pub fn delete_secondary_system_area_group_25680(
    heap: &mut Heap,
    this: u32,
    flags: u32,
    call: PlayerRowCall,
    memory: &mut impl SystemAreaMemory,
) -> u32 {
    delete_group(heap, this, flags, call, memory, 0x3997c, 0x25680)
}

#[cfg(test)]
mod tests;
