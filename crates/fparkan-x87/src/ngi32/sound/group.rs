use super::Sound;
use crate::ngi32::{driver::Heap, render::Globals};

pub const SOUND_GROUP_VTABLE: u32 = 0x100316f0;

/// Ngi32.dll RVA 0xc7d0, create and link a sound group.
#[allow(clippy::too_many_arguments)]
pub fn create_group_c7d0<C>(
    com: &mut C,
    heap: &mut Heap,
    sound: &mut Sound,
    globals: &mut Globals,
    this: u32,
    count: u32,
    list: u32,
    parent: u32,
    mut allocate: impl FnMut(&mut Heap, &mut C, u32, u32) -> u32,
    mut delete: impl FnMut(&mut Heap, &mut C, u32, u32),
    configure: impl FnMut(&mut C, &mut Heap, &mut Sound, &mut Globals, u32, u32),
    mut volume: impl FnMut(&mut C, &mut Heap, &mut Sound, &mut Globals, u32, u32) -> u32,
    mut distance: impl FnMut(&mut C, &mut Heap, &mut Sound, &mut Globals, u32, u32, u32) -> u32,
    commit: impl FnOnce(&mut C, &mut Heap, &mut Sound, &mut Globals, u32) -> u32,
) -> u32 {
    let group = allocate(heap, com, 0x20, 0xc7d8);
    if group != 0 {
        let device = heap.word(this.wrapping_add(4), 0xc7f4);
        heap.set_word(group.wrapping_add(0x8), parent, 0xc7f7);
        heap.set_word(group.wrapping_add(0x18), device, 0xc7ff);
        heap.set_word(group.wrapping_add(0x4), 1, 0xc805);
        heap.set_word(group.wrapping_add(0xc), 0, 0xc80c);
        heap.set_word(group.wrapping_add(0x10), 0, 0xc80f);
        heap.set_word(group.wrapping_add(0x14), 0, 0xc812);
        heap.set_word(group.wrapping_add(0x1c), 0, 0xc815);
        heap.set_word(group, SOUND_GROUP_VTABLE, 0xc818);
        append_group_e010(
            com,
            heap,
            sound,
            globals,
            group,
            count,
            list,
            &mut allocate,
            &mut delete,
            configure,
        );
    }

    let mut dirty = false;
    if heap.word(this.wrapping_add(0x58), 0xc827) == 0 {
        let count = heap.word(group.wrapping_add(0xc), 0xc82c);
        if (count as i32) > 0 {
            let mut record = heap.word(group.wrapping_add(0x14), 0xc835);
            for _ in 0..count {
                if heap.word(sound.singleton_3a580.wrapping_add(0x7c), 0xc846) != 0 {
                    let interface = heap.word(record, 0xc84b);
                    if interface != 0 {
                        globals.hresult = volume(com, heap, sound, globals, interface, 0xffffd8f0);
                    }
                } else {
                    let interface = heap.word(record.wrapping_add(4), 0xc85e);
                    if interface != 0 {
                        globals.hresult =
                            distance(com, heap, sound, globals, interface, 0x3b23d70a, 1);
                        dirty = true;
                    }
                }
                record = record.wrapping_add(0x88);
            }
        }
    }
    let head_address = this.wrapping_add(0x70);
    let head = heap.word(head_address, 0xc890);
    heap.set_word(group.wrapping_add(0x1c), head, 0xc893);
    heap.set_word(head_address, group, 0xc896);
    if dirty {
        let listener = heap.word(this.wrapping_add(0xc), 0xc89b);
        if listener != 0 {
            globals.hresult = commit(com, heap, sound, globals, listener);
        }
    }
    group
}

/// Ngi32.dll RVA 0xe010, reallocate the records and configure the appended entries.
#[allow(clippy::too_many_arguments)]
fn append_group_e010<C>(
    com: &mut C,
    heap: &mut Heap,
    sound: &mut Sound,
    globals: &mut Globals,
    group: u32,
    count: u32,
    mut list: u32,
    mut allocate: impl FnMut(&mut Heap, &mut C, u32, u32) -> u32,
    mut delete: impl FnMut(&mut Heap, &mut C, u32, u32),
    mut configure: impl FnMut(&mut C, &mut Heap, &mut Sound, &mut Globals, u32, u32),
) -> u32 {
    if count == 0 {
        return 0;
    }
    let count_address = group.wrapping_add(0xc);
    let block_address = group.wrapping_add(0x14);
    let old = heap.word(count_address, 0xe027);
    let total = old.wrapping_add(count);
    let block = allocate(heap, com, total.wrapping_mul(0x88), 0xe03b);
    let from = heap.word(block_address, 0xe040);
    for word in 0..(old.wrapping_mul(0x88) >> 2) {
        let offset = word.wrapping_mul(4);
        let value = heap.word(from.wrapping_add(offset), 0xe058);
        heap.set_word(block.wrapping_add(offset), value, 0xe058);
    }
    delete(heap, com, from, 0xe062);
    heap.set_word(block_address, block, 0xe06f);
    heap.set_word(count_address, total, 0xe07b);
    let mut index = old;
    let mut limit = total;
    while (index as i32) < (limit as i32) {
        let record = heap
            .word(block_address, 0xe0a0)
            .wrapping_add(index.wrapping_mul(0x88));
        let id = heap.word(list, 0xe0a7);
        let flags = heap.word(list.wrapping_add(4), 0xe0ac);
        heap.set_word(record.wrapping_add(0x78), id, 0xe0ae);
        heap.set_byte(record.wrapping_add(0x7d), ((flags >> 1) & 1) as u8, 0xe0c0);
        let low = heap.byte(list.wrapping_add(4), 0xe0c3);
        let bit9 = ((flags >> 9) & 1) as u8;
        heap.set_byte(record.wrapping_add(0x7c), bit9, 0xe0c5);
        heap.set_byte(record.wrapping_add(0x80), bit9, 0xe0cb);
        heap.set_word(record, 0, 0xe0d4);
        heap.set_word(record.wrapping_add(0x4), 0, 0xe0d6);
        heap.set_word(record.wrapping_add(0x8), 0x40, 0xe0d9);
        heap.set_word(record.wrapping_add(0x60), 0, 0xe0e0);
        heap.set_word(record.wrapping_add(0x64), 0, 0xe0e3);
        heap.set_word(record.wrapping_add(0x68), 1, 0xe0e6);
        heap.set_word(record.wrapping_add(0x6c), 0, 0xe0ed);
        heap.set_word(record.wrapping_add(0x70), 0, 0xe0f0);
        heap.set_word(record.wrapping_add(0x74), 0, 0xe0f3);
        heap.set_byte(record.wrapping_add(0x7e), low & 1, 0xe0f6);
        heap.set_byte(record.wrapping_add(0x7f), 0, 0xe0f9);
        heap.set_byte(record.wrapping_add(0x81), 0, 0xe0fc);
        heap.set_byte(record.wrapping_add(0x82), 0, 0xe102);
        heap.set_byte(record.wrapping_add(0x83), 0, 0xe108);
        heap.set_byte(record.wrapping_add(0x84), 0, 0xe10e);
        configure(com, heap, sound, globals, group, record);
        limit = heap.word(count_address, 0xe11d);
        list = list.wrapping_add(8);
        index = index.wrapping_add(1);
    }
    index
}

