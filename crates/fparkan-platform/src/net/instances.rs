//! Net.dll's offline network-instance list.

/// Access to the original 32-bit address space and CRT allocation.
pub trait InstanceMemory {
    /// Read a dword at the instruction identified by `rva`.
    fn read_word(&mut self, address: u32, rva: u32) -> u32;
    /// Read one byte at the instruction identified by `rva`.
    fn read_byte(&mut self, address: u32, rva: u32) -> u8;
    /// Write a dword at the instruction identified by `rva`.
    fn write_word(&mut self, address: u32, value: u32, rva: u32);
    /// Write one byte at the instruction identified by `rva`.
    fn write_byte(&mut self, address: u32, value: u8, rva: u32);
    /// CRT operator new, with the size and native call-site RVA.
    fn allocate(&mut self, size: u32, rva: u32) -> u32;
    /// Release a block, with the native call-site RVA. A null block is a no-op.
    fn free(&mut self, address: u32, rva: u32);
}

/// Net.dll RVA 0x48f0. Initialize the sentinel and the list globals.
pub fn initialize_48f0(memory: &mut impl InstanceMemory, image: u32, incoming_ecx: u32) -> u32 {
    memory.write_byte(
        image.wrapping_add(0x21008),
        (incoming_ecx >> 24) as u8,
        0x48f7,
    );
    let head = memory.allocate(0x0c, 0x48fc);
    memory.write_word(head, head, 0x4901);
    memory.write_word(head.wrapping_add(4), head, 0x4903);
    memory.write_word(image.wrapping_add(0x2100c), head, 0x4906);
    memory.write_word(image.wrapping_add(0x21010), 0, 0x490b);
    head
}

/// Net.dll RVA 0x78c0, GetNetworkInterface. The matching node is read again
/// after comparing the owner's index.
pub fn get_network_interface_78c0(memory: &mut impl InstanceMemory, image: u32, index: u32) -> u32 {
    let head = memory.read_word(image.wrapping_add(0x2100c), 0x78c0);
    let mut node = memory.read_word(head, 0x78c7);
    if node == head {
        return 0;
    }
    loop {
        let owner = memory.read_word(node.wrapping_add(8), 0x78d1);
        if memory.read_word(owner.wrapping_add(4), 0x78d4) == index {
            return memory.read_word(node.wrapping_add(8), 0x78e5);
        }
        node = memory.read_word(node, 0x78d9);
        if node == head {
            return 0;
        }
    }
}

