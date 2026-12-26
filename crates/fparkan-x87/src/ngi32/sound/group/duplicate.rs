use super::{Globals, Heap, Sound};

#[cfg(test)]
mod tests;

/// Ngi32.dll RVA 0xe900, duplicate the first matching loaded group buffer.
#[allow(clippy::too_many_arguments)]
pub fn duplicate_group_buffer_e900<C>(
    com: &mut C,
    heap: &mut Heap,
    sound: &mut Sound,
    globals: &mut Globals,
    group: u32,
    target: u32,
    mut duplicate: impl FnMut(&mut C, &mut Heap, &mut Sound, &mut Globals, u32, u32, u32) -> u32,
) -> bool {
    if (heap.word(group.wrapping_add(0xc), 0xe904) as i32) <= 0 {
        return false;
    }
    let mut record = heap.word(group.wrapping_add(0x14), 0xe90f);
    let mut index = 0u32;
    loop {
        let buffer = heap.word(record, 0xe916);
        if buffer != 0
            && heap.byte(record.wrapping_add(0x7f), 0xe91c) == 0
            && heap.word(record.wrapping_add(0x78), 0xe923)
                == heap.word(target.wrapping_add(0x78), 0xe926)
        {
            let receiver = heap.word(group.wrapping_add(0x18), 0xe92b);
            assert_ne!(receiver, 0, "Ngi32.dll RVA 0xe92e: null IDirectSound");
            globals.hresult = duplicate(com, heap, sound, globals, receiver, buffer, target);
            if (globals.hresult as i32) >= 0 {
                let word_68 = heap.word(record.wrapping_add(0x68), 0xe95a);
                let word_60 = heap.word(record.wrapping_add(0x60), 0xe95d);
                heap.set_word(target.wrapping_add(0x68), word_68, 0xe960);
                let word_64 = heap.word(record.wrapping_add(0x64), 0xe963);
                heap.set_byte(target.wrapping_add(0x7f), 1, 0xe968);
                heap.set_word(target.wrapping_add(0x60), word_60, 0xe96b);
                heap.set_word(target.wrapping_add(0x64), word_64, 0xe96e);
                return true;
            }
            heap.set_byte(target.wrapping_add(0x7f), 0, 0xe93f);
        }
        let count = heap.word(group.wrapping_add(0xc), 0xe943);
        index = index.wrapping_add(1);
        record = record.wrapping_add(0x88);
        if (index as i32) >= (count as i32) {
            return false;
        }
    }
}
