//! A single AniMesh receiver for support points, the camera and bounds.

use crate::MissionAssets;
use fparkan_assets::PreparedModel;
use fparkan_msh::{
    animesh_pose::{
        cache::{refresh_with_models_8b30, PoseMatrixMesh},
        matrix::{matrix_at_offset_5320, node_matrix_5320, NodeMatrixTable},
    },
    animesh_scene::{bounds::MeshBounds, setter::SceneArithmetic},
    MshError,
};

/// AniMesh.dll RVA 0xae10. Notification slots 4 and 5 can synchronously
/// change the live node table, the dirty bits and the bounds.
pub trait PoseEvents {
    fn notify(
        &mut self,
        mesh: &mut PoseMatrixMesh<'_>,
        bounds: &mut MeshBounds,
        kind: u32,
        changed: &[u32],
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError>;
}

/// All references are reborrowed for one sequence of native calls.
/// Matrix addresses are offsets from this receiver's current node table.
/// The scratch list stores positions in the active order, not node IDs.
pub(crate) struct MatrixAccess<'a, N: PoseEvents + ?Sized> {
    pub(crate) mesh: PoseMatrixMesh<'a>,
    pub(crate) assets: &'a MissionAssets,
    pub(crate) models: &'a [Option<usize>],
    pub(crate) changed: &'a mut [u32],
    pub(crate) bounds: &'a mut MeshBounds,
    pub(crate) events: &'a mut N,
    pub(crate) sample_scale: u32,
}

impl<N: PoseEvents + ?Sized> MatrixAccess<'_, N> {
    pub(crate) fn model(&self, component: u32) -> Option<&PreparedModel> {
        self.assets
            .models
            .get((*self.models.get(component as usize)?)?)
    }

    pub(crate) fn table(&self) -> NodeMatrixTable {
        NodeMatrixTable {
            base: 0,
            count: self.mesh.matrices.len() as u32,
        }
    }

    pub(crate) fn matrix(&self, address: u32) -> Option<&[u32; 16]> {
        matrix_at_offset_5320(self.mesh.matrices, address)
    }

    // AniMesh.dll RVA 0x8b30. No source array is built for a clean mesh.
    pub(crate) fn refresh(
        &mut self,
        table: &mut NodeMatrixTable,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        let assets = self.assets;
        let models = self.models;
        let bounds = &mut *self.bounds;
        let events = &mut *self.events;
        refresh_with_models_8b30(
            &mut self.mesh,
            |id| {
                assets
                    .models
                    .get((*models.get(id as usize)?)?)?
                    .pose_source()
            },
            self.sample_scale,
            self.changed,
            arithmetic.stack,
            arithmetic.cell,
            arithmetic.mxcsr,
            |mesh, kind, changed, stack, cell, mxcsr| {
                events.notify(
                    mesh,
                    bounds,
                    kind,
                    changed,
                    &mut SceneArithmetic { stack, cell, mxcsr },
                )
            },
        )?;
        *table = self.table();
        Ok(())
    }

    // AniMesh.dll RVA 0x5320. Resolve only after the refresh and callbacks.
    pub(crate) fn node_matrix_address_5320(
        &mut self,
        node: u32,
        selector: u32,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<Option<u32>, MshError> {
        let mut table = self.table();
        let mut address = 0;
        node_matrix_5320(&mut table, node, selector, &mut address, |table| {
            self.refresh(table, arithmetic)
        })?;
        Ok((selector <= 2).then_some(address))
    }

    // Only callers that consume the matrix immediately may use the value form.
    pub(crate) fn node_matrix_5320(
        &mut self,
        node: u32,
        selector: u32,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<Option<[u32; 16]>, MshError> {
        let Some(address) = self.node_matrix_address_5320(node, selector, arithmetic)? else {
            return Ok(None);
        };
        self.matrix(address).copied().map(Some).ok_or_else(|| {
            MshError::InvalidGeometry("AniMesh.dll RVA 0x5320: missing matrix backing".into())
        })
    }

    // AniMesh.dll RVA 0x5df0. The pivot comes from the authored root, not
    // the world matrix that includes its current position.
    pub(crate) fn query_root_pivot_5df0(
        &self,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<[u32; 3], MshError> {
        let root = self.mesh.matrices.first().ok_or_else(|| {
            MshError::InvalidGeometry("AniMesh.dll RVA 0x5df0: missing root node".into())
        })?;
        let model = self.model(root.component).ok_or_else(|| {
            MshError::InvalidGeometry("AniMesh.dll RVA 0x5df0: missing root model".into())
        })?;
        crate::control::body_phase::root_pivot(&self.mesh, model, arithmetic)
    }
}

#[cfg(test)]
mod pose_replay;