/// Net.dll RVA 0x4990. Construct an offline owner and its nested sentinel.
/// An allocation that would lead to a null write stops at its native RVA.
pub fn construct_network_4990(
    memory: &mut impl InstanceMemory,
    image: u32,
    owner: u32,
    parameter: u32,
    index: u32,
) -> Result<u32, u32> {
    memory.write_word(owner, image.wrapping_add(0xe768), 0x499e);
    memory.write_byte(owner.wrapping_add(0x3848), parameter as u8, 0x49a4);
    let nested = memory.allocate(0x118, 0x49aa);
    if nested == 0 {
        return Err(0x49b8);
    }
    memory.write_word(nested, nested, 0x49b8);
    memory.write_word(nested.wrapping_add(4), nested, 0x49ba);
    memory.write_word(owner.wrapping_add(0x384c), nested, 0x49bd);
    memory.write_word(owner.wrapping_add(0x3850), 0, 0x49c3);
    memory.write_word(owner, image.wrapping_add(0xe6d8), 0x49c9);
    memory.write_word(owner.wrapping_add(8), parameter, 0x49cf);
    let value = memory.read_word(image.wrapping_add(0xe7f8), 0x49d2);
    memory.write_word(owner.wrapping_add(0x10), value, 0x49db);
    let value = memory.read_word(image.wrapping_add(0xe7fc), 0x49de);
    memory.write_word(owner.wrapping_add(0x14), value, 0x49e4);
    let value = memory.read_word(image.wrapping_add(0xe800), 0x49e7);
    memory.write_word(owner.wrapping_add(0x18), value, 0x49ed);
    let value = memory.read_word(image.wrapping_add(0xe804), 0x49f0);
    memory.write_byte(owner.wrapping_add(0xc), 0, 0x49f6);
    memory.write_byte(owner.wrapping_add(0x20), 0, 0x49f9);
    memory.write_word(owner.wrapping_add(0x1c), value, 0x49fc);
    memory.write_byte(owner.wrapping_add(0x21), 0, 0x49ff);
    memory.write_byte(owner.wrapping_add(0x22), 1, 0x4a02);
    for row in 0..10 {
        let start = owner.wrapping_add(0x28 + row * 0x59c);
        memory.write_word(start.wrapping_sub(4), 0, 0x4a0e);
        let value = memory.read_word(image.wrapping_add(0xe7f8), 0x4a11);
        memory.write_word(start, value, 0x4a1f);
        let value = memory.read_word(image.wrapping_add(0xe7fc), 0x4a21);
        memory.write_word(start.wrapping_add(4), value, 0x4a27);
        let value = memory.read_word(image.wrapping_add(0xe800), 0x4a2a);
        memory.write_word(start.wrapping_add(8), value, 0x4a30);
        let value = memory.read_word(image.wrapping_add(0xe804), 0x4a33);
        memory.write_word(start.wrapping_add(0x10), 0, 0x4a39);
        memory.write_word(start.wrapping_add(0x590), 0, 0x4a3f);
        memory.write_word(start.wrapping_add(0x594), 0, 0x4a42);
        memory.write_word(start.wrapping_add(0xc), value, 0x4a45);
    }
    memory.write_word(owner.wrapping_add(0x3840), u32::MAX, 0x4a51);
    memory.write_word(owner.wrapping_add(0x3858), u32::MAX, 0x4a57);
    memory.write_byte(owner.wrapping_add(0x3844), 0, 0x4a5d);
    memory.write_word(owner.wrapping_add(0x383c), 0, 0x4a63);
    memory.write_word(owner.wrapping_add(0x39e8), 0, 0x4a69);
    memory.write_word(owner.wrapping_add(0x39ec), 0, 0x4a6f);
    memory.write_word(owner.wrapping_add(4), index, 0x4a75);
    memory.write_word(owner.wrapping_add(0x39f0), 60000, 0x4a78);
    memory.write_word(owner.wrapping_add(0x3854), 0, 0x4a82);
    memory.write_word(owner.wrapping_add(0x385c), 8, 0x4a88);
    memory.write_byte(owner.wrapping_add(0x3860), 0, 0x4a92);
    memory.write_byte(owner.wrapping_add(0x3960), 0, 0x4a98);
    memory.write_word(owner.wrapping_add(0x3964), 0, 0x4a9e);
    memory.write_byte(owner.wrapping_add(0x3968), 0, 0x4aa4);
    memory.write_byte(owner.wrapping_add(0x39a8), 0, 0x4aaa);
    Ok(owner)
}

/// Net.dll RVA 0x7820, CreateNetworkInstance. Unsupported allocation failure
/// stops at the original error-reporting or null-write instruction.
pub fn create_network_instance_7820(
    memory: &mut impl InstanceMemory,
    image: u32,
    parameter: u32,
    index: u32,
) -> Result<u32, u32> {
    if get_network_interface_78c0(memory, image, index) != 0 {
        return Ok(0);
    }
    let owner = memory.allocate(0x3a44, 0x783b);
    if owner == 0 {
        return Err(0x78a4);
    }
    let owner = construct_network_4990(memory, image, owner, parameter, index)?;
    if owner == 0 {
        return Err(0x78a4);
    }
    let head = memory.read_word(image.wrapping_add(0x2100c), 0x785a);
    let old_tail = memory.read_word(head.wrapping_add(4), 0x7863);
    let node = memory.allocate(0x0c, 0x7866);
    if node == 0 {
        return Err(0x786e);
    }
    memory.write_word(node, head, 0x786e);
    let tail = if old_tail == 0 { node } else { old_tail };
    memory.write_word(node.wrapping_add(4), tail, 0x7876);
    memory.write_word(head.wrapping_add(4), node, 0x7879);
    let tail = memory.read_word(node.wrapping_add(4), 0x787c);
    memory.write_word(tail, node, 0x7880);
    let owner_slot = node.wrapping_add(8);
    if owner_slot != 0 {
        memory.write_word(owner_slot, owner, 0x7889);
    }
    let count = memory.read_word(image.wrapping_add(0x21010), 0x788b);
    memory.write_word(image.wrapping_add(0x21010), count.wrapping_add(1), 0x7891);
    Ok(owner)
}