/// Ngi32.dll RVA 0xd980, stop the buffers, unlink the group and release its records.
#[allow(clippy::too_many_arguments)]
fn destroy_group_d980<C>(
    com: &mut C,
    heap: &mut Heap,
    sound: &mut Sound,
    globals: &mut Globals,
    group: u32,
    mut stop: impl FnMut(&mut C, &mut Heap, &mut Sound, &mut Globals, u32) -> u32,
    mut release: impl FnMut(&mut C, &mut Heap, &mut Sound, &mut Globals, u32) -> u32,
    mut delete: impl FnMut(&mut Heap, &mut C, &Sound, &Globals, u32, u32) -> u32,
) -> u32 {
    let count = heap.word(group.wrapping_add(0xc), 0xd985);
    heap.set_word(group, SOUND_GROUP_VTABLE, 0xd98a);
    if (count as i32) > 0 {
        let mut record = heap.word(group.wrapping_add(0x14), 0xd992);
        for _ in 0..count {
            let interface = heap.word(record, 0xd998);
            if interface != 0 {
                globals.hresult = stop(com, heap, sound, globals, interface);
                heap.set_byte(record.wrapping_add(0x81), 0, 0xd9a9);
                heap.set_byte(record.wrapping_add(0x82), 0, 0xd9b0);
                heap.set_word(record.wrapping_add(0x6c), 0, 0xd9b7);
            }
            record = record.wrapping_add(0x88);
        }
    }
    let head_address = sound.singleton_3a580.wrapping_add(0x70);
    let mut head = heap.word(head_address, 0xd9cd);
    if head == group {
        let next = heap.word(head.wrapping_add(0x1c), 0xd9d4);
        heap.set_word(head_address, next, 0xd9d7);
    } else {
        let mut next = heap.word(head.wrapping_add(0x1c), 0xd9dc);
        while next != group {
            head = next;
            next = heap.word(head.wrapping_add(0x1c), 0xd9e5);
        }
        let successor = heap.word(group.wrapping_add(0x1c), 0xd9ec);
        heap.set_word(head.wrapping_add(0x1c), successor, 0xd9ef);
    }
    if (count as i32) > 0 {
        let mut record = heap.word(group.wrapping_add(0x14), 0xd9f6);
        for _ in 0..count {
            let interface = heap.word(record.wrapping_add(4), 0xda00);
            if interface != 0 {
                release(com, heap, sound, globals, interface);
                heap.set_word(record.wrapping_add(4), 0, 0xda0d);
            }
            let interface = heap.word(record, 0xda14);
            if interface != 0 {
                release(com, heap, sound, globals, interface);
                heap.set_word(record, 0, 0xda20);
            }
            record = record.wrapping_add(0x88);
        }
    }
    let block = heap.word(group.wrapping_add(0x14), 0xda2f);
    delete(heap, com, sound, globals, block, 0xda33)
}

/// Ngi32.dll RVA 0xda90, release a reference to a sound group.
#[allow(clippy::too_many_arguments)]
pub fn release_group_da90<C>(
    com: &mut C,
    heap: &mut Heap,
    sound: &mut Sound,
    globals: &mut Globals,
    this: u32,
    stop: impl FnMut(&mut C, &mut Heap, &mut Sound, &mut Globals, u32) -> u32,
    release: impl FnMut(&mut C, &mut Heap, &mut Sound, &mut Globals, u32) -> u32,
    mut delete: impl FnMut(&mut Heap, &mut C, &Sound, &Globals, u32, u32) -> u32,
) -> u32 {
    let refs_address = this.wrapping_add(4);
    let refs = heap.word(refs_address, 0xda93).wrapping_sub(1);
    heap.set_word(refs_address, refs, 0xda9c);
    if (refs as i32) <= 0 {
        destroy_group_d980(com, heap, sound, globals, this, stop, release, &mut delete);
        delete(heap, com, sound, globals, this, 0xdaa9);
    }
    refs
}

#[cfg(test)]
mod create_tests;
#[cfg(test)]
mod unlink_tests;
