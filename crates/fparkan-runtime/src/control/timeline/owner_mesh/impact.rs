//! Non-aggregating AniMesh geometry queries used by Control.

use super::{
    bounds::{BoundsAccess, BoundsEvent, BoundsEvents},
    events::PoseEvents,
    OwnerMesh,
};
use crate::{control::globals::ControlGlobals, MissionAssets};
use fparkan_msh::{
    animesh_pose::cache::PoseMatrixMesh,
    animesh_scene::{
        bounds::MeshBounds,
        geometry::{mesh_corners_f760, mesh_sphere_f3b0, GeometrySphereEax},
        setter::SceneArithmetic,
    },
    MshError,
};

/// This query can refresh the pose before reading the node. Its final option
/// is 1, so the native function returns before the other bounds callbacks.
struct ImpactEvents<'a, N: PoseEvents + ?Sized>(&'a mut N);

impl<N: PoseEvents + ?Sized> PoseEvents for ImpactEvents<'_, N> {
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

impl<N: PoseEvents + ?Sized> BoundsEvents for ImpactEvents<'_, N> {
    fn bounds_event(
        &mut self,
        _: BoundsEvent<'_>,
        _: &mut PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<Option<u32>, MshError> {
        Err(MshError::InvalidGeometry(
            "AniMesh.dll: unexpected bounds callback with option 3 set".into(),
        ))
    }
}

impl OwnerMesh {
    /// AniMesh +0xf760, called by Control +0x1079b with selector 2.
    ///
    /// `scene_word` is the result of the scene's +0x17d60 call. The options
    /// are the live Control +0x436e0 block. Pose notifications use the same
    /// mesh and bounds as the owner. The argument buffers are disjoint.
    ///
    /// # Errors
    /// Returns the first missing mesh backing or failed pose callback.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn impact_corners_f760<N: PoseEvents + ?Sized>(
        &mut self,
        assets: &MissionAssets,
        sample_scale: u32,
        events: &mut N,
        scene_word: u32,
        ordinal: u32,
        globals: &ControlGlobals,
        output: &mut [[u32; 3]; 8],
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        let mut events = ImpactEvents(events);
        let mut access = self.access(assets, sample_scale, &mut events)?;
        let mut bounds = BoundsAccess::new(&mut access.matrix, access.parts, access.filtered_ready);
        mesh_corners_f760(
            &mut bounds,
            [scene_word, ordinal],
            2,
            *globals.impact_options(),
            output,
            arithmetic,
        )
    }

    /// AniMesh +0xf3b0, called through the owner's +0x28 interface.
    ///
    /// The descriptor, selector and options are the same arguments as
    /// +0xf760. Return the native EAX distinction along with the output.
    ///
    /// # Errors
    /// Returns the first missing mesh backing or failed pose callback.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn impact_sphere_f3b0<N: PoseEvents + ?Sized>(
        &mut self,
        assets: &MissionAssets,
        sample_scale: u32,
        events: &mut N,
        scene_word: u32,
        ordinal: u32,
        globals: &ControlGlobals,
        output: &mut [u32; 4],
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<GeometrySphereEax, MshError> {
        let mut events = ImpactEvents(events);
        let mut access = self.access(assets, sample_scale, &mut events)?;
        let mut bounds = BoundsAccess::new(&mut access.matrix, access.parts, access.filtered_ready);
        mesh_sphere_f3b0(
            &mut bounds,
            [scene_word, ordinal],
            2,
            *globals.impact_options(),
            output,
            arithmetic,
        )
    }
}

#[cfg(test)]
mod tests;
