//! CShade's end-of-mesh-render operation.

use fparkan_x87::ngi32::driver::Heap;

/// A failed operand or diagnostic call. Earlier effects remain visible.
#[derive(Debug, PartialEq, Eq)]
pub enum EndMeshError<E> {
    Read { rva: u32, address: u32 },
    Write { rva: u32, address: u32 },
    Call { rva: u32, error: E },
}

/// The diagnostic can return with a raw EAX or stop the call.
pub trait EndMeshHost {
    type Error;

    fn heap(&mut self) -> &mut Heap;
    fn report_4fe60(&mut self, module: u32, method: u32, message: u32) -> Result<u32, Self::Error>;
}

/// Terrain.dll RVA 0x28a10, clear the CShade's active mesh flag.
/// The returned EAX is the old flag or the diagnostic's return value.
pub fn end_mesh_28a10<H: EndMeshHost>(
    host: &mut H,
    shade: u32,
) -> Result<u32, EndMeshError<H::Error>> {
    let address = shade.wrapping_add(0xccc);
    let mut bytes = [0; 4];
    for (i, byte) in bytes.iter_mut().enumerate() {
        let at = address.wrapping_add(i as u32);
        if !host.heap().mapped(at) {
            return Err(EndMeshError::Read {
                rva: 0x28a15,
                address: at,
            });
        }
        *byte = host.heap().byte(at, 0x28a15);
    }
    let mut eax = u32::from_le_bytes(bytes);
    if eax == 0 {
        eax = host
            .report_4fe60(0x1006_a3fc, 0x1006_c0cc, 0x1006_ac4c)
            .map_err(|error| EndMeshError::Call {
                rva: 0x28a2e,
                error,
            })?;
    }
    host.heap()
        .try_store_u32(address, 0)
        .map_err(|address| EndMeshError::Write {
            rva: 0x28a33,
            address,
        })?;
    Ok(eax)
}

#[cfg(test)]
mod tests;
