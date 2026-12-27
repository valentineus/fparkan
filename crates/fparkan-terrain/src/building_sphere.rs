//! Building collision-sphere interface forwarding.

use fparkan_x87::ngi32::driver::Heap;

/// Terrain.dll RVA 0x330a0. Forward the live mesh interface, mode and output.
///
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
