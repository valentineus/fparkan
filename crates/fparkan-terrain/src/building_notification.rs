//! Building notifications and their interface queries.

use fparkan_x87::ngi32::driver::Heap;

mod geometry_36a00;

/// Nonvolatile registers and stack pointer on entry to the stdcall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildingNotificationEntry {
    pub ebx: u32,
    pub ebp: u32,
    pub esi: u32,
    pub edi: u32,
    pub esp: u32,
}

/// Registers at a return or a transferred return address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildingNotificationState {
    pub eax: u32,
    pub saved: BuildingNotificationEntry,
    pub eip: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildingNotificationOutcome {
    Returned(BuildingNotificationState),
    Transferred(BuildingNotificationState),
}

/// Live virtual call after the return address has been pushed.
/// The notification has three stack arguments, the query has one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildingNotificationCall {
    pub site: u32,
    pub receiver: u32,
    pub table: u32,
    pub method: u32,
    pub eax: u32,
    pub ecx: u32,
    pub edx: u32,
    pub esp: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub enum BuildingNotificationError<E> {
    Access { site: u32, address: u32 },
    Call { site: u32, error: E },
    VirtualReturnAccess { call_site: u32, address: u32 },
    Unported { site: u32 },
}

fn read<E>(heap: &Heap, address: u32, site: u32) -> Result<u32, BuildingNotificationError<E>> {
    let mut bytes = [0; 4];
    for (index, byte) in bytes.iter_mut().enumerate() {
        let at = address.wrapping_add(index as u32);
        if at == 0 || !heap.mapped(at) {
            return Err(BuildingNotificationError::Access { site, address: at });
        }
        *byte = heap.byte(at, site);
    }
    Ok(u32::from_le_bytes(bytes))
}

fn write<E>(
    heap: &mut Heap,
    address: u32,
    value: u32,
    site: u32,
) -> Result<(), BuildingNotificationError<E>> {
    heap.try_store_u32(address, value)
        .map_err(|address| BuildingNotificationError::Access { site, address })
}

fn finish<E>(
    heap: &Heap,
    mut saved: BuildingNotificationEntry,
    eax: u32,
) -> Result<BuildingNotificationOutcome, BuildingNotificationError<E>> {
    saved.edi = read(heap, saved.esp, 0x3536b)?;
    saved.esi = read(heap, saved.esp.wrapping_add(4), 0x3536c)?;
    saved.ebp = read(heap, saved.esp.wrapping_add(8), 0x3536d)?;
    saved.ebx = read(heap, saved.esp.wrapping_add(12), 0x3536e)?;
    let return_slot = saved.esp.wrapping_add(0xb8);
    let eip = read(heap, return_slot, 0x35375)?;
    saved.esp = return_slot.wrapping_add(16);
    Ok(BuildingNotificationOutcome::Returned(
        BuildingNotificationState { eax, saved, eip },
    ))
}

// The virtual callee performs its own stdcall return. The callback returns EAX
// and can modify the live stack, including the return address.
fn invoke<E>(
    heap: &mut Heap,
    image: u32,
    call: BuildingNotificationCall,
    return_rva: u32,
    cleanup: u32,
    saved: BuildingNotificationEntry,
    callback: &mut impl FnMut(&mut Heap, BuildingNotificationCall) -> Result<u32, E>,
) -> Result<Result<u32, BuildingNotificationOutcome>, BuildingNotificationError<E>> {
    let eax = callback(heap, call).map_err(|error| BuildingNotificationError::Call {
        site: call.site,
        error,
    })?;
    let eip = read::<E>(heap, call.esp, call.site).map_err(|error| match error {
        BuildingNotificationError::Access { address, .. } => {
            BuildingNotificationError::VirtualReturnAccess {
                call_site: call.site,
                address,
            }
        }
        other => other,
    })?;
    if eip != image.wrapping_add(return_rva) {
        let mut saved = saved;
        saved.esp = call.esp.wrapping_add(4).wrapping_add(cleanup);
        return Ok(Err(BuildingNotificationOutcome::Transferred(
            BuildingNotificationState { eax, saved, eip },
        )));
    }
    Ok(Ok(eax))
}

