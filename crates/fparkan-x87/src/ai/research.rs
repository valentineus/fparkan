//! SuperAI's binding of a research TRF.

use crate::ngi32::driver::Heap;

/// AI.dll RVA 0x10e00. Store the TRF before testing the refresh flag.
pub fn bind_trf_10e00(
    heap: &mut Heap,
    subobject: u32,
    trf: u32,
    refresh: impl FnOnce(&mut Heap, u32) -> u32,
) -> u32 {
    heap.set_word(subobject.wrapping_add(0x20), trf, 0x10e06);
    if trf == 0 {
        return 0;
    }
    let flag = heap.byte(subobject.wrapping_add(0x24), 0x10e0b);
    if flag == 0 {
        return trf & !0xff;
    }
    refresh(heap, subobject)
}

/// AI.dll RVA 0x1fa0. The virtual slot passes the embedded object to 0x10e00.
pub fn bind_research_01fa0(
    heap: &mut Heap,
    super_ai: u32,
    trf: u32,
    refresh: impl FnOnce(&mut Heap, u32) -> u32,
) -> u32 {
    bind_trf_10e00(heap, super_ai.wrapping_add(0x40c), trf, refresh)
}
