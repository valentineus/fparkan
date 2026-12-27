//! Control.dll collision object destruction and its virtual callbacks.

use crate::ngi32::driver::Heap;

/// A native access violation, with the faulting instruction and direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CollisionLifetimeFault {
    pub rva: u32,
    pub address: u32,
    pub write: bool,
}

pub(super) fn load(heap: &Heap, address: u32, rva: u32) -> Result<u32, CollisionLifetimeFault> {
    let mut bytes = [0; 4];
    for (i, byte) in bytes.iter_mut().enumerate() {
        let at = address
            .checked_add(i as u32)
            .ok_or(CollisionLifetimeFault {
                rva,
                address: 0,
                write: false,
            })?;
        if !heap.mapped(at) {
            return Err(CollisionLifetimeFault {
                rva,
                address: at,
                write: false,
            });
        }
        *byte = heap.byte(at, rva);
    }
    Ok(u32::from_le_bytes(bytes))
}

pub(super) fn store(
    heap: &mut Heap,
    address: u32,
    value: u32,
    rva: u32,
) -> Result<(), CollisionLifetimeFault> {
    heap.try_store_u32(address, value)
        .map_err(|address| CollisionLifetimeFault {
            rva,
            address,
            write: true,
        })
}

/// Calls leaving the collision object. The same heap is visible to callbacks,
/// which can change fields subsequently reloaded by the native destructor.
pub trait CollisionLifetimeServices {
    /// CRT operator delete at `site`. The result is the observed EAX.
    fn delete(
        &mut self,
        heap: &mut Heap,
        address: u32,
        site: u32,
    ) -> Result<u32, CollisionLifetimeFault>;

    /// Invoke the handler's virtual slot +0x18 with its receiver and argument.
    fn notify(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        table: u32,
        target: u32,
        argument: u32,
        site: u32,
    ) -> Result<u32, CollisionLifetimeFault>;

    /// Invoke the holder's virtual deleting destructor with `flags`.
    fn release_holder(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        table: u32,
        target: u32,
        flags: u32,
        site: u32,
    ) -> Result<u32, CollisionLifetimeFault>;
}

/// Control.dll +0x1fea0. Detach the handler after notifying it.
pub fn detach_collision_handler_1fea0(
    heap: &mut Heap,
    this: u32,
    services: &mut impl CollisionLifetimeServices,
) -> Result<u32, CollisionLifetimeFault> {
    let handler = load(heap, this.wrapping_add(0x1c), 0x1fea3)?;
    if handler == 0 {
        return Ok(0);
    }
    let argument = load(heap, this.wrapping_add(0x24), 0x1feaa)?;
    let table = load(heap, handler, 0x1fead)?;
    let target = load(heap, table.wrapping_add(0x18), 0x1feb1)?;
    let result = services.notify(heap, handler, table, target, argument, 0x1feb1)?;
    store(heap, this.wrapping_add(0x1c), 0, 0x1feb4)?;
    Ok(result)
}

/// Control.dll +0x1f6b0. Destroy a holder's child, then optionally the holder.
pub fn destroy_collision_holder_1f6b0(
    heap: &mut Heap,
    this: u32,
    flags: u32,
    image: u32,
    services: &mut impl CollisionLifetimeServices,
) -> Result<u32, CollisionLifetimeFault> {
    let child = load(heap, this.wrapping_add(4), 0x1f6b3)?;
    store(heap, this, image.wrapping_add(0x3c2f0), 0x1f6b6)?;
    if child != 0 {
        services.delete(heap, child, 0x1f6c1)?;
    }
    if flags & 1 != 0 {
        services.delete(heap, this, 0x1f6d1)?;
    }
    Ok(this)
}

/// Control.dll +0x1f470. Destroy the collision object without freeing it.
pub fn destroy_collision_1f470(
    heap: &mut Heap,
    this: u32,
    image: u32,
    services: &mut impl CollisionLifetimeServices,
) -> Result<u32, CollisionLifetimeFault> {
    store(heap, this, image.wrapping_add(0x3c2fc), 0x1f473)?;
    store(
        heap,
        this.wrapping_add(4),
        image.wrapping_add(0x3c2f4),
        0x1f479,
    )?;
    detach_collision_handler_1fea0(heap, this, services)?;
    let first = load(heap, this.wrapping_add(0x54), 0x1f485)?;
    if first != 0 {
        services.delete(heap, first, 0x1f48d)?;
    }
    let holder = load(heap, this.wrapping_add(0x64), 0x1f495)?;
    if holder == 0 {
        return Ok(0);
    }
    let child = load(heap, holder.wrapping_add(4), 0x1f49c)?;
    if child != 0 {
        services.delete(heap, child, 0x1f4a4)?;
    }
    let holder = load(heap, this.wrapping_add(0x64), 0x1f4ac)?;
    let child = load(heap, holder.wrapping_add(8), 0x1f4af)?;
    if child != 0 {
        services.delete(heap, child, 0x1f4b7)?;
    }
    let holder = load(heap, this.wrapping_add(0x64), 0x1f4bf)?;
    let child = load(heap, holder.wrapping_add(0x0c), 0x1f4c2)?;
    if child != 0 {
        let table = load(heap, child, 0x1f4c9)?;
        let target = load(heap, table, 0x1f4cd)?;
        services.release_holder(heap, child, table, target, 1, 0x1f4cd)?;
    }
    let holder = load(heap, this.wrapping_add(0x64), 0x1f4cf)?;
    services.delete(heap, holder, 0x1f4d3)
}

/// Control.dll +0x1f450. Run the destructor and free this when bit 0 is set.
pub fn delete_collision_1f450(
    heap: &mut Heap,
    this: u32,
    flags: u32,
    image: u32,
    services: &mut impl CollisionLifetimeServices,
) -> Result<u32, CollisionLifetimeFault> {
    destroy_collision_1f470(heap, this, image, services)?;
    if flags & 1 != 0 {
        services.delete(heap, this, 0x1f460)?;
    }
    Ok(this)
}

#[cfg(test)]
mod tests;
