//! The building's owner identity query.

use fparkan_x87::{ngi32::driver::Heap, X87Stack};

/// Terrain.dll 0x33540. Tail-call the object at building +0x30 through
/// its slot +0x24. The incoming EDX and the table in EAX reach the callee.
pub fn identity_33540(
    heap: &mut Heap,
    stack: &mut X87Stack,
    building: u32,
    edx: u32,
    invoke: impl FnOnce(&mut Heap, &mut X87Stack, u32, u32, u32, u32) -> u32,
) -> u32 {
    let owner = heap.word(building.wrapping_add(0x30), 0x33540);
    let table = heap.word(owner, 0x33543);
    let method = heap.word(table.wrapping_add(0x24), 0x33545);
    invoke(heap, stack, owner, table, method, edx)
}

#[cfg(test)]
mod tests;
