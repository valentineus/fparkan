//! Non-aggregating AniMesh geometry queries used by Control.

use super::{
    bounds::{BoundsAccess, BoundsEvent, BoundsEvents},
    events::PoseEvents,
    events::{notify_pose_children_ae10, PoseChildSelection, SceneEventSlots},
    OwnerMesh,
};
use crate::{control::globals::ControlGlobals, MissionAssets};
use fparkan_msh::{
    animesh_pose::cache::PoseMatrixMesh,
    animesh_pose::matrix::setter::{set_node_matrix_53b0, MatrixWriteSource},
    animesh_scene::{
        bounds::MeshBounds,
        geometry::{mesh_corners_f760, mesh_sphere_f3b0, GeometrySphereEax},
        setter::SceneArithmetic,
    },
    MshError,
};

/// These queries can refresh the pose before reading the node. The Control
/// options with final word 1 return before the other bounds callbacks.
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
            "AniMesh.dll: missing bounds callback for requested options".into(),
        ))
    }
}

impl OwnerMesh {
    /// AniMesh.dll RVA 0x53b0. Publish the detached node on this mesh, using
    /// its own extent and the scene's joint-filtered child notifications.
    ///
    /// # Errors
    /// Returns the first missing backing or failed child callback. Writes made
    /// before a callback fails remain visible on the owner.
    pub(crate) fn publish_detached_53b0<S: SceneEventSlots + ?Sized>(
        &mut self,
        scene: &mut S,
        node: u32,
        mode: u32,
        matrix: &[u32; 16],
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        let bounds = self.bounds.as_mut().ok_or_else(|| {
            MshError::InvalidGeometry("AniMesh.dll RVA 0x53b0: missing root bounds".into())
        })?;
        let (mut mesh, extent) = self.pose.view_with_extent();
        set_node_matrix_53b0(
            &mut mesh,
            extent,
            node,
            mode,
            MatrixWriteSource::External(matrix),
            arithmetic.stack,
            arithmetic.cell,
            arithmetic.mxcsr,
            |mesh, _, joint, kind, stack, cell, mxcsr| {
                notify_pose_children_ae10(
                    scene,
                    PoseChildSelection::Joint(joint),
                    kind,
                    mesh,
                    bounds,
                    &mut SceneArithmetic { stack, cell, mxcsr },
                )
            },
        )
    }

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
        self.node_sphere_f3b0(
            assets,
            sample_scale,
            events,
            scene_word,
            ordinal,
            2,
            globals.impact_options(),
            output,
            arithmetic,
        )
    }

    /// AniMesh +0xf3b0 with the caller's descriptor, selector and options.
    /// The same mesh and bounds are used by both the pose and geometry calls.
    /// `ImpactEvents` supports the usual Control options with `options[3] == 1`.
    /// Other options can request a bounds callback, which this adapter reports
    /// as missing until the corresponding scene callback is supplied.
    ///
    /// # Errors
    /// Returns the first missing backing or failed callback.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn node_sphere_f3b0<N: PoseEvents + ?Sized>(
        &mut self,
        assets: &MissionAssets,
        sample_scale: u32,
        events: &mut N,
        scene_word: u32,
        ordinal: u32,
        selector: u32,
        options: &[u32; 4],
        output: &mut [u32; 4],
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<GeometrySphereEax, MshError> {
        let mut events = ImpactEvents(events);
        let mut access = self.access(assets, sample_scale, &mut events)?;
        let mut bounds = BoundsAccess::new(&mut access.matrix, access.parts, access.filtered_ready);
        mesh_sphere_f3b0(
            &mut bounds,
            [scene_word, ordinal],
            selector,
            *options,
            output,
            arithmetic,
        )
    }
}

#[cfg(test)]
mod tests;
