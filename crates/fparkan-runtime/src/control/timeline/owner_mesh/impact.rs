//! The non-aggregating AniMesh corner query used by Control +0x10760.

use super::{
    bounds::{BoundsAccess, BoundsEvent, BoundsEvents},
    events::PoseEvents,
    OwnerMesh,
};
use crate::MissionAssets;
use fparkan_msh::{
    animesh_pose::cache::PoseMatrixMesh,
    animesh_scene::{bounds::MeshBounds, geometry::mesh_corners_f760, setter::SceneArithmetic},
    MshError,
};

/// This query can refresh the pose before reading the node. Its final option
/// is 1, so the native function returns before the other bounds callbacks.
struct CornerEvents<'a, N: PoseEvents + ?Sized>(&'a mut N);

impl<N: PoseEvents + ?Sized> PoseEvents for CornerEvents<'_, N> {
    fn notify(
        &mut self,
        mesh: &mut PoseMatrixMesh<'_>,
        bounds: &mut MeshBounds,
        kind: u32,
        changed: &[u32],
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        self.0.notify(mesh, bounds, kind, changed, arithmetic)
    }
}

impl<N: PoseEvents + ?Sized> BoundsEvents for CornerEvents<'_, N> {
    fn bounds_event(
        &mut self,
        _: BoundsEvent<'_>,
        _: &mut PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<Option<u32>, MshError> {
        Err(MshError::InvalidGeometry(
            "AniMesh.dll RVA 0xf760: unexpected bounds callback with option 3 set".into(),
        ))
    }
}

impl OwnerMesh {
    /// AniMesh +0xf760, called by Control +0x1079b with selector 2.
    ///
    /// `scene_word` is the result of the scene's +0x17d60 call. The options
    /// are [Control +0x435f8, 0, 0, 1]. Pose notifications use the same live
    /// mesh and bounds as the owner. The two argument buffers are disjoint.
    ///
    /// # Errors
    /// Returns the first missing mesh backing or failed pose callback.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn impact_corners_f760<N: PoseEvents + ?Sized>(
        &mut self,
        assets: &MissionAssets,
        sample_scale: u32,
        events: &mut N,
        scene_word: u32,
        ordinal: u32,
        options_word: u32,
        output: &mut [[u32; 3]; 8],
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        let mut events = CornerEvents(events);
        let mut access = self.access(assets, sample_scale, &mut events)?;
        let mut bounds = BoundsAccess::new(&mut access.matrix, access.parts, access.filtered_ready);
        mesh_corners_f760(
            &mut bounds,
            [scene_word, ordinal],
            2,
            [options_word, 0, 0, 1],
            output,
            arithmetic,
        )
    }
}

#[cfg(test)]
mod tests;
