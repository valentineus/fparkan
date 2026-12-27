//! The pointer-array resize used by AniMesh child registration.

use super::children::{read, write, MeshChildrenHost};
use crate::ngi32::driver::Heap;
use crate::X87Stack;

/// AniMesh.dll RVA 0x0bf20. Resize the pointer array to the requested count.
/// The capacity rounds up to the next multiple of four, with 32-bit wrapping.
/// On allocation failure the count is still stored. The returned EAX is the
/// capacity on the no-growth path, the new pointer on success, or zero on failure.
///
/// # Errors
/// Propagates errors from the allocation and release callbacks.
pub fn resize_children_0bf20<H: MeshChildrenHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    descriptor: u32,
    count: u32,
    host: &mut H,
) -> Result<u32, H::Error> {
    let capacity = (count & !3).wrapping_add(4);
    let mut eax = read(heap, descriptor.wrapping_add(12), 0x0bf33);
    if capacity > eax {
        eax = host.allocate(heap, stack, capacity.wrapping_mul(4))?;
        if eax != 0 {
            let old_count = read(heap, descriptor.wrapping_add(8), 0x0bf55);
            if old_count != 0 {
                let old = read(heap, descriptor.wrapping_add(4), 0x0bf5c);
                // REP MOVSD copies forward even when the ranges overlap.
                for index in 0..old_count {
                    let offset = index.wrapping_mul(4);
                    let word = read(heap, old.wrapping_add(offset), 0x0bf62);
                    write(heap, eax.wrapping_add(offset), word, 0x0bf62);
                }
            }
            // The copy may have overwritten the descriptor's old pointer.
            let old = read(heap, descriptor.wrapping_add(4), 0x0bf69);
            if old != 0 {
                host.release(heap, stack, old)?;
            }
            write(heap, descriptor.wrapping_add(12), capacity, 0x0bf7d);
            write(heap, descriptor.wrapping_add(4), eax, 0x0bf80);
        }
    }
    write(heap, descriptor.wrapping_add(8), count, 0x0bf83);
    Ok(eax)
}

#[cfg(test)]
mod tests;
