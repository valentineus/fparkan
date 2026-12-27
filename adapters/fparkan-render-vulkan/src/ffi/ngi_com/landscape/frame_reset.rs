//! Dispatch the landscape frame reset to the live Effect manager.

use fparkan_fx::manager::{frame_reset::reset_4d50, transforms::TransformError};
use fparkan_terrain::landscape::frame_reset::{reset_16640 as terrain_reset, ResetError};
use fparkan_x87::ngi32::driver::Heap;

use super::effect_host::EFFECT_IMAGE;

/// Terrain.dll RVA 0x16640. The caller must supply the live secondary interface.
/// The enclosing frame owner has yet to be connected to this call.
#[allow(dead_code)]
pub(super) fn reset_16640(
    heap: &mut Heap,
    secondary: u32,
) -> Result<u32, ResetError<TransformError>> {
    terrain_reset(heap, secondary, |heap, manager, method| {
        (method == EFFECT_IMAGE + 0x4d50).then(|| reset_4d50(heap, manager))
    })
}

#[cfg(test)]
mod tests;
