//! The player record's SuperAI creation, TRF binding, and release.

use crate::ai::research::bind_research_01fa0;
use crate::misload::get_trf_index_01430;
use crate::ngi32::driver::Heap;

/// iron3d.dll RVA 0x3933f. The prepared call's fourth word is the player index.
pub fn create_player_super_ai_3933f(
    heap: &mut Heap,
    record: u32,
    prepared: [u32; 10],
    create: impl FnOnce(&mut Heap, [u32; 10]) -> u32,
) -> u32 {
    heap.set_word(record.wrapping_add(0x1c), prepared[3], 0x3933f);
    let super_ai = create(heap, prepared);
    heap.set_word(record.wrapping_add(0x50), super_ai, 0x39349);
    super_ai
}

/// iron3d.dll RVA 0x60ad0. Resolve the TRF index and bind the matching SuperAI.
pub fn bind_player_research_60ad0(
    heap: &mut Heap,
    state: u32,
    trf: u32,
    misload_image: u32,
    ai_image: u32,
    refresh: impl FnOnce(&mut Heap, u32) -> u32,
) -> Result<u32, u32> {
    if trf == 0 || !heap.mapped(trf) {
        return Err(0x60ad4);
    }
    let table = heap.word(trf, 0x60ad4);
    let entry = table.wrapping_add(0x60);
    if table != misload_image.wrapping_add(0xe18c)
        || !heap.mapped(entry)
        || heap.word(entry, 0x60ad7) != misload_image.wrapping_add(0x1430)
    {
        return Err(0x60ad7);
    }
    let index = get_trf_index_01430(heap, trf);
    let record = state
        .wrapping_add(0x774)
        .wrapping_add(index.wrapping_mul(0x68));
    if !heap.mapped(record) {
        return Err(0x60ae1);
    }
    let super_ai = heap.word(record, 0x60ae1);
    if super_ai == 0 || !heap.mapped(super_ai) {
        return Err(0x60ae8);
    }
    let table = heap.word(super_ai, 0x60ae8);
    let entry = table.wrapping_add(0x54);
    if table != ai_image.wrapping_add(0x341b8)
        || !heap.mapped(entry)
        || heap.word(entry, 0x60aec) != ai_image.wrapping_add(0x1fa0)
    {
        return Err(0x60aec);
    }
    Ok(bind_research_01fa0(heap, super_ai, trf, refresh))
}

/// iron3d.dll RVA 0x39470. Release the helper, then re-read and release SuperAI.
pub fn delete_player_research_39470(
    heap: &mut Heap,
    record: u32,
    incoming_eax: u32,
    delete_helper: impl FnOnce(&mut Heap, u32, u32, u32) -> u32,
    release_ai: impl FnOnce(&mut Heap, u32, u32) -> u32,
) -> u32 {
    let mut eax = incoming_eax;
    let helper = heap.word(record.wrapping_add(0x60), 0x39473);
    if helper != 0 {
        let table = heap.word(helper, 0x3947a);
        let method = heap.word(table, 0x3947e);
        eax = delete_helper(heap, method, helper, 1);
    }
    let super_ai = heap.word(record.wrapping_add(0x50), 0x39480);
    heap.set_word(record.wrapping_add(0x60), 0, 0x39485);
    if super_ai != 0 {
        let table = heap.word(super_ai, 0x3948e);
        let method = heap.word(table.wrapping_add(4), 0x39490);
        eax = release_ai(heap, method, super_ai);
        heap.set_word(record.wrapping_add(0x50), 0, 0x39493);
    }
    eax
}

#[cfg(test)]
mod tests;
