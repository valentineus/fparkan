//! Terrain's world singleton and world-data copy.

use crate::ngi32::driver::Heap;

pub mod collect;
pub mod ray;

/// Terrain.dll RVA 0x11240. Copy 24 DWORDs forward and return the interface in EAX.
pub fn copy_world_data_11240(heap: &mut Heap, interface: u32, _selector: u32, out: u32) -> u32 {
    let source = interface.wrapping_add(0x7a48);
    for index in 0..0x18 {
        let src = source.wrapping_add(index * 4);
        let dst = out.wrapping_add(index * 4);
        // MOVSD reads a whole DWORD before writing it, including at unaligned addresses.
        let value = u32::from_le_bytes([
            heap.byte(src, 0x11255),
            heap.byte(src.wrapping_add(1), 0x11255),
            heap.byte(src.wrapping_add(2), 0x11255),
            heap.byte(src.wrapping_add(3), 0x11255),
        ]);
        if let Err(address) = heap.try_store_u32(dst, value) {
            panic!("Terrain.dll RVA 0x11255: write to unmapped address {address:#x}");
        }
    }
    interface
}

/// Terrain.dll RVA 0x166a0. Construct and publish the world on the first request.
pub fn get_world_166a0(
    heap: &mut Heap,
    image: u32,
    mut allocate: impl FnMut(&mut Heap, u32, u32) -> u32,
    get_queue: impl FnOnce(&mut Heap) -> u32,
) -> u32 {
    let world_slot = image.wrapping_add(0x71a80);
    let initialized = image.wrapping_add(0x71a84);
    if heap.word(initialized, 0x166a0) != 0 {
        return heap.word(world_slot, 0x166a9);
    }
    let world = allocate(heap, 0x94, 0x166b5);
    if world == 0 {
        heap.set_word(initialized, 1, 0x1674c);
        heap.set_word(world_slot, 0, 0x16756);
        return 0;
    }
    heap.set_word(world, image.wrapping_add(0x6465c), 0x166c7);
    for index in 0..3 {
        let entry = world.wrapping_add(0x1c + index * 0x14);
        heap.set_word(entry, 0, 0x166d8);
        heap.set_word(entry.wrapping_add(4), 0xffff_fffe, 0x166de);
        heap.set_word(entry.wrapping_add(8), u32::MAX, 0x166e5);
        heap.set_word(entry.wrapping_add(0xc), u32::MAX, 0x166e8);
        heap.set_word(entry.wrapping_add(0x10), u32::MAX, 0x166eb);
    }
    let allocation = allocate(heap, 0xc8, 0x166f9);
    heap.set_word(world.wrapping_add(0x88), allocation, 0x16701);
    heap.set_word(world.wrapping_add(0x90), 0x32, 0x16707);
    heap.set_word(world.wrapping_add(0x8c), 0, 0x16711);
    heap.set_word(world, image.wrapping_add(0x64628), 0x1671b);
    heap.set_word(world.wrapping_add(4), 0, 0x16721);
    let queue = get_queue(heap);
    heap.set_word(world.wrapping_add(8), queue, 0x1672d);
    heap.set_word(world.wrapping_add(0xc), 0x4120_0000, 0x16732);
    heap.set_word(world_slot, world, 0x16739);
    heap.set_word(initialized, 1, 0x1673e);
    world
}

/// Terrain.dll RVA 0x16760. Release the owned storage when present.
pub fn destroy_world_16760(
    heap: &mut Heap,
    owner: u32,
    image: u32,
    incoming_eax: u32,
    mut delete: impl FnMut(&mut Heap, u32, u32) -> u32,
) -> u32 {
    heap.set_word(owner, image.wrapping_add(0x64628), 0x16760);
    let allocation = heap.word(owner.wrapping_add(0x88), 0x16766);
    if allocation == 0 {
        return incoming_eax;
    }
    delete(heap, allocation, 0x16771)
}

/// Terrain.dll RVA 0x167d0. Reset the initialized flag and release the supplied world.
pub fn release_world_167d0(
    heap: &mut Heap,
    owner: u32,
    image: u32,
    incoming_eax: u32,
    mut delete: impl FnMut(&mut Heap, u32, u32) -> u32,
) -> u32 {
    heap.set_word(image.wrapping_add(0x71a84), 0, 0x167d5);
    if owner != 0 {
        destroy_world_16760(heap, owner, image, incoming_eax, &mut delete);
        delete(heap, owner, 0x167e7);
    }
    0
}

/// Terrain.dll RVA 0x17ac0, virtual slot +0x10. Store the address of the
/// world's scalar in `output` and return the same address in EAX.
pub fn world_scalar_address_17ac0(heap: &mut Heap, world: u32, output: u32) -> u32 {
    let address = world.wrapping_add(0xc);
    heap.try_store_u32(output, address).unwrap_or_else(|fault| {
        panic!("Terrain.dll RVA 0x17acb: write to unmapped address {fault:#x}")
    });
    address
}

/// Terrain.dll RVA 0x17ad0, virtual slot +0x14. Copy the input word to the
/// world's scalar. EAX retains the input address.
pub fn set_world_scalar_17ad0(heap: &mut Heap, world: u32, input: u32) -> u32 {
    let value = u32::from_le_bytes(std::array::from_fn(|i| {
        heap.byte(input.wrapping_add(i as u32), 0x17ad8)
    }));
    let address = world.wrapping_add(0xc);
    heap.try_store_u32(address, value).unwrap_or_else(|fault| {
        panic!("Terrain.dll RVA 0x17ada: write to unmapped address {fault:#x}")
    });
    input
}

#[cfg(test)]
mod tests;
