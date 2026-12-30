//! Net.dll's shutdown path. External calls retain the original virtual targets.

use super::{clear_players_71a0, destroy_network_4e40, offline_slot, InstanceMemory};

/// Output locations can alias in the original address space. Locals represent
/// the two stack words in StopNetwork. None denotes an unwritten stack word.
pub enum QueueOutputs<'a> {
    Memory {
        first: u32,
        second: u32,
    },
    Locals {
        first: &'a mut Option<u32>,
        second: &'a mut Option<u32>,
    },
}

impl QueueOutputs<'_> {
    pub fn write_first(&mut self, memory: &mut impl InstanceMemory, value: u32) {
        match self {
            Self::Memory { first, .. } => memory.write_word(*first, value, 0x6d41),
            Self::Locals { first, .. } => **first = Some(value),
        }
    }

    pub fn write_second(&mut self, memory: &mut impl InstanceMemory, value: u32) {
        match self {
            Self::Memory { second, .. } => memory.write_word(*second, value, 0x6d47),
            Self::Locals { second, .. } => **second = Some(value),
        }
    }
}

/// Calls unavailable in the address-space model. Implementations must perform
/// the indicated call, including reentrant changes. An error marks an unhandled
/// boundary and may leave earlier writes in place.
pub trait NetworkShutdownHost: InstanceMemory {
    /// Read a COM interface or vtable word. Unmapped addresses stop at the
    /// supplied instruction RVA without using the infallible memory model.
    fn read_interface_word(&mut self, _address: u32, rva: u32) -> Result<u32, u32> {
        Err(rva)
    }

