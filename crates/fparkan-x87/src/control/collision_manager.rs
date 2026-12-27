use crate::ngi32::driver::Heap;

fn write_word(heap: &mut Heap, address: u32, value: u32, rva: u32) {
    heap.try_store_u32(address, value).unwrap_or_else(|at| {
        panic!("Control.dll RVA {rva:#x}: access to unmapped write address {at:#x}")
    });
}

/// Control.dll RVA 0x1cd50. Construct the 0x44-byte collision manager in place.
/// The first secondary table is installed before its final table replaces it.
pub fn construct_1cd50(heap: &mut Heap, this: u32, scene: u32, image: u32) -> u32 {
    let table = |rva| image.wrapping_add(rva);
    // Destination offset, instruction RVA, stored word, in native order.
    let writes = [
        (0x04, 0x1cd56, table(0x3b678)),
        (0x08, 0x1cd5d, scene),
        (0x0c, 0x1cd62, 0),
        (0x10, 0x1cd65, 0),
        (0x14, 0x1cd68, 0),
        (0x18, 0x1cd6b, 0),
        (0x20, 0x1cd6e, 0),
        (0x24, 0x1cd71, 0),
        (0x28, 0x1cd74, 0),
        (0x1c, 0x1cd77, table(0x3c1a0)),
        (0x30, 0x1cd7e, 0),
        (0x34, 0x1cd81, 0),
        (0x38, 0x1cd84, 0),
        (0x2c, 0x1cd87, table(0x3c19c)),
        (0x3c, 0x1cd8e, 0),
        (0x40, 0x1cd91, 0),
        (0x00, 0x1cd94, table(0x3c178)),
        (0x04, 0x1cd9a, table(0x3c170)),
    ];
    for (offset, rva, value) in writes {
        write_word(heap, this.wrapping_add(offset), value, rva);
    }
    this
}

/// Control.dll RVA 0x325d0, CreateCollManager. Allocation receives the
/// requested byte count and the RVA of the native call instruction.
pub fn create_coll_manager_325d0(
    heap: &mut Heap,
    scene: u32,
    image: u32,
    allocate: impl FnOnce(&mut Heap, u32, u32) -> u32,
) -> u32 {
    let object = allocate(heap, 0x44, 0x325d2);
    if object == 0 {
        return 0;
    }
    let result = construct_1cd50(heap, object, scene, image);
    if result == 0 {
        return 0;
    }
    result.wrapping_add(4)
}

/// Control.dll RVA 0x1cdb0. Query through the secondary interface.
pub fn query_1cdb0(heap: &mut Heap, secondary: u32, id: u32, out: u32) -> u32 {
    if id == 0 {
        write_word(heap, out, secondary.wrapping_sub(4), 0x1cdde);
        return 1;
    }
    if id == 0x203 {
        write_word(heap, out, secondary.wrapping_sub(4), 0x1cdc8);
        return 1;
    }
    0
}

pub mod lifetime;
pub mod message;

#[cfg(test)]
mod tests;
