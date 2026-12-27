//! Building collision-sphere interface forwarding.

use fparkan_x87::ngi32::driver::Heap;

/// Registers at the mesh's virtual call, after the return address is pushed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildingSphereCall {
    pub receiver: u32,
    pub table: u32,
    pub method: u32,
    pub eax: u32,
    pub ecx: u32,
    pub edx: u32,
    pub esp: u32,
}

/// Registers after the mesh's RET or the building's RET.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuildingSphereRegisters {
    pub eax: u32,
    pub ecx: u32,
    pub edx: u32,
    pub esp: u32,
    pub eip: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildingSphereOutcome {
    Returned(BuildingSphereRegisters),
    Transferred(BuildingSphereRegisters),
}

#[derive(Debug, PartialEq, Eq)]
pub enum BuildingSphereError<E> {
    Access { site: u32, address: u32 },
    Call { site: u32, error: E },
}

fn read<E>(heap: &Heap, address: u32, site: u32) -> Result<u32, BuildingSphereError<E>> {
    let mut bytes = [0; 4];
    for (index, byte) in bytes.iter_mut().enumerate() {
        let at = address.wrapping_add(index as u32);
        if at == 0 || !heap.mapped(at) {
            return Err(BuildingSphereError::Access { site, address: at });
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
) -> Result<(), BuildingSphereError<E>> {
    heap.try_store_u32(address, value)
        .map_err(|address| BuildingSphereError::Access { site, address })
}

/// Terrain.dll RVA 0x330a0 with the caller's live stack and image base.
///
/// The callback executes the mesh method and returns its registers after its
/// own RET. A changed return address transfers control without the building's
/// RET. All pushes and subsequent reads share `heap` with the provider and
/// output, including when those addresses overlap the stack.
///
/// # Errors
/// Reports the first inaccessible word or an error from the mesh method.
pub fn sphere_330a0_in_frame<E>(
    heap: &mut Heap,
    image: u32,
    esp: u32,
    call: impl FnOnce(&mut Heap, BuildingSphereCall) -> Result<BuildingSphereRegisters, E>,
) -> Result<BuildingSphereOutcome, BuildingSphereError<E>> {
    let provider = read(heap, esp.wrapping_add(4), 0x330a0)?;
    let output = read(heap, esp.wrapping_add(0xc), 0x330a4)?;
    write(heap, esp.wrapping_sub(4), output, 0x330a8)?;
    let mode = read(heap, esp.wrapping_add(8), 0x330a9)?;
    let mesh = read(heap, provider.wrapping_add(0x1c), 0x330ad)?;
    write(heap, esp.wrapping_sub(8), mode, 0x330b0)?;
    write(heap, esp.wrapping_sub(12), mesh, 0x330b1)?;
    let table = read(heap, mesh, 0x330b2)?;
    let method = read(heap, table.wrapping_add(0x24), 0x330b4)?;
    let call_esp = esp.wrapping_sub(16);
    write(heap, call_esp, image.wrapping_add(0x330b7), 0x330b4)?;
    let mut result = call(
        heap,
        BuildingSphereCall {
            receiver: mesh,
            table,
            method,
            eax: mesh,
            ecx: table,
            edx: mode,
            esp: call_esp,
        },
    )
    .map_err(|error| BuildingSphereError::Call {
        site: 0x330b4,
        error,
    })?;
    if result.eip != image.wrapping_add(0x330b7) {
        return Ok(BuildingSphereOutcome::Transferred(result));
    }
    result.eip = read(heap, result.esp, 0x330b7)?;
    result.esp = result.esp.wrapping_add(16);
    Ok(BuildingSphereOutcome::Returned(result))
}

/// Terrain.dll RVA 0x330a0. Forward the live mesh interface, mode and output.
///
/// This forwarding view has no caller stack. Use [`sphere_330a0_in_frame`]
/// when stack writes, aliases or return addresses are observable.
/// The slot resolver receives the mesh and the address of its virtual slot.
/// The call receives the mesh, selected method, mode and output. Its return
/// word is passed through unchanged.
pub fn sphere_330a0<E>(
    heap: &mut Heap,
    provider: u32,
    mode: u32,
    output: u32,
    resolve: impl FnOnce(&Heap, u32, u32) -> Result<u32, E>,
    call: impl FnOnce(&mut Heap, u32, u32, u32, u32) -> Result<u32, E>,
) -> Result<u32, E> {
    let mesh = heap.word(provider.wrapping_add(0x1c), 0x330ad);
    let table = heap.word(mesh, 0x330b2);
    let method = resolve(heap, mesh, table.wrapping_add(0x24))?;
    call(heap, mesh, method, mode, output)
}

#[cfg(test)]
mod tests;
