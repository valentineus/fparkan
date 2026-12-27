use fparkan_x87::ngi32::driver::Heap;

pub mod commands;
pub mod frame_reset;
pub mod instance;
pub mod lifetime;
pub mod resources;
pub mod startup;
pub mod transforms;

fn write_word(heap: &mut Heap, address: u32, value: u32, rva: u32) {
    heap.try_store_u32(address, value).unwrap_or_else(|at| {
        panic!("Effect.dll RVA {rva:#x}: access to unmapped write address {at:#x}")
    });
}

/// Effect.dll RVA 0x3ae0. Construct the 0xb8-byte manager in place.
/// The intermediate interface table at +4 is replaced at the end.
pub fn construct_3ae0(heap: &mut Heap, this: u32, scene: u32, image: u32) -> u32 {
    let table = |rva| image.wrapping_add(rva);
    // Each entry is the destination offset, instruction RVA and stored word.
    let writes = [
        (0x04, 0x3aeb, table(0x1e4d8)),
        (0x08, 0x3af2, scene),
        (0x0c, 0x3af7, 0),
        (0x10, 0x3afa, 0),
        (0x14, 0x3afd, 0),
        (0x18, 0x3b00, 0),
        (0x1c, 0x3b03, 0),
        (0x20, 0x3b06, 0),
        (0x24, 0x3b09, 0),
        (0x28, 0x3b0c, 0),
        (0x2c, 0x3b0f, 0),
        (0x30, 0x3b12, 0),
        (0x34, 0x3b15, 0),
        (0x38, 0x3b18, 0),
        (0x3c, 0x3b1b, 0),
        (0x40, 0x3b1e, 0),
        (0x48, 0x3b21, 0),
        (0x4c, 0x3b24, 0),
        (0x50, 0x3b27, 0),
        (0x44, 0x3b2a, table(0x1e4d4)),
        (0x58, 0x3b31, 0),
        (0x5c, 0x3b34, 0),
        (0x60, 0x3b37, 0),
        (0x54, 0x3b3a, table(0x1e4e0)),
        (0x68, 0x3b3d, 0),
        (0x6c, 0x3b40, 0),
        (0x70, 0x3b43, 0),
        (0x64, 0x3b46, table(0x1e4e0)),
        (0x78, 0x3b49, 0),
        (0x7c, 0x3b4c, 0),
        (0x80, 0x3b4f, 0),
        (0x74, 0x3b55, table(0x1e4d0)),
        (0x88, 0x3b5c, 0),
        (0x8c, 0x3b62, 0),
        (0x90, 0x3b68, 0),
        (0x84, 0x3b6e, table(0x1e4cc)),
        (0x94, 0x3b78, 0),
        (0x98, 0x3b7e, 0xffff_fffe),
        (0xa4, 0x3b88, 0),
        (0xa0, 0x3b8e, 0),
        (0x9c, 0x3b94, 0),
        (0xa8, 0x3b9a, 8),
        (0xb4, 0x3ba4, 0),
        (0xb0, 0x3baa, 0),
        (0xac, 0x3bb0, 0),
        (0x00, 0x3bb6, table(0x1e478)),
        (0x04, 0x3bbc, table(0x1e470)),
    ];
    for (offset, rva, value) in writes {
        write_word(heap, this.wrapping_add(offset), value, rva);
    }
    this
}

/// Effect.dll RVA 0x140c0, CreateFxManager. The allocator receives the
/// requested size and the RVA of the call to operator new.
pub fn create_fx_manager_140c0(
    heap: &mut Heap,
    _p0: u32,
    _p1: u32,
    scene: u32,
    image: u32,
    allocate: impl FnOnce(&mut Heap, u32, u32) -> u32,
) -> u32 {
    let object = allocate(heap, 0xb8, 0x140c5);
    if object == 0 {
        return 0;
    }
    let result = construct_3ae0(heap, object, scene, image);
    if result == 0 {
        return 0;
    }
    result.wrapping_add(4)
}

/// Effect.dll RVA 0x3ca0. Query the interface through the secondary pointer.
pub fn query_3ca0(heap: &mut Heap, outer: u32, id: u32, out: u32) -> u32 {
    startup::query_manager_outer_3ca0(outer, id, |value, rva| {
        write_word(heap, out, value, rva);
        Ok(())
    })
    .expect("the manager's word writer returns after a successful write")
}

#[cfg(test)]
mod tests;
