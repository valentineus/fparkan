//! The building's parent getter and setter.

use fparkan_x87::ngi32::driver::Heap;

#[derive(Debug, PartialEq, Eq)]
pub enum BuildingParentError<E> {
    Access { site: u32, address: u32 },
    Call { site: u32, error: E },
}

/// The live registers at the virtual call, after its return address is pushed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildingParentCall {
    pub receiver: u32,
    pub table: u32,
    pub method: u32,
    pub eax: u32,
    pub ecx: u32,
    pub edx: u32,
    pub esp: u32,
}

/// The registers returned by the virtual method or the building wrapper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildingParentRegisters {
    pub eax: u32,
    pub ecx: u32,
    pub edx: u32,
    pub esp: u32,
    pub eip: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildingParentOutcome {
    Returned(BuildingParentRegisters),
    Transferred(BuildingParentRegisters),
}

fn read<E>(heap: &Heap, address: u32, site: u32) -> Result<u32, BuildingParentError<E>> {
    let mut bytes = [0; 4];
    for (index, byte) in bytes.iter_mut().enumerate() {
        let at = address.wrapping_add(index as u32);
        if at == 0 || !heap.mapped(at) {
            return Err(BuildingParentError::Access { site, address: at });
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
) -> Result<(), BuildingParentError<E>> {
    heap.try_store_u32(address, value)
        .map_err(|address| BuildingParentError::Access { site, address })
}

// The callback owns the virtual method's frame and returns its actual registers,
// including the EIP/ESP produced by its RET. A changed return bypasses our RET.
fn finish_call<E>(
    heap: &Heap,
    image: u32,
    ret: u32,
    cleanup: u32,
    ret_site: u32,
    mut result: BuildingParentRegisters,
) -> Result<BuildingParentOutcome, BuildingParentError<E>> {
    if result.eip != image.wrapping_add(ret) {
        return Ok(BuildingParentOutcome::Transferred(result));
    }
    result.eip = read(heap, result.esp, ret_site)?;
    result.esp = result.esp.wrapping_add(4 + cleanup);
    Ok(BuildingParentOutcome::Returned(result))
}

/// Terrain.dll +0x334a0, stdcall. The building is the sole stack argument.
/// The virtual getter receives the live agent at building +0x30 on the stack.
pub fn get_parent_334a0<E>(
    heap: &mut Heap,
    image: u32,
    esp: u32,
    edx: u32,
    invoke: impl FnOnce(&mut Heap, BuildingParentCall) -> Result<BuildingParentRegisters, E>,
) -> Result<BuildingParentOutcome, BuildingParentError<E>> {
    call_agent_slot(
        heap,
        image,
        esp,
        edx,
        0xc,
        [0x334a0, 0x334a4, 0x334a7, 0x334a8, 0x334aa, 0x334ad],
        invoke,
    )
}

/// Terrain.dll +0x33570. Forward invalidation to the live agent's slot +0x30.
///
/// # Errors
/// Reports an access fault or a failed virtual call.
pub fn invalidate_building_33570<E>(
    heap: &mut Heap,
    image: u32,
    esp: u32,
    edx: u32,
    invoke: impl FnOnce(&mut Heap, BuildingParentCall) -> Result<BuildingParentRegisters, E>,
) -> Result<BuildingParentOutcome, BuildingParentError<E>> {
    call_agent_slot(
        heap,
        image,
        esp,
        edx,
        0x30,
        [0x33570, 0x33574, 0x33577, 0x33578, 0x3357a, 0x3357d],
        invoke,
    )
}

fn call_agent_slot<E>(
    heap: &mut Heap,
    image: u32,
    esp: u32,
    edx: u32,
    slot: u32,
    sites: [u32; 6],
    invoke: impl FnOnce(&mut Heap, BuildingParentCall) -> Result<BuildingParentRegisters, E>,
) -> Result<BuildingParentOutcome, BuildingParentError<E>> {
    let [start, load, push, load_table, call, ret] = sites;
    let building = read(heap, esp.wrapping_add(4), start)?;
    let receiver = read(heap, building.wrapping_add(0x30), load)?;
    write(heap, esp.wrapping_sub(4), receiver, push)?;
    let table = read(heap, receiver, load_table)?;
    let method = read(heap, table.wrapping_add(slot), call)?;
    write(heap, esp.wrapping_sub(8), image.wrapping_add(ret), call)?;
    let result = invoke(
        heap,
        BuildingParentCall {
            receiver,
            table,
            method,
            eax: receiver,
            ecx: table,
            edx,
            esp: esp.wrapping_sub(8),
        },
    )
    .map_err(|error| BuildingParentError::Call { site: call, error })?;
    finish_call(heap, image, ret, 4, ret, result)
}

/// Terrain.dll +0x33480, stdcall. Arguments are building, parent and joint.
/// The virtual setter receives the live agent, parent and joint in that order.
pub fn set_parent_33480<E>(
    heap: &mut Heap,
    image: u32,
    esp: u32,
    invoke: impl FnOnce(&mut Heap, BuildingParentCall) -> Result<BuildingParentRegisters, E>,
) -> Result<BuildingParentOutcome, BuildingParentError<E>> {
    let building = read(heap, esp.wrapping_add(4), 0x33480)?;
    let joint = read(heap, esp.wrapping_add(0xc), 0x33484)?;
    write(heap, esp.wrapping_sub(4), joint, 0x33488)?;
    let parent = read(heap, esp.wrapping_add(8), 0x33489)?;
    let receiver = read(heap, building.wrapping_add(0x30), 0x3348d)?;
    write(heap, esp.wrapping_sub(8), parent, 0x33490)?;
    write(heap, esp.wrapping_sub(12), receiver, 0x33491)?;
    let table = read(heap, receiver, 0x33492)?;
    let method = read(heap, table.wrapping_add(8), 0x33494)?;
    write(
        heap,
        esp.wrapping_sub(16),
        image.wrapping_add(0x33497),
        0x33494,
    )?;
    let result = invoke(
        heap,
        BuildingParentCall {
            receiver,
            table,
            method,
            eax: receiver,
            ecx: table,
            edx: parent,
            esp: esp.wrapping_sub(16),
        },
    )
    .map_err(|error| BuildingParentError::Call {
        site: 0x33494,
        error,
    })?;
    finish_call(heap, image, 0x33497, 12, 0x33497, result)
}

#[cfg(test)]
mod tests;
