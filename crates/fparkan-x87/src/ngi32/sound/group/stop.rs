use super::{Globals, Heap, Sound};

#[cfg(test)]
mod tests;

/// Ngi32.dll RVA 0xdef0, stop and reset the selected sound group records.
pub fn stop_group_def0<C>(
    com: &mut C,
    heap: &mut Heap,
    sound: &mut Sound,
    globals: &mut Globals,
    group: u32,
    handle: u32,
    mut stop: impl FnMut(&mut C, &mut Heap, &mut Sound, &mut Globals, u32) -> u32,
) -> u32 {
    let (start, end) = if handle == u32::MAX {
        (0, heap.word(group.wrapping_add(0xc), 0xdf03))
    } else {
        (handle, handle.wrapping_add(1))
    };
    if (start as i32) >= (end as i32) {
        return end;
    }
    let mut record = heap
        .word(group.wrapping_add(0x14), 0xdf16)
        .wrapping_add(start.wrapping_mul(0x88));
    let mut remaining = end.wrapping_sub(start);
    loop {
        let result = stop_row(
            com,
            heap,
            sound,
            globals,
            record,
            [0xdf20, 0xdf31, 0xdf37, 0xdf3d],
            &mut stop,
        );
        record = record.wrapping_add(0x88);
        remaining = remaining.wrapping_sub(1);
        if remaining == 0 {
            return result;
        }
    }
}

/// Shared body of Ngi32.dll RVA 0xdf20 and 0xd998, with each caller's instruction RVAs.
#[allow(clippy::too_many_arguments)]
pub(super) fn stop_row<C>(
    com: &mut C,
    heap: &mut Heap,
    sound: &mut Sound,
    globals: &mut Globals,
    record: u32,
    rvas: [u32; 4],
    stop: &mut impl FnMut(&mut C, &mut Heap, &mut Sound, &mut Globals, u32) -> u32,
) -> u32 {
    let buffer = heap.word(record, rvas[0]);
    if buffer == 0 {
        return 0;
    }
    let result = stop(com, heap, sound, globals, buffer);
    globals.hresult = result;
    heap.set_byte(record.wrapping_add(0x81), 0, rvas[1]);
    heap.set_byte(record.wrapping_add(0x82), 0, rvas[2]);
    heap.set_word(record.wrapping_add(0x6c), 0, rvas[3]);
    result
}
