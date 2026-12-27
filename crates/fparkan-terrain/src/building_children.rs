//! Building child-query interface forwarding.

use fparkan_x87::ngi32::driver::Heap;

/// Terrain.dll RVA 0x33080. Forward the live mesh interface and both pointers.
///
/// The resolver reads the mesh's virtual slot. The call returns the native
/// result unchanged and may modify the shared heap through the output pointer.
pub fn children_33080<E>(
    heap: &mut Heap,
    provider: u32,
    point: u32,
    output: u32,
    resolve: impl FnOnce(&Heap, u32, u32) -> Result<u32, E>,
    call: impl FnOnce(&mut Heap, u32, u32, u32, u32) -> Result<u32, E>,
) -> Result<u32, E> {
    let mesh = heap.word(provider.wrapping_add(0x1c), 0x3308d);
    let table = heap.word(mesh, 0x33092);
    let method = resolve(heap, mesh, table.wrapping_add(0x20))?;
    call(heap, mesh, method, point, output)
}

#[cfg(test)]
mod tests;
