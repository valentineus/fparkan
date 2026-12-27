//! Destruction of the Effect manager and its owned allocations.

use super::transforms::{read_word, write_word, TransformError};
use fparkan_x87::ngi32::driver::Heap;

/// Synchronous virtual destruction and operator delete calls.
pub trait LifetimeHost {
    /// Dispatch the manager's current deleting-destructor slot.
    fn delete_manager(
        &mut self,
        heap: &mut Heap,
        manager: u32,
        method: u32,
        flags: u32,
        image: u32,
        site: u32,
    ) -> Result<u32, TransformError>
    where
        Self: Sized,
    {
        if method != image.wrapping_add(0x3bd0) {
            return Err(TransformError::Call {
                rva: site,
                address: method,
            });
        }
        delete_3bd0(heap, manager, flags, image, self)
    }

    /// Call slot zero of the current instance table with the deleting flag.
    fn delete_instance(
        &mut self,
        heap: &mut Heap,
        instance: u32,
        method: u32,
        flags: u32,
        site: u32,
    ) -> Result<u32, TransformError>;

    /// Invoke Effect's operator delete. The caller ignores its result.
    fn free(&mut self, heap: &mut Heap, address: u32, site: u32) -> Result<(), TransformError>;
}

/// Effect.dll RVA 0x3bf0. Destroy the manager's contents in native order.
pub fn destroy_3bf0(
    heap: &mut Heap,
    manager: u32,
    image: u32,
    host: &mut impl LifetimeHost,
) -> Result<(), TransformError> {
    write_word(heap, manager, image.wrapping_add(0x1e478), 0x3bf6)?;
    write_word(
        heap,
        manager.wrapping_add(4),
        image.wrapping_add(0x1e470),
        0x3bfc,
    )?;
    let mut count = read_word(heap, manager.wrapping_add(0x4c), 0x3c03)?;
    let mut index = 0u32;
    while index < count {
        let slots = read_word(heap, manager.wrapping_add(0x48), 0x3c0a)?;
        let instance = read_word(heap, slots.wrapping_add(index.wrapping_mul(4)), 0x3c0d)?;
        if instance != 0 {
            let table = read_word(heap, instance, 0x3c14)?;
            let method = read_word(heap, table, 0x3c18)?;
            host.delete_instance(heap, instance, method, 1, 0x3c18)?;
        }
        count = read_word(heap, manager.wrapping_add(0x4c), 0x3c1a)?;
        index = index.wrapping_add(1);
    }
    for (table, table_rva, table_value, allocation, read_rva, free_rva) in [
        (0x84, 0x3c28, 0x1e4cc, 0x88, 0x3c22, 0x3c37),
        (0x74, 0x3c42, 0x1e4d0, 0x78, 0x3c3f, 0x3c4e),
        (0x64, 0x3c60, 0x1e4e0, 0x68, 0x3c56, 0x3c66),
        (0x54, 0x3c71, 0x1e4e0, 0x58, 0x3c6e, 0x3c79),
        (0x44, 0x3c81, 0x1e4d4, 0x48, 0x3c88, 0x3c90),
    ] {
        // The first four allocations are read before their table is replaced.
        let address = if table == 0x44 {
            write_word(
                heap,
                manager.wrapping_add(table),
                image.wrapping_add(table_value),
                table_rva,
            )?;
            read_word(heap, manager.wrapping_add(allocation), read_rva)?
        } else {
            let address = read_word(heap, manager.wrapping_add(allocation), read_rva)?;
            write_word(
                heap,
                manager.wrapping_add(table),
                image.wrapping_add(table_value),
                table_rva,
            )?;
            address
        };
        if address != 0 {
            host.free(heap, address, free_rva)?;
        }
    }
    Ok(())
}

/// Effect.dll RVA 0x3bd0. The low flag bit requests deletion of the manager.
pub fn delete_3bd0(
    heap: &mut Heap,
    manager: u32,
    flags: u32,
    image: u32,
    host: &mut impl LifetimeHost,
) -> Result<u32, TransformError> {
    destroy_3bf0(heap, manager, image, host)?;
    if flags & 1 != 0 {
        host.free(heap, manager, 0x3be0)?;
    }
    Ok(manager)
}

/// Effect.dll RVA 0x3d20. Invoke the primary manager's deleting destructor.
pub fn release_3d20(
    heap: &mut Heap,
    manager: u32,
    image: u32,
    host: &mut impl LifetimeHost,
) -> Result<u32, TransformError> {
    if manager != 0 {
        let table = read_word(heap, manager, 0x3d24)?;
        let method = read_word(heap, table.wrapping_add(0x50), 0x3d28)?;
        host.delete_manager(heap, manager, method, 1, image, 0x3d28)?;
    }
    Ok(0)
}

#[cfg(test)]
mod tests;
