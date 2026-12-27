//! Building ray-query interface forwarding.

use fparkan_x87::ngi32::driver::Heap;

/// Terrain.dll RVA 0x33170. Forward the live mesh, EDX mode and three pointers.
///
/// The resolver receives the mesh and the address of its virtual slot. The
/// callback returns EAX unchanged and may write through any of the pointers.
#[allow(clippy::too_many_arguments)]
pub fn ray_33170<E>(
    heap: &mut Heap,
    provider: u32,
    mode: u32,
    origin: u32,
    filter: u32,
    hit: u32,
    resolve: impl FnOnce(&Heap, u32, u32) -> Result<u32, E>,
    call: impl FnOnce(&mut Heap, u32, u32, u32, u32, u32, u32) -> Result<u32, E>,
) -> Result<u32, E> {
    let mesh = heap.word(provider.wrapping_add(0x1c), 0x33170);
    let table = heap.word(mesh, 0x33178);
    let method = resolve(heap, mesh, table.wrapping_add(0x1c))?;
    call(heap, mesh, method, mode, origin, filter, hit)
}

#[cfg(test)]
mod tests;
