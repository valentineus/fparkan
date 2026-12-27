//! Typed boundary for Control.dll RVA 0x59a0 and its AniMesh calls.

use fparkan_assets::PreparedModel;
use fparkan_msh::{
    animesh_pose::{assembly::OwnedPoseMesh, cache::PoseMatrixMesh, pivot::root_node_pivot_5df0},
    animesh_scene::{
        setter::{set_scene_matrix_1fb0, SceneArithmetic, SceneSetHost, SceneSetInput},
        SceneTransform,
    },
    MshError,
};
use fparkan_x87::{
    animesh::pose::set_pose_sample_5890,
    control::pose::transition::{
        update_owner_phase_59a0, OwnerPhaseState, PhaseDevice, PosePhaseHost,
    },
    X87Stack,
};
use std::num::NonZeroU32;

/// The live receiver and virtual-call provider used by the scene setter.
/// `input_id` identifies the owner's published matrix in the host's address map.
pub struct BodyPhaseScene<'a, H> {
    pub scene: &'a mut SceneTransform,
    pub input_id: NonZeroU32,
    pub calls: H,
}

/// Object references are resolved at the corresponding native call site.
/// The two mesh references may refer to the same mesh or to different meshes.
pub trait BodyPhaseHost {
    type SceneCalls<'a>: SceneSetHost
    where
        Self: 'a;

    /// Owner +0x20, used by AniMesh.dll RVA 0x5890.
    fn sample_mesh(&mut self) -> Result<&mut OwnedPoseMesh, MshError>;

    /// Owner +0x1b4 and the model of its first mesh component.
    fn pivot_mesh(&mut self) -> Result<(&mut OwnedPoseMesh, &PreparedModel), MshError>;

    /// Owner scene receiver and its live input address map for publication.
    fn scene_for_publication<'a>(
        &'a mut self,
        matrix: &'a [u32; 16],
    ) -> Result<BodyPhaseScene<'a, Self::SceneCalls<'a>>, MshError>;

    /// Resolve the movement device after publication has succeeded.
    fn device_after_publish(&mut self) -> Result<Option<PhaseDevice<'_>>, MshError>;
}

pub(crate) struct PhaseAdapter<'a, H>(pub(crate) &'a mut H);

// AniMesh.dll RVA 0x5df0. Both body-phase updates and support initialization
// sample the authored root at the live interpolation endpoints.
pub(crate) fn root_pivot(
    mesh: &PoseMatrixMesh<'_>,
    model: &PreparedModel,
    arithmetic: &mut SceneArithmetic<'_>,
) -> Result<[u32; 3], MshError> {
    let root = mesh.matrices.first().ok_or_else(|| {
        MshError::InvalidGeometry("AniMesh.dll RVA 0x5df0: missing root node".into())
    })?;
    let source = model.pose_source().ok_or_else(|| {
        MshError::InvalidGeometry("AniMesh.dll RVA 0x5df0: missing model pose source".into())
    })?;
    root_node_pivot_5df0(
        source,
        root.authored_node,
        *mesh.interpolation,
        u8::from(mesh.scale.is_some()),
        mesh.scale.unwrap_or_default(),
        arithmetic.stack,
        arithmetic.cell,
        arithmetic.mxcsr,
    )
}

impl<H: BodyPhaseHost> PosePhaseHost for PhaseAdapter<'_, H> {
    type Error = MshError;

    fn update_mesh_sample(
        &mut self,
        alpha: u32,
        weight: u32,
        stack: &mut X87Stack,
        _mxcsr: &mut u32,
        _cell: &mut u32,
    ) -> Result<(), MshError> {
        let mesh = self.0.sample_mesh()?.view();
        set_pose_sample_5890(mesh.interpolation, mesh.caches, stack, alpha, weight);
        Ok(())
    }

    fn query_pivot(
        &mut self,
        pivot: &mut [u32; 3],
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<(), MshError> {
        let (mesh, model) = self.0.pivot_mesh()?;
        *pivot = root_pivot(
            &mesh.view(),
            model,
            &mut SceneArithmetic { stack, mxcsr, cell },
        )?;
        Ok(())
    }

    fn submit_scene(
        &mut self,
        selector: u32,
        matrix: &[u32; 16],
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<(), MshError> {
        let mut binding = self.0.scene_for_publication(matrix)?;
        set_scene_matrix_1fb0(
            binding.scene,
            selector,
            SceneSetInput::External(binding.input_id.get()),
            &mut SceneArithmetic { stack, mxcsr, cell },
            &mut binding.calls,
        )
    }

    fn device_after_publish(&mut self) -> Result<Option<PhaseDevice<'_>>, MshError> {
        self.0.device_after_publish()
    }
}

/// Control.dll RVA 0x59a0. Earlier mesh and scene changes survive a later error.
/// The host resolves the live mesh, scene and device at their native call sites.
///
/// # Errors
/// Returns an error from a missing mesh or pose source, a scene operation, or
/// a host callback. Changes made before the error remain visible.
pub fn update_body_phase_59a0(
    state: &mut OwnerPhaseState,
    clock: u32,
    stack: &mut X87Stack,
    mxcsr: &mut u32,
    cell: &mut u32,
    host: &mut impl BodyPhaseHost,
) -> Result<(), MshError> {
    update_owner_phase_59a0(state, clock, stack, mxcsr, cell, &mut PhaseAdapter(host))
}

#[cfg(test)]
mod tests;