/// Terrain.dll +0x34f00. Notify the live agent, then query the source when
/// the building has notification records. The first sphere query is followed
/// by the geometry tree calls, which report their unported entry explicitly.
///
/// The callback dispatches the live virtual method using the supplied register
/// and stack state. It returns EAX and preserves the nonvolatile registers.
///
/// # Errors
/// Reports an access fault, a virtual-call failure, or the unported geometry path.
#[allow(clippy::too_many_arguments)]
pub fn notify_building_34f00<E>(
    heap: &mut Heap,
    image: u32,
    entry: BuildingNotificationEntry,
    mut callback: impl FnMut(&mut Heap, BuildingNotificationCall) -> Result<u32, E>,
) -> Result<BuildingNotificationOutcome, BuildingNotificationError<E>> {
    let sp = entry.esp;
    let edx = read(heap, sp.wrapping_add(8), 0x34f06)?;
    write(heap, sp.wrapping_sub(0xac), entry.ebx, 0x34f0d)?;
    write(heap, sp.wrapping_sub(0xb0), entry.ebp, 0x34f0e)?;
    write(heap, sp.wrapping_sub(0xb4), entry.esi, 0x34f0f)?;
    let building = read(heap, sp.wrapping_add(4), 0x34f10)?;
    write(heap, sp.wrapping_sub(0xb8), entry.edi, 0x34f17)?;
    let kind = read(heap, sp.wrapping_add(12), 0x34f18)?;
    let receiver = read(heap, building.wrapping_add(0x30), 0x34f1f)?;
    let frame = sp.wrapping_sub(0xb8);
    let saved = BuildingNotificationEntry {
        ebx: entry.ebx,
        ebp: entry.ebp,
        esi: building,
        edi: kind,
        esp: frame,
    };
    write(heap, frame.wrapping_sub(4), kind, 0x34f22)?;
    write(heap, frame.wrapping_sub(8), edx, 0x34f23)?;
    write(heap, frame.wrapping_sub(12), receiver, 0x34f24)?;
    let table = read(heap, receiver, 0x34f25)?;
    let method = read(heap, table.wrapping_add(0x50), 0x34f27)?;
    write(
        heap,
        frame.wrapping_sub(16),
        image.wrapping_add(0x34f2a),
        0x34f27,
    )?;
    let call = BuildingNotificationCall {
        site: 0x34f27,
        receiver,
        table,
        method,
        eax: receiver,
        ecx: table,
        edx,
        esp: frame.wrapping_sub(16),
    };
    if let Err(outcome) = invoke(heap, image, call, 0x34f2a, 12, saved, &mut callback)? {
        return Ok(outcome);
    }

    let count = read(heap, building.wrapping_add(0x60), 0x34f2a)?;
    let saved = BuildingNotificationEntry { ebp: 0, ..saved };
    if count == 0 && read(heap, building.wrapping_add(0x78), 0x34f33)? == 0 {
        return finish(heap, saved, 0);
    }
    let saved = BuildingNotificationEntry { ebx: 1, ..saved };
    if !matches!(kind, 1..=3) {
        return finish(heap, saved, count);
    }
    for (iid, local, load, push, table_site, call_site, return_rva) in [
        (0x18, 0x6c, 0x34f53, 0x34f5e, 0x34f64, 0x34f66, 0x34f68),
        (0x16, 0xa8, 0x34f70, 0x34f7e, 0x34f84, 0x34f86, 0x34f88),
    ] {
        let receiver = read(heap, frame.wrapping_add(0xc0), load)?;
        write(heap, frame.wrapping_sub(4), frame.wrapping_add(local), push)?;
        let table = read(heap, receiver, table_site)?;
        let method = read(heap, table, call_site)?;
        write(
            heap,
            frame.wrapping_sub(8),
            image.wrapping_add(return_rva),
            call_site,
        )?;
        let call = BuildingNotificationCall {
            site: call_site,
            receiver,
            table,
            method,
            eax: table,
            ecx: receiver,
            edx: iid,
            esp: frame.wrapping_sub(8),
        };
        match invoke(heap, image, call, return_rva, 4, saved, &mut callback)? {
            Err(outcome) => return Ok(outcome),
            Ok(0) => return finish(heap, saved, 0),
            Ok(_) => {}
        }
    }
    let receiver = read(heap, frame.wrapping_add(0x6c), 0x34f90)?;
    for (offset, site) in [
        (0x1c, 0x34f98),
        (0x18, 0x34fa0),
        (0x14, 0x34fa8),
        (0x20, 0x34fb0),
    ] {
        write(heap, frame.wrapping_add(offset), 0, site)?;
    }
    let table = read(heap, receiver, 0x34fb8)?;
    write(
        heap,
        frame.wrapping_sub(4),
        frame.wrapping_add(0x14),
        0x34fba,
    )?;
    write(heap, frame.wrapping_sub(8), 2, 0x34fbb)?;
    write(heap, frame.wrapping_sub(12), receiver, 0x34fbd)?;
    let method = read(heap, table.wrapping_add(0x24), 0x34fbe)?;
    write(
        heap,
        frame.wrapping_sub(16),
        image.wrapping_add(0x34fc1),
        0x34fbe,
    )?;
    let call = BuildingNotificationCall {
        site: 0x34fbe,
        receiver,
        table,
        method,
        eax: receiver,
        ecx: table,
        edx: frame.wrapping_add(0x14),
        esp: frame.wrapping_sub(16),
    };
    if let Err(outcome) = invoke(heap, image, call, 0x34fc1, 12, saved, &mut callback)? {
        return Ok(outcome);
    }
    if kind == 3 {
        write(
            heap,
            frame.wrapping_sub(4),
            frame.wrapping_add(0xc0),
            0x34fe4,
        )?;
        write(
            heap,
            frame.wrapping_sub(8),
            image.wrapping_add(0x34fea),
            0x34fe5,
        )?;
        let result = geometry_36a00::run(
            heap,
            image,
            saved.esi.wrapping_add(0x104),
            BuildingNotificationEntry {
                esp: frame.wrapping_sub(8),
                ..saved
            },
        )?;
        if result.eip != image.wrapping_add(0x34fea) {
            return Ok(BuildingNotificationOutcome::Transferred(result));
        }
        return Err(BuildingNotificationError::Unported { site: 0x3508c });
    }

    let source = read(heap, frame.wrapping_add(0xc0), 0x34fef)?;
    for (offset, value, site) in [
        (0x60, 0, 0x34ff6),
        (0x64, 0, 0x35002),
        (0x70, source, 0x3500a),
        (0x5c, 0, 0x35012),
        (0x78, 0, 0x3501e),
        (0x7c, 0, 0x35022),
        (0x68, 0, 0x3502e),
        (0x74, 0, 0x35036),
    ] {
        write(heap, frame.wrapping_add(offset), value, site)?;
    }
    write(
        heap,
        frame.wrapping_sub(4),
        frame.wrapping_add(0x70),
        0x3503e,
    )?;
    write(
        heap,
        frame.wrapping_sub(8),
        frame.wrapping_add(0x40),
        0x3503f,
    )?;
    write(heap, frame.wrapping_add(0x80), 0, 0x35046)?;
    write(
        heap,
        frame.wrapping_sub(12),
        image.wrapping_add(0x35052),
        0x3504d,
    )?;
    Err(BuildingNotificationError::Unported { site: 0x36b30 })
}

#[cfg(test)]
mod tests;
