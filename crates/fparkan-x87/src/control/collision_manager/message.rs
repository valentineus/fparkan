//! Control.dll collision manager messages and secondary interface queries.

use crate::ngi32::driver::Heap;

/// Control.dll +0x1ce00. Query three interfaces on the first zero-time message.
/// The caller supplies EAX from the virtual call boundary.
pub fn message_1ce00(
    heap: &mut Heap,
    this: u32,
    entry_eax: u32,
    message: u32,
    arg: u32,
    mut query: impl FnMut(&mut Heap, u32, u32, u32, u32, u32) -> u32,
    get_queue: impl FnOnce(&mut Heap) -> u32,
) -> u32 {
    if message != 4 {
        return entry_eax;
    }
    if arg != 0 {
        return arg;
    }
    for (id, offset, load, site) in [
        (6, 0x0c, 0x1ce10, 0x1ce1d),
        (0x17, 0x10, 0x1ce1f, 0x1ce2c),
        (0x11, 0x14, 0x1ce2e, 0x1ce3b),
    ] {
        let table = heap.word(this, load);
        query(heap, this, table, id, this.wrapping_add(offset), site);
    }
    let queue = get_queue(heap);
    heap.set_word(this.wrapping_add(0x18), queue, 0x1ce42);
    queue
}

/// Control.dll +0x2fd80. Forward to the outer scene or the secondary interface.
pub fn query_2fd80(
    heap: &mut Heap,
    this: u32,
    id: u32,
    out: u32,
    mut query: impl FnMut(&mut Heap, u32, u32, u32, u32, u32) -> u32,
) -> u32 {
    let scene = heap.word(this.wrapping_add(8), 0x2fd80);
    let (receiver, load, site) = if scene != 0 {
        (scene, 0x2fd8c, 0x2fd91)
    } else {
        (this.wrapping_add(4), 0x2fd9b, 0x2fda2)
    };
    let table = heap.word(receiver, load);
    query(heap, receiver, table, id, out, site)
}

#[cfg(test)]
mod tests;
