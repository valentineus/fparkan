//! CShade's start-of-mesh-render operation.

use fparkan_x87::ngi32::driver::Heap;

/// Shared Terrain.dll state used by mesh rendering and the frame counters.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShadeGlobals {
    pub mesh_render_count_71f98: u32,
}

/// A failed operand or external call. Earlier stores remain visible.
#[derive(Debug, PartialEq, Eq)]
pub enum StartMeshError<E> {
    Read { rva: u32, address: u32 },
    Write { rva: u32, address: u32 },
    Call { rva: u32, error: E },
}

/// The heap, Terrain globals and external calls belong to the same runtime.
/// Calls may change any of them, including the view's virtual table.
pub trait StartMeshHost {
    type Error;

    fn heap(&mut self) -> &mut Heap;
    fn globals(&mut self) -> &mut ShadeGlobals;

    /// Terrain.dll 0x4fe60. The arguments are the three diagnostic strings.
    fn report(&mut self, module: u32, method: u32, message: u32) -> Result<(), Self::Error>;

    /// Invoke the view's query slot. `out` is a live address in the CShade.
    fn query(&mut self, receiver: u32, method: u32, iid: u32, out: u32)
        -> Result<u32, Self::Error>;
}

fn read<E>(heap: &Heap, address: u32, rva: u32) -> Result<u32, StartMeshError<E>> {
    let mut bytes = [0; 4];
    for (index, byte) in bytes.iter_mut().enumerate() {
        let at = address.wrapping_add(index as u32);
        if !heap.mapped(at) {
            return Err(StartMeshError::Read { rva, address: at });
        }
        *byte = heap.byte(at, rva);
    }
    Ok(u32::from_le_bytes(bytes))
}

fn write<E>(heap: &mut Heap, address: u32, value: u32, rva: u32) -> Result<(), StartMeshError<E>> {
    heap.try_store_u32(address, value)
        .map_err(|address| StartMeshError::Write { rva, address })
}

/// Terrain.dll RVA 0x28980. The second and sixth stack words are unused.
/// The return is the incremented shared counter in EAX.
pub fn start_mesh_28980<H: StartMeshHost>(
    host: &mut H,
    shade: u32,
    _unused_2: u32,
    view: u32,
    word_4: u32,
    word_5: u32,
    _unused_6: u32,
) -> Result<u32, StartMeshError<H::Error>> {
    if read(host.heap(), shade.wrapping_add(0xccc), 0x28985)? != 0 {
        host.report(0x1006_a3fc, 0x1006_c0b0, 0x1006_ac4c)
            .map_err(|error| StartMeshError::Call {
                rva: 0x2899e,
                error,
            })?;
    }
    write(host.heap(), shade.wrapping_add(0xccc), 1, 0x289ae)?;
    write(host.heap(), shade.wrapping_add(0xcb0), view, 0x289b4)?;
    let table = read(host.heap(), view, 0x289ba)?;
    let method = read(host.heap(), table, 0x289c5)?;
    let out = shade.wrapping_add(0xcac);
    let eax = host
        .query(view, method, 1, out)
        .map_err(|error| StartMeshError::Call {
            rva: 0x289c5,
            error,
        })?;
    if eax == 0 {
        write(host.heap(), out, 0, 0x289cb)?;
    }
    write(host.heap(), shade.wrapping_add(0xcb8), word_4, 0x289d5)?;
    write(host.heap(), shade.wrapping_add(0xcbc), word_5, 0x289db)?;
    let table = read(host.heap(), view, 0x289e1)?;
    let method = read(host.heap(), table, 0x289f1)?;
    let out = shade.wrapping_add(0xcb4);
    let eax = host
        .query(view, method, 0x20, out)
        .map_err(|error| StartMeshError::Call {
            rva: 0x289f1,
            error,
        })?;
    if eax == 0 {
        write(host.heap(), out, 0, 0x289f9)?;
    }
    let globals = host.globals();
    globals.mesh_render_count_71f98 = globals.mesh_render_count_71f98.wrapping_add(1);
    Ok(globals.mesh_render_count_71f98)
}

#[cfg(test)]
mod tests;