/// Net.dll RVA 0x4ad0, the four-word offline setup slot.
pub fn setup_network_4ad0(
    memory: &mut impl InstanceMemory,
    owner: u32,
    words: [u32; 4],
    incoming_eax: u32,
) -> u32 {
    let flag = memory.read_byte(owner.wrapping_add(0xc), 0x4ad0);
    if flag != 0 {
        return (incoming_eax & !0xff) | u32::from(flag);
    }
    memory.write_byte(owner.wrapping_add(0xc), 1, 0x4ade);
    for (i, rva) in [0x4ae2, 0x4ae8, 0x4aef, 0x4af6].into_iter().enumerate() {
        memory.write_word(owner.wrapping_add(0x10 + i as u32 * 4), words[i], rva);
    }
    owner.wrapping_add(0x10)
}

// Resolve only the established offline table. Other tables require their own
// implementation and must not silently dispatch to the offline function.
fn offline_slot(
    memory: &mut impl InstanceMemory,
    image: u32,
    owner: u32,
    slot: u32,
    expected: u32,
    load_rva: u32,
    call_rva: u32,
) -> Result<(), u32> {
    let table = memory.read_word(owner, load_rva);
    if table != image.wrapping_add(0xe6d8) {
        return Err(call_rva);
    }
    let entry = memory.read_word(table.wrapping_add(slot), call_rva);
    if entry != image.wrapping_add(expected) {
        return Err(call_rva);
    }
    Ok(())
}

/// Net.dll RVA 0x5a20. The offline object takes one of these early returns.
pub fn service_messages_5a20(memory: &mut impl InstanceMemory, owner: u32) -> Result<(), u32> {
    if memory.read_byte(owner.wrapping_add(0x21), 0x5a29) == 0 {
        return Ok(());
    }
    if (memory.read_word(owner.wrapping_add(0x3840), 0x5a34) as i32) < 0 {
        return Ok(());
    }
    if memory.read_byte(owner.wrapping_add(0x22), 0x5a42) != 0 {
        return Ok(());
    }
    memory.write_byte(owner.wrapping_add(0x22), 1, 0x5a4d);
    Err(0x5a51)
}

/// Net.dll RVA 0x6d20. With mode -1, AL is cleared and the two output
/// locations remain untouched. The other path calls an external interface.
pub fn query_message_queue_6d20(
    memory: &mut impl InstanceMemory,
    owner: u32,
    incoming_eax: u32,
) -> Result<u32, u32> {
    if memory.read_word(owner.wrapping_add(0x3858), 0x6d24) == u32::MAX {
        Ok(incoming_eax & !0xff)
    } else {
        Err(0x6d60)
    }
}

