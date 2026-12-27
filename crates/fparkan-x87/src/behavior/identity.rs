//! Behavior owner identity.

use crate::ngi32::driver::Heap;

pub const OWNER_TABLE: u32 = 0x1005_9250;

/// Behavior.dll 0x8720, owner interface slot +0x30.
pub fn identity_8720(heap: &Heap, owner: u32) -> u32 {
    heap.word(owner.wrapping_add(0xaf8), 0x8720)
}

#[cfg(test)]
mod tests;
