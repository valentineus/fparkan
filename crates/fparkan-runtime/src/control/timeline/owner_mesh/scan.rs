//! Live node projection used by the AniMesh 0x7e90 scanner.

use super::matrix::{MatrixAccess, PoseEvents};
use fparkan_msh::{
    animesh_scene::collision_ray::{MeshScanHost, MeshScanNode},
    MshError, NodeId,
};

fn missing(field: &str) -> MshError {
    MshError::InvalidGeometry(format!("AniMesh.dll RVA 0x7e90: {field}"))
}

impl<N: PoseEvents + ?Sized> MeshScanHost for MatrixAccess<'_, N> {
    fn node_count(&self) -> u32 {
        self.mesh.matrices.len() as u32
    }

    fn node(&self, ordinal: u32) -> Result<MeshScanNode<'_>, MshError> {
        let index = ordinal as usize;
        let node = self
            .mesh
            .matrices
            .get(index)
            .ok_or_else(|| missing("runtime node"))?;
        let properties = self
            .mesh
            .properties
            .get(index)
            .ok_or_else(|| missing("runtime node properties"))?;
        let cache = self
            .mesh
            .caches
            .get(index)
            .ok_or_else(|| missing("runtime node cache"))?;
        let model = self
            .model(node.component)
            .ok_or_else(|| missing("component model"))?;
        Ok(MeshScanNode {
            model: &model.validated,
            node: NodeId(node.authored_node),
            flags14: properties.node_flags_54e0(cache),
            stage: properties.state.visible_stage as i32,
            world: Some(&node.world),
        })
    }
}

#[cfg(test)]
mod tests;