    fn get_message_queue(
        &mut self,
        _interface: u32,
        _target: u32,
        _from: u32,
        _to: u32,
        _flags: u32,
        _outputs: &mut QueueOutputs<'_>,
        rva: u32,
    ) -> Result<i32, u32> {
        Err(rva)
    }
    fn direct_play_call(
        &mut self,
        _interface: u32,
        _target: u32,
        _call: DirectPlayCall,
        rva: u32,
    ) -> Result<i32, u32> {
        Err(rva)
    }
    fn report_hresult(&mut self, _message: u32, _result: i32, rva: u32) -> Result<u32, u32> {
        Err(rva)
    }
    fn report_message(&mut self, _message: u32, rva: u32) -> Result<u32, u32> {
        Err(rva)
    }
    fn sleep(&mut self, _milliseconds: u32, rva: u32) -> Result<u32, u32> {
        Err(rva)
    }
    /// The full +0x5a20 implementation is required when messages are active.
    fn service_messages(&mut self, _owner: u32, rva: u32) -> Result<(), u32> {
        Err(rva)
    }
    /// Dispatch +0x6580 with the original EDX stack word and three stack args.
    fn receive_message(
        &mut self,
        _owner: u32,
        _from: &mut Option<u32>,
        _player: u32,
        _buffer: u32,
        _size: &mut u32,
        rva: u32,
    ) -> Result<u32, u32> {
        Err(rva)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectPlayCall {
    Cancel { first: u32, last: u32 },
    Close,
    DestroyPlayer { player: u32 },
    Release,
}

fn interface_target(
    host: &mut impl NetworkShutdownHost,
    interface: u32,
    slot: u32,
    load_rva: u32,
    call_rva: u32,
) -> Result<u32, u32> {
    if interface == 0 {
        return Err(load_rva);
    }
    let table = host.read_interface_word(interface, load_rva)?;
    if table == 0 {
        return Err(call_rva);
    }
    let target = host.read_interface_word(table.wrapping_add(slot), call_rva)?;
    if target == 0 {
        return Err(call_rva);
    }
    Ok(target)
}

/// Net.dll +0x6d20. `mode` is the incoming DL byte. The output locations are
/// cleared in order only on the active path. The original tests HRESULT sign.
pub fn query_message_queue_6d20(
    host: &mut impl NetworkShutdownHost,
    image: u32,
    owner: u32,
    mode: u8,
    mut outputs: QueueOutputs<'_>,
    incoming_eax: u32,
) -> Result<u32, u32> {
    if host.read_word(owner.wrapping_add(0x3858), 0x6d24) == u32::MAX {
        return Ok(incoming_eax & !0xff);
    }
    if matches!(outputs, QueueOutputs::Memory { first: 0, .. }) {
        return Err(0x6d41);
    }
    outputs.write_first(host, 0);
    if matches!(outputs, QueueOutputs::Memory { second: 0, .. }) {
        return Err(0x6d47);
    }
    outputs.write_second(host, 0);
    let interface = host.read_word(owner.wrapping_add(0x39ec), 0x6d4d);
    let target = interface_target(host, interface, 0xc8, 0x6d58, 0x6d60)?;
    let result = host.get_message_queue(
        interface,
        target,
        0,
        0,
        if mode != 0 { 1 } else { 2 },
        &mut outputs,
        0x6d60,
    )?;
    if result >= 0 {
        return Ok(((result as u32) & !0xff) | 1);
    }
    let table = host.read_word(owner, 0x6d6d);
    if table == 0 {
        return Err(0x6d71);
    }
    let target = host.read_word(table.wrapping_add(0x0c), 0x6d71);
    if table != image.wrapping_add(0xe6d8) || target != image.wrapping_add(0x4d40) {
        return Err(0x6d71);
    }
    let flag = host.read_byte(owner.wrapping_add(0x20), 0x4d40);
    let eax = if flag != 0 {
        table
    } else {
        host.report_hresult(image.wrapping_add(0x11470), result, 0x6d7e)?
    };
    Ok(eax & !0xff)
}

fn destroy_player_6520(
    host: &mut impl NetworkShutdownHost,
    image: u32,
    owner: u32,
    incoming_eax: u32,
) -> Result<u32, u32> {
    if host.read_byte(owner.wrapping_add(0x3960), 0x6526) == 0 {
        return Ok(incoming_eax & !0xff);
    }
    let interface = host.read_word(owner.wrapping_add(0x39ec), 0x6533);
    let player = host.read_word(owner.wrapping_add(0x3964), 0x6539);
    let target = interface_target(host, interface, 0x24, 0x6541, 0x6543)?;
    let result = host.direct_play_call(
        interface,
        target,
        DirectPlayCall::DestroyPlayer { player },
        0x6543,
    )?;
    if result < 0 {
        return Ok(host.report_hresult(image.wrapping_add(0x113f8), result, 0x6550)? & !0xff);
    }
    host.write_byte(owner.wrapping_add(0x3960), 0, 0x655d);
    host.write_byte(owner.wrapping_add(0x3968), 0, 0x6563);
    host.write_byte(owner.wrapping_add(0x39a8), 0, 0x6569);
    host.write_word(owner.wrapping_add(0x3964), 0, 0x656f);
    Ok(((result as u32) & !0xff) | 1)
}

fn close_session_5fb0(
    host: &mut impl NetworkShutdownHost,
    image: u32,
    owner: u32,
    incoming_eax: u32,
) -> Result<u32, u32> {
    if host.read_byte(owner.wrapping_add(0x21), 0x5fb3) == 0 {
        return Ok(host.report_message(image.wrapping_add(0x11190), 0x5fbf)? & !0xff);
    }
    if host.read_word(owner.wrapping_add(0x3858), 0x5fcb) == u32::MAX {
        return Ok(incoming_eax & !0xff);
    }
    let interface = host.read_word(owner.wrapping_add(0x39ec), 0x5fd8);
    let target = interface_target(host, interface, 0x10, 0x5fdf, 0x5fe1)?;
    host.direct_play_call(interface, target, DirectPlayCall::Close, 0x5fe1)?;
    let eax = host.sleep(1000, 0x5fe9)?;
    host.write_word(owner.wrapping_add(0x3858), u32::MAX, 0x5fef);
    host.write_word(owner.wrapping_add(0x385c), 8, 0x5ff9);
    host.write_byte(owner.wrapping_add(0x3860), 0, 0x6003);
    Ok((eax & !0xff) | 1)
}

/// Net.dll +0x4eb0. Dispatches only the established offline owner's slots.
/// The host must supply the complete active service and receive operations.
pub fn stop_network_4eb0(
    host: &mut impl NetworkShutdownHost,
    image: u32,
    owner: u32,
) -> Result<(), u32> {
    offline_slot(host, image, owner, 0x70, 0x5a20, 0x4eb8, 0x4eba)?;
    host.service_messages(owner, 0x4eba)?;
    let interface = host.read_word(owner.wrapping_add(0x39ec), 0x4ebd);
    if interface != 0 {
        let target = interface_target(host, interface, 0xcc, 0x4ec7, 0x4ece)?;
        host.direct_play_call(
            interface,
            target,
            DirectPlayCall::Cancel { first: 0, last: 0 },
            0x4ece,
        )?;
    }
    let mut count = None;
    let mut from = None;
    loop {
        offline_slot(host, image, owner, 0x68, 0x6d20, 0x4ed4, 0x4ee4)?;
        let eax = query_message_queue_6d20(
            host,
            image,
            owner,
            1,
            QueueOutputs::Locals {
                first: &mut count,
                second: &mut from,
            },
            image.wrapping_add(0xe6d8),
        )?;
        if eax as u8 == 0 || count == Some(0) {
            break;
        }
    }
    if host.read_byte(owner.wrapping_add(0x3960), 0x4ef3) != 0 {
        let mut first = true;
        loop {
            let (load, call) = if first {
                (0x4efd, 0x4f1f)
            } else {
                (0x4f26, 0x4f3d)
            };
            offline_slot(host, image, owner, 0x58, 0x6580, load, call)?;
            let mut size = 32000;
            let eax = host.receive_message(
                owner,
                &mut from,
                owner.wrapping_add(0x3964),
                image.wrapping_add(0x19308),
                &mut size,
                call,
            )?;
            if eax as u8 == 0 {
                break;
            }
            first = false;
        }
        if host.read_byte(owner.wrapping_add(0x3960), 0x4f44) != 0 {
            offline_slot(host, image, owner, 0x50, 0x6520, 0x4f4e, 0x4f52)?;
            destroy_player_6520(host, image, owner, image.wrapping_add(0xe6d8))?;
            host.sleep(1000, 0x4f5a)?;
        }
    }
    if host.read_word(owner.wrapping_add(0x3858), 0x4f60) != u32::MAX {
        offline_slot(host, image, owner, 0x2c, 0x5fb0, 0x4f69, 0x4f6d)?;
        close_session_5fb0(host, image, owner, image.wrapping_add(0xe6d8))?;
    }
    let head = host.read_word(owner.wrapping_add(0x384c), 0x4f70);
    let mut node = host.read_word(head, 0x4f76);
    while node != head {
        let next = host.read_word(node, 0x4f7e);
        let previous = host.read_word(node.wrapping_add(4), 0x4f81);
        let forward = host.read_word(node, 0x4f84);
        host.write_word(previous, forward, 0x4f86);
        let forward = host.read_word(node, 0x4f88);
        let previous = host.read_word(node.wrapping_add(4), 0x4f8a);
        host.write_word(forward.wrapping_add(4), previous, 0x4f8d);
        host.free(node, 0x4f90);
        let count = host.read_word(owner.wrapping_add(0x3850), 0x4f95);
        host.write_word(owner.wrapping_add(0x3850), count.wrapping_sub(1), 0x4fa1);
        node = next;
    }
    host.write_word(owner.wrapping_add(0x3854), 0, 0x4fab);
    clear_players_71a0(host, owner);
    Ok(())
}

/// Net.dll +0x4d90. Release the two interfaces in order after StopNetwork.
pub fn release_network_4d90(
    host: &mut impl NetworkShutdownHost,
    image: u32,
    owner: u32,
) -> Result<u32, u32> {
    offline_slot(host, image, owner, 0x54, 0x4eb0, 0x4d93, 0x4d95)?;
    stop_network_4eb0(host, image, owner)?;
    for (offset, read, load, call, clear) in [
        (0x39ec, 0x4d98, 0x4da2, 0x4da5, 0x4da8),
        (0x39e8, 0x4db2, 0x4dbc, 0x4dbf, 0x4dc2),
    ] {
        let slot = owner.wrapping_add(offset);
        let interface = host.read_word(slot, read);
        if interface != 0 {
            let target = interface_target(host, interface, 8, load, call)?;
            host.direct_play_call(interface, target, DirectPlayCall::Release, call)?;
            host.write_word(slot, 0, clear);
        }
    }
    host.write_byte(owner.wrapping_add(0x21), 0, 0x4dcc);
    let head = host.read_word(image.wrapping_add(0x2100c), 0x4dd0);
    let mut node = host.read_word(head, 0x4dd6);
    let initially_empty = node == head;
    while node != head {
        if host.read_word(node.wrapping_add(8), 0x4ddc) == owner {
            let previous = host.read_word(node.wrapping_add(4), 0x4dfb);
            let forward = host.read_word(node, 0x4dfe);
            host.write_word(previous, forward, 0x4e01);
            let forward = host.read_word(node, 0x4e03);
            let previous = host.read_word(node.wrapping_add(4), 0x4e05);
            host.write_word(forward.wrapping_add(4), previous, 0x4e08);
            host.free(node, 0x4e0b);
            let count = host.read_word(image.wrapping_add(0x21010), 0x4e10);
            host.write_word(image.wrapping_add(0x21010), count.wrapping_sub(1), 0x4e19);
            destroy_network_4e40(host, image, owner);
            host.free(owner, 0x4e26);
            return Ok(0);
        }
        node = host.read_word(node, 0x4de1);
    }
    destroy_network_4e40(host, image, owner);
    host.free(owner, if initially_empty { 0x4e26 } else { 0x4def });
    Ok(0)
}

#[cfg(test)]
mod tests;
