use crate::ngi32::driver::Heap;

/// Terrain.dll RVA 0x54a60, insert a child and notify both scene objects.
#[allow(clippy::too_many_arguments)]
pub fn attach_child_54a60<C>(
    heap: &mut Heap,
    parent: u32,
    child: u32,
    joint: u32,
    entry_ecx: u32,
    ctx: &mut C,
    mut get_parent: impl FnMut(&mut C, &mut Heap, u32) -> u32,
    mut allocate: impl FnMut(&mut C, &mut Heap, u32, u32) -> u32,
    mut delete: impl FnMut(&mut C, &mut Heap, u32, u32),
    mut query: impl FnMut(&mut C, &mut Heap, u32, u32, &mut u32) -> u32,
    mut set_parent: impl FnMut(&mut C, &mut Heap, u32, u32, u32) -> u32,
    mut notify: impl FnMut(&mut C, &mut Heap, u32, u32, u32) -> u32,
    mut report: impl FnMut(&mut C, &mut Heap, u32) -> u32,
) -> u32 {
    if get_parent(ctx, heap, child) != 0 {
        report(ctx, heap, 0x6e808);
    }
    let list_slot = parent.wrapping_add(0x10);
    let count_slot = parent.wrapping_add(0x14);
    let capacity_slot = parent.wrapping_add(0x18);
    if heap.word(list_slot, 0x54a81) == 0 {
        let list = allocate(ctx, heap, 0x28, 0x54a8a);
        heap.set_word(list_slot, list, 0x54a92);
    }
    let capacity = heap.word(capacity_slot, 0x54a95);
    if heap.word(count_slot, 0x54a98) == capacity {
        let replacement = allocate(
            ctx,
            heap,
            capacity.wrapping_mul(4).wrapping_add(0x28),
            0x54aa8,
        );
        let copy_words = heap.word(capacity_slot, 0x54aad).wrapping_mul(4) >> 2;
        let list = heap.word(list_slot, 0x54ab0);
        for index in 0..copy_words {
            let offset = index.wrapping_mul(4);
            let source = list.wrapping_add(offset);
            assert!(
                source != 0 && heap.mapped(source),
                "Terrain.dll RVA 0x54abd: access to unmapped read address {source:#x}"
            );
            let value = heap.word(source, 0x54abd);
            let destination = replacement.wrapping_add(offset);
            assert!(
                destination != 0 && heap.mapped(destination),
                "Terrain.dll RVA 0x54abd: access to unmapped write address {destination:#x}"
            );
            heap.set_word(destination, value, 0x54abd);
        }
        let list = heap.word(list_slot, 0x54aca);
        delete(ctx, heap, list, 0x54ace);
        let capacity = heap.word(capacity_slot, 0x54ad3);
        heap.set_word(list_slot, replacement, 0x54ae0);
        heap.set_word(capacity_slot, capacity.wrapping_add(10), 0x54ae3);
    }
    let count = heap.word(count_slot, 0x54ae7);
    let list = heap.word(list_slot, 0x54aea);
    let address = list.wrapping_add(count.wrapping_mul(4));
    assert!(
        address != 0 && heap.mapped(address),
        "Terrain.dll RVA 0x54af1: access to unmapped write address {address:#x}"
    );
    heap.set_word(address, child, 0x54af1);
    let count = heap.word(count_slot, 0x54af4);
    heap.set_word(count_slot, count.wrapping_add(1), 0x54af9);

    let mut first = child;
    query(ctx, heap, parent, 6, &mut first);
    set_parent(ctx, heap, child, first, joint);
    let mut second = entry_ecx;
    if query(ctx, heap, parent, 6, &mut second) == 0 {
        report(ctx, heap, 0x6e7b0);
    }
    notify(ctx, heap, second, child, 2);
    notify(ctx, heap, child, first, 6)
}

/// Terrain.dll RVA 0x54b60, unlink a child and mark it dirty.
#[allow(clippy::too_many_arguments)]
pub fn detach_child_54b60<C>(
    heap: &mut Heap,
    parent: u32,
    child: u32,
    entry_ecx: u32,
    ctx: &mut C,
    mut allocate: impl FnMut(&mut C, &mut Heap, u32, u32) -> u32,
    mut query: impl FnMut(&mut C, &mut Heap, u32, u32, &mut u32) -> u32,
    mut set_parent: impl FnMut(&mut C, &mut Heap, u32, u32, u32) -> u32,
    mut notify: impl FnMut(&mut C, &mut Heap, u32, u32, u32) -> u32,
    mut mark_dirty: impl FnMut(&mut C, &mut Heap, u32) -> u32,
    mut report: impl FnMut(&mut C, &mut Heap, u32) -> u32,
) -> u32 {
    let list_slot = parent.wrapping_add(0x10);
    let count_slot = parent.wrapping_add(0x14);
    if heap.word(list_slot, 0x54b67) == 0 {
        let list = allocate(ctx, heap, 0x28, 0x54b70);
        heap.set_word(list_slot, list, 0x54b78);
    }
    let count = heap.word(count_slot, 0x54b7b);
    let found = if (count as i32) > 0 {
        let list = heap.word(list_slot, 0x54b8a);
        let index = (0..count).find(|index| {
            let address = list.wrapping_add(index.wrapping_mul(4));
            assert!(
                address != 0 && heap.mapped(address),
                "Terrain.dll RVA 0x54b8f: access to unmapped read address {address:#x}"
            );
            heap.word(address, 0x54b8f) == child
        });
        index.map(|index| (list, index))
    } else {
        None
    };
    if let Some((list, index)) = found {
        let bytes = count.wrapping_sub(index).wrapping_sub(1).wrapping_mul(4) as usize;
        if bytes != 0 {
            let address = list.wrapping_add(index.wrapping_mul(4));
            heap.bytes_mut(address, 0x54c22)
                .copy_within(4..4 + bytes, 0);
        }
        let count = heap.word(count_slot, 0x54c27);
        heap.set_word(count_slot, count.wrapping_sub(1), 0x54c2e);
    } else {
        report(ctx, heap, 0x6e8a8);
    }

    set_parent(ctx, heap, child, 0, u32::MAX);
    let mut first = parent;
    if query(ctx, heap, parent, 6, &mut first) == 0 {
        report(ctx, heap, 0x6e850);
    }
    notify(ctx, heap, first, child, 3);
    let mut second = entry_ecx;
    query(ctx, heap, parent, 6, &mut second);
    notify(ctx, heap, child, second, 7);
    mark_dirty(ctx, heap, child);
    1
}

#[cfg(test)]
mod tests;
