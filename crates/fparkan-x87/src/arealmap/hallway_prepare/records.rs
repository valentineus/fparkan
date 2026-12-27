//! Insertion into the HallWay's 0x38-byte record array.

use crate::arealmap::arrays::player_rows::{
    set_array_size_4990, throw, PlayerRowCall, PlayerRowMemory,
};
use crate::arealmap::arrays::system_area_buffers::replace_system_area_buffer_4940;
use crate::ngi32::driver::Heap;

#[derive(Debug, PartialEq, Eq)]
pub enum HallwayRecordsError {
    Exception([u32; 6]),
    Unported { site: u32, target: u32 },
}

fn copy_word(heap: &mut Heap, from: u32, to: u32, read: u32, write: u32) {
    let bytes = heap.bytes(from, read);
    let value = if let Some(word) = bytes.get(..4) {
        u32::from_le_bytes(word.try_into().expect("four bytes"))
    } else {
        u32::from_le_bytes(std::array::from_fn(|i| {
            heap.byte(from.wrapping_add(i as u32), read)
        }))
    };
    if let Err(address) = heap.try_store_u32(to, value) {
        panic!("ArealMap.dll RVA {write:#x}: write to unmapped or read-only address {address:#x}");
    }
}

// The first nine words are copied directly. The nested 16-byte array retains
// its own allocation and is resized through the destination's virtual slot.
fn copy_record(
    heap: &mut Heap,
    from: u32,
    to: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
    shifting: bool,
) -> Result<(), HallwayRecordsError> {
    let (
        copy,
        step_read,
        table_read,
        step_write,
        count_read,
        invoke,
        count_test,
        data_to,
        data_from,
        word_read,
        word_write,
    ) = if shifting {
        (
            0xc973, 0xc975, 0xc978, 0xc97e, 0xc981, 0xc985, 0xc988, 0xc98e, 0xc991, 0xc9a2, 0xc9a4,
        )
    } else {
        (
            0xca4a, 0xca4c, 0xca4f, 0xca55, 0xca58, 0xca5b, 0xca5e, 0xca65, 0xca68, 0xca79, 0xca7b,
        )
    };
    for offset in (0..0x24).step_by(4) {
        copy_word(
            heap,
            from.wrapping_add(offset),
            to.wrapping_add(offset),
            copy,
            copy,
        );
    }
    let step = heap.word(from.wrapping_add(0x34), step_read);
    let descriptor = to.wrapping_add(0x24);
    let table = heap.word(descriptor, table_read);
    heap.set_word(to.wrapping_add(0x34), step, step_write);
    let count = heap.word(from.wrapping_add(0x28), count_read);
    let setter = heap.word(table.wrapping_add(0xc), invoke);
    if setter != call.image.wrapping_add(0x4990) {
        return Err(HallwayRecordsError::Unported {
            site: invoke,
            target: setter,
        });
    }
    let result = set_array_size_4990(heap, descriptor, count, |heap, descriptor, size| {
        let table = heap.word(descriptor, 0x49a1);
        let grow = heap.word(table.wrapping_add(8), 0x49a7);
        if grow != call.image.wrapping_add(0x4940) {
            return Err(HallwayRecordsError::Unported {
                site: 0x49a7,
                target: grow,
            });
        }
        replace_system_area_buffer_4940(heap, descriptor, size, call, memory)
            .map_err(HallwayRecordsError::Exception)
    });
    result?;
    let count = heap.word(to.wrapping_add(0x28), count_test);
    if count as i32 > 0 {
        let dest = heap.word(to.wrapping_add(0x30), data_to);
        let src = heap.word(from.wrapping_add(0x30), data_from);
        for index in 0..count {
            let sites = if shifting {
                [
                    (word_read, word_write),
                    (0xc9a6, 0xc9a9),
                    (0xc9ac, 0xc9af),
                    (0xc9b2, 0xc9b5),
                ]
            } else {
                [
                    (word_read, word_write),
                    (0xca7d, 0xca80),
                    (0xca83, 0xca86),
                    (0xca89, 0xca8c),
                ]
            };
            for (word, (read, write)) in sites.into_iter().enumerate() {
                let offset = word as u32 * 4;
                let at = index.wrapping_mul(16).wrapping_add(offset);
                copy_word(
                    heap,
                    src.wrapping_add(at),
                    dest.wrapping_add(at),
                    read,
                    write,
                );
            }
        }
    }
    Ok(())
}

/// ArealMap.dll RVA 0xc8c0. The cold +0xd750 growth call remains explicit.
pub fn insert_hallway_records_c8c0(
    heap: &mut Heap,
    this: u32,
    source: u32,
    count: u32,
    mut position: u32,
    call: PlayerRowCall,
    memory: &mut impl PlayerRowMemory,
) -> Result<u32, HallwayRecordsError> {
    if (position as i32) < 0 {
        position = heap.word(this.wrapping_add(4), 0xc8da);
    }
    let size = heap.word(this.wrapping_add(4), 0xc8e6);
    if (position as i32) > (size as i32) {
        return Err(HallwayRecordsError::Exception(throw(
            heap, call, 3, 0x3d23c,
        )));
    }
    let capacity = heap.word(this.wrapping_add(8), 0xc913);
    let new_size = size.wrapping_add(count);
    if (new_size as i32) > (capacity as i32) {
        let _step = heap.word(this.wrapping_add(0x10), 0xcace);
        return Err(HallwayRecordsError::Unported {
            site: 0xcae1,
            target: call.image.wrapping_add(0xd750),
        });
    }
    let mut index = size.wrapping_sub(1);
    if (index as i32) >= (position as i32) {
        let data = heap.word(this.wrapping_add(0xc), 0xc92f);
        loop {
            copy_record(
                heap,
                data.wrapping_add(index.wrapping_mul(0x38)),
                data.wrapping_add(index.wrapping_add(count).wrapping_mul(0x38)),
                call,
                memory,
                true,
            )?;
            if index == position {
                break;
            }
            index = index.wrapping_sub(1);
        }
    }
    if source != 0 && (count as i32) > 0 {
        let data = heap.word(this.wrapping_add(0xc), 0xca18);
        for index in 0..count {
            let offset = index.wrapping_mul(0x38);
            copy_record(
                heap,
                source.wrapping_add(offset),
                data.wrapping_add(position.wrapping_mul(0x38))
                    .wrapping_add(offset),
                call,
                memory,
                false,
            )?;
        }
    }
    heap.set_word(this.wrapping_add(4), new_size, 0xcabf);
    Ok(new_size)
}

#[cfg(test)]
mod tests;
