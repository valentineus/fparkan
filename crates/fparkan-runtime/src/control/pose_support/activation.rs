//! Runtime providers for Control's first active support state.

use crate::MissionControlNodeProviderRow;
use fparkan_msh::animesh_pose::assembly::OwnedPoseMesh;
pub use fparkan_x87::control::pose::supports::ActiveSupportContacts;
use fparkan_x87::{
    control::pose::{
        activation::{
            append_activation_3192c, update_activation_scale_9ee0, ActivationAllocator,
            ActivationError, ActivationHistory, ActivationHost, ActivationPhysical,
            ActivationScale,
        },
        supports::SupportState,
    },
    X87Stack,
};
use std::convert::Infallible;

impl ActivationPhysical for MissionControlNodeProviderRow {
    fn scaled_amounts(&mut self) -> (&mut u32, &mut u32) {
        (
            &mut self.current_amount_bits,
            &mut self.processed_amount_bits,
        )
    }
}

struct MeshScale<'a>(&'a OwnedPoseMesh);

impl ActivationHost for MeshScale<'_> {
    type Error = Infallible;

    // AniMesh.dll RVA 0x14750, IID 18 slot 0x38.
    fn fetch_scale(&mut self, out: &mut [u32; 3], _: &mut X87Stack) -> Result<(), Infallible> {
        *out = self.0.scale_words().1;
        Ok(())
    }
}

/// Control.dll RVA 0x9ee0. Reuse the owner's physical provider rows and expose
/// the scale stored by AniMesh even when its enable byte is zero.
///
/// # Errors
/// The native physical count must have a corresponding loaded row whenever
/// the product ratio causes the original to touch that row.
pub(crate) fn apply_mesh_scale_09ee0(
    scale: &mut ActivationScale,
    support: &mut SupportState,
    mesh: &OwnedPoseMesh,
    physical_count: u32,
    rows: &mut [MissionControlNodeProviderRow],
    stack: &mut X87Stack,
) -> Result<(), ActivationError<Infallible>> {
    let result =
        update_activation_scale_9ee0(scale, physical_count, rows, stack, &mut MeshScale(mesh));
    support.scale = scale.scale;
    result
}

/// Control.dll RVAs 0x3192c..0x3197e. After the first-attachment clock check,
/// append the state index and copy the selected record before calling 0x19df0.
/// The source records share the live per-group results and contact rows.
///
/// # Errors
/// Reports missing backing at the physical table and propagates allocation
/// errors from the caller.
pub(crate) fn copy_active_support_3192c<H: ActivationAllocator>(
    history: &mut ActivationHistory<ActiveSupportContacts>,
    support: &SupportState,
    allocator: &mut H,
) -> Result<(), ActivationError<H::Error>> {
    history.physical_count = support.physical_group_count;
    append_activation_3192c(history, allocator, |selection| {
        support.active_record(selection)
    })
}

#[cfg(test)]
mod tests;
