//! Effect manager interface queries and the initial event-4 activation.

use super::transforms::{read_word, store_stack, write_word, EffectArithmetic, TransformError};
use fparkan_x87::ngi32::driver::Heap;

/// The three imported getters called during the first activation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivationImport {
    TerrainShade,
    WorldQueue,
    TerrainWorld,
}

/// Live virtual dispatch and imported getters used by the manager.
pub trait ActivationHost {
    /// Resolve the receiver's current slot zero and call it with EDX = `iid`.
    fn query_interface(
        &mut self,
        heap: &mut Heap,
        arithmetic: &mut EffectArithmetic<'_>,
        receiver: u32,
        iid: u32,
        out: u32,
    ) -> Result<u32, TransformError>;

    /// Call the current imported function and return its raw EAX.
    fn import(
        &mut self,
        heap: &mut Heap,
        arithmetic: &mut EffectArithmetic<'_>,
        import: ActivationImport,
    ) -> Result<u32, TransformError>;
}

/// Effect.dll RVA 0x3ca0. Query the secondary interface.
///
/// The output is written only for IDs 0 and 0x13. The writer receives the
/// native instruction RVA and may report an inaccessible destination.
pub fn query_manager_outer_3ca0(
    outer: u32,
    iid: u32,
    write: impl FnOnce(u32, u32) -> Result<(), TransformError>,
) -> Result<u32, TransformError> {
    let rva = match iid {
        0 => 0x3ccb,
        0x13 => 0x3cb5,
        _ => return Ok(0),
    };
    write(outer.wrapping_sub(4), rva)?;
    Ok(1)
}

/// Effect.dll RVA 0x3cf0. Forward to the current owner or the secondary slot.
///
/// # Errors
/// Returns an invalid operand or a failure from the current virtual receiver.
pub fn query_manager_primary_3cf0(
    heap: &mut Heap,
    manager: u32,
    iid: u32,
    out: u32,
    arithmetic: &mut EffectArithmetic<'_>,
    host: &mut impl ActivationHost,
) -> Result<u32, TransformError> {
    let owner = read_word(heap, manager.wrapping_add(8), 0x3cf0)?;
    if owner != 0 {
        return host.query_interface(heap, arithmetic, owner, iid, out);
    }
    let table = read_word(heap, manager.wrapping_add(4), 0x3d0b)?;
    if table == 0 {
        return Err(TransformError::Read {
            rva: 0x3d12,
            address: 0,
        });
    }
    host.query_interface(heap, arithmetic, manager.wrapping_add(4), iid, out)
}

/// Effect.dll RVA 0x3d30, event 4. Publish the initial clock and interfaces.
///
/// # Errors
/// Returns the first invalid operand or external-call failure. A zero QI
/// status is ignored, and any writes made by the receiver remain visible.
pub fn activate_3d30(
    heap: &mut Heap,
    manager: u32,
    ticks: u32,
    arithmetic: &mut EffectArithmetic<'_>,
    host: &mut impl ActivationHost,
) -> Result<u32, TransformError> {
    let mut result = 0;
    if ticks == 0 {
        for (iid, offset, load_rva, call_rva) in [
            (6, 0x0c, 0x3f6c, 0x3f79),
            (0x0b, 0x1c, 0x3f7b, 0x3f88),
            (0x18, 0x18, 0x3f8a, 0x3f97),
            (0x0a, 0x20, 0x3f99, 0x3fa6),
            (0x16, 0x24, 0x3fa8, 0x3fb5),
            (0x0d, 0x10, 0x3fb7, 0x3fc4),
            (0x0e, 0x28, 0x3fc6, 0x3fd3),
            (0x109, 0x2c, 0x3fd5, 0x3fe2),
        ] {
            let table = read_word(heap, manager, load_rva)?;
            if table == 0 {
                return Err(TransformError::Read {
                    rva: call_rva,
                    address: 0,
                });
            }
            host.query_interface(heap, arithmetic, manager, iid, manager.wrapping_add(offset))?;
        }
        for (import, offset, rva) in [
            (ActivationImport::TerrainShade, 0x14, 0x3fe9),
            (ActivationImport::WorldQueue, 0x30, 0x3ff1),
            (ActivationImport::TerrainWorld, 0x34, 0x3ff9),
        ] {
            result = host.import(heap, arithmetic, import)?;
            write_word(heap, manager.wrapping_add(offset), result, rva)?;
        }
    }
    arithmetic.stack.fild_m64(i64::from(ticks));
    store_stack(heap, arithmetic.stack, manager.wrapping_add(0x38), 0x4008)?;
    Ok(result)
}

#[cfg(test)]
mod tests;
