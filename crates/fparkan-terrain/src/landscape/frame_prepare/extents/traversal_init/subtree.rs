//! Terrain.dll +0x15fa0, release a subtree in right-first order.

use super::{LightError, Memory, TraversalHost};

/// The owner in ECX is forwarded to the recursive call. The shared nil is
/// loaded on entry and again after each CRT release. EAX contains the last nil.
pub(super) fn destroy_15fa0(
    memory: &mut Memory<'_>,
    image: u32,
    owner: u32,
    mut node: u32,
    host: &mut impl TraversalHost,
) -> Result<u32, LightError> {
    let nil_slot = image.wrapping_add(0x71a78);
    let mut nil = memory.word(nil_slot, 0x15fa0)?;
    while node != nil {
        let right = memory.word(node.wrapping_add(8), 0x15fb4)?;
        destroy_15fa0(memory, image, owner, right, host)?;
        let next = memory.word(node, 0x15fbf)?;
        host.release(memory.heap, node, 0x15fc2)?;
        nil = memory.word(nil_slot, 0x15fc7)?;
        node = next;
    }
    Ok(nil)
}