/// Net.dll RVA 0x71a0. Free the per-player allocations in slot order.
pub fn clear_players_71a0(memory: &mut impl InstanceMemory, owner: u32) {
    let mut index = 0u32;
    let mut count = memory.read_word(owner.wrapping_add(0x383c), 0x71a9);
    while index < count {
        let slot = owner.wrapping_add(index.wrapping_mul(0x59c));
        let pointer = memory.read_word(slot.wrapping_add(0x24), 0x71b5);
        if pointer != 0 {
            memory.free(pointer, 0x71bd);
            memory.write_word(slot.wrapping_add(0x24), 0, 0x71c5);
        }
        let pointer = memory.read_word(slot.wrapping_add(0x38), 0x71c8);
        if pointer != 0 {
            memory.free(pointer, 0x71cf);
            memory.write_word(slot.wrapping_add(0x38), 0, 0x71d7);
        }
        let pointer = memory.read_word(slot.wrapping_add(0x5b8), 0x71d9);
        if pointer != 0 {
            memory.free(pointer, 0x71e4);
            memory.write_word(slot.wrapping_add(0x5b8), 0, 0x71ec);
            memory.write_word(slot.wrapping_add(0x5bc), 0, 0x71f2);
        }
        index = index.wrapping_add(1);
        count = memory.read_word(owner.wrapping_add(0x383c), 0x71f8);
    }
    memory.write_byte(owner.wrapping_add(0x3844), 0, 0x720a);
    memory.write_word(owner.wrapping_add(0x383c), 0, 0x7210);
    memory.write_word(owner.wrapping_add(0x3840), u32::MAX, 0x7216);
}

/// Net.dll RVA 0x4eb0. Stop an offline owner and empty its message ring.
pub fn stop_network_4eb0(
    memory: &mut impl InstanceMemory,
    image: u32,
    owner: u32,
) -> Result<(), u32> {
    offline_slot(memory, image, owner, 0x70, 0x5a20, 0x4eb8, 0x4eba)?;
    service_messages_5a20(memory, owner)?;
    if memory.read_word(owner.wrapping_add(0x39ec), 0x4ebd) != 0 {
        return Err(0x4ece);
    }
    loop {
        offline_slot(memory, image, owner, 0x68, 0x6d20, 0x4ed4, 0x4ee4)?;
        let eax = query_message_queue_6d20(memory, owner, image.wrapping_add(0xe6d8))?;
        if eax as u8 == 0 {
            break;
        }
    }
    if memory.read_byte(owner.wrapping_add(0x3960), 0x4ef3) != 0 {
        return Err(0x4f1f);
    }
    if memory.read_word(owner.wrapping_add(0x3858), 0x4f60) != u32::MAX {
        return Err(0x4f6d);
    }
    let head = memory.read_word(owner.wrapping_add(0x384c), 0x4f70);
    let mut node = memory.read_word(head, 0x4f76);
    while node != head {
        let next = memory.read_word(node, 0x4f7e);
        let previous = memory.read_word(node.wrapping_add(4), 0x4f81);
        let forward = memory.read_word(node, 0x4f84);
        memory.write_word(previous, forward, 0x4f86);
        let forward = memory.read_word(node, 0x4f88);
        let previous = memory.read_word(node.wrapping_add(4), 0x4f8a);
        memory.write_word(forward.wrapping_add(4), previous, 0x4f8d);
        memory.free(node, 0x4f90);
        let count = memory.read_word(owner.wrapping_add(0x3850), 0x4f95);
        memory.write_word(owner.wrapping_add(0x3850), count.wrapping_sub(1), 0x4fa1);
        node = next;
    }
    memory.write_word(owner.wrapping_add(0x3854), 0, 0x4fab);
    clear_players_71a0(memory, owner);
    Ok(())
}

/// Net.dll RVA 0x4e40. Destroy the nested list and restore the final table.
pub fn destroy_network_4e40(memory: &mut impl InstanceMemory, image: u32, owner: u32) {
    memory.write_word(owner, image.wrapping_add(0xe6d8), 0x4e45);
    let head = memory.read_word(owner.wrapping_add(0x384c), 0x4e4b);
    let mut node = memory.read_word(head, 0x4e51);
    while node != head {
        let next = memory.read_word(node, 0x4e59);
        let previous = memory.read_word(node.wrapping_add(4), 0x4e5c);
        let forward = memory.read_word(node, 0x4e5f);
        memory.write_word(previous, forward, 0x4e61);
        let forward = memory.read_word(node, 0x4e63);
        let previous = memory.read_word(node.wrapping_add(4), 0x4e65);
        memory.write_word(forward.wrapping_add(4), previous, 0x4e68);
        memory.free(node, 0x4e6b);
        let count = memory.read_word(owner.wrapping_add(0x3850), 0x4e70);
        memory.write_word(owner.wrapping_add(0x3850), count.wrapping_sub(1), 0x4e7c);
        node = next;
    }
    let head = memory.read_word(owner.wrapping_add(0x384c), 0x4e84);
    memory.free(head, 0x4e8b);
    memory.write_word(owner.wrapping_add(0x384c), 0, 0x4e95);
    memory.write_word(owner.wrapping_add(0x3850), 0, 0x4e9b);
}

/// Net.dll RVA 0x4d90. Release the owner after unlinking its registered node.
pub fn release_network_4d90(
    memory: &mut impl InstanceMemory,
    image: u32,
    owner: u32,
) -> Result<u32, u32> {
    offline_slot(memory, image, owner, 0x54, 0x4eb0, 0x4d93, 0x4d95)?;
    stop_network_4eb0(memory, image, owner)?;
    if memory.read_word(owner.wrapping_add(0x39ec), 0x4d98) != 0 {
        return Err(0x4da5);
    }
    if memory.read_word(owner.wrapping_add(0x39e8), 0x4db2) != 0 {
        return Err(0x4dbf);
    }
    memory.write_byte(owner.wrapping_add(0x21), 0, 0x4dcc);
    let head = memory.read_word(image.wrapping_add(0x2100c), 0x4dd0);
    let mut node = memory.read_word(head, 0x4dd6);
    let initially_empty = node == head;
    while node != head {
        if memory.read_word(node.wrapping_add(8), 0x4ddc) == owner {
            let previous = memory.read_word(node.wrapping_add(4), 0x4dfb);
            let forward = memory.read_word(node, 0x4dfe);
            memory.write_word(previous, forward, 0x4e01);
            let forward = memory.read_word(node, 0x4e03);
            let previous = memory.read_word(node.wrapping_add(4), 0x4e05);
            memory.write_word(forward.wrapping_add(4), previous, 0x4e08);
            memory.free(node, 0x4e0b);
            let count = memory.read_word(image.wrapping_add(0x21010), 0x4e10);
            memory.write_word(image.wrapping_add(0x21010), count.wrapping_sub(1), 0x4e19);
            destroy_network_4e40(memory, image, owner);
            memory.free(owner, 0x4e26);
            return Ok(0);
        }
        node = memory.read_word(node, 0x4de1);
    }
    destroy_network_4e40(memory, image, owner);
    memory.free(owner, if initially_empty { 0x4e26 } else { 0x4def });
    Ok(0)
}

/// Net.dll RVA 0x4930. The CRT frees list nodes and the sentinel on detach.
/// It does not release the owners stored in those nodes.
pub fn destroy_network_globals_4930(memory: &mut impl InstanceMemory, image: u32) {
    let head = memory.read_word(image.wrapping_add(0x2100c), 0x4932);
    let mut node = memory.read_word(head, 0x4938);
    let initially_empty = node == head;
    while node != head {
        let next = memory.read_word(node, 0x4940);
        let previous = memory.read_word(node.wrapping_add(4), 0x4943);
        let forward = memory.read_word(node, 0x4946);
        memory.write_word(previous, forward, 0x4948);
        let forward = memory.read_word(node, 0x494a);
        let previous = memory.read_word(node.wrapping_add(4), 0x494c);
        memory.write_word(forward.wrapping_add(4), previous, 0x494f);
        memory.free(node, 0x4952);
        let count = memory.read_word(image.wrapping_add(0x21010), 0x4957);
        memory.write_word(image.wrapping_add(0x21010), count.wrapping_sub(1), 0x4963);
        node = next;
    }
    let head = if initially_empty {
        head
    } else {
        memory.read_word(image.wrapping_add(0x2100c), 0x496b)
    };
    memory.free(head, 0x4972);
    memory.write_word(image.wrapping_add(0x2100c), 0, 0x497c);
    memory.write_word(image.wrapping_add(0x21010), 0, 0x4981);
}

#[cfg(test)]
mod tests;
