//! Live CTLD and AniMesh providers for the body's support setup.

pub(crate) mod activation;
pub(crate) mod activation_devices;
pub(crate) mod body_attachment;
mod drive;
#[cfg(test)]
pub(crate) mod physical_step;

use super::timeline::{
    owner_mesh::matrix::{MatrixAccess, PoseEvents},
    OwnerTimeline,
};
use fparkan_assets::{PreparedComponentControl, PreparedControlSupports};
use fparkan_msh::{animesh_scene::setter::SceneArithmetic, change_node_flags_5500, MshError};
use fparkan_x87::{
    animesh::pose::{set_pose_endpoints_58f0, set_pose_sample_5890},
    control::{
        camera::points::CameraPoint,
        pose::supports::{
            SupportGroup, SupportMember, SupportPoint, SupportReference, SupportState, SupportsHost,
        },
    },
    X87Stack,
};

/// Control.dll RVAs 0x8b10 and 0x1730. The caller supplies the CTLD of
/// component zero after its point links have been loaded.
pub fn load_support_groups_8b10(state: &mut SupportState, source: &PreparedControlSupports) {
    let groups = source.states().map(|(state, contacts)| SupportGroup {
        words: state.words,
        raw_contact_word: state.empty_contact_word,
        members: contacts
            .iter()
            .copied()
            .map(|words| SupportMember { words })
            .collect(),
    });
    let count = groups.len() as u32;
    if count == 0 {
        return;
    }
    state.contact_count = source.rows_per_state() as u32;
    state.group_count = count;
    state.physical_group_count = count;
    state.groups = groups.collect();
}

pub type AllocateReferences<'a> =
    dyn FnMut(u32) -> Result<Option<Vec<SupportReference>>, MshError> + 'a;

/// Borrow the mesh and its actual owner-level CPT links through one setup.
/// The allocator supplies backing words for a newly acquired allocation,
/// including bytes that Control's reference constructor leaves alone.
pub(crate) struct PoseSupport<'a, 'mesh, N: PoseEvents + ?Sized> {
    pub(crate) matrix: &'a mut MatrixAccess<'mesh, N>,
    pub(crate) timeline: &'a OwnerTimeline,
    pub(crate) controls: &'a [Option<PreparedComponentControl>],
    pub(crate) allocate_references: &'a mut AllocateReferences<'a>,
}

impl<N: PoseEvents + ?Sized> SupportsHost for PoseSupport<'_, '_, N> {
    type Error = MshError;

    fn set_endpoints(
        &mut self,
        first: [u32; 2],
        second: [u32; 2],
        stack: &mut X87Stack,
        _mxcsr: &mut u32,
        _cell: &mut u32,
    ) -> Result<(), MshError> {
        let mesh = &mut self.matrix.mesh;
        set_pose_endpoints_58f0(mesh.interpolation, mesh.caches, stack, [first, second]);
        Ok(())
    }

    fn set_sample(
        &mut self,
        alpha: u32,
        weight: u32,
        stack: &mut X87Stack,
        _mxcsr: &mut u32,
        _cell: &mut u32,
    ) -> Result<(), MshError> {
        let mesh = &mut self.matrix.mesh;
        set_pose_sample_5890(mesh.interpolation, mesh.caches, stack, alpha, weight);
        Ok(())
    }

    fn query_pivot(
        &mut self,
        output: &mut [u32; 3],
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<(), MshError> {
        *output = self
            .matrix
            .query_root_pivot_5df0(&mut SceneArithmetic { stack, mxcsr, cell })?;
        Ok(())
    }

    fn node_flags(&mut self, node: u32, _stack: &mut X87Stack) -> Result<u32, MshError> {
        let mesh = &self.matrix.mesh;
        let (properties, cache) = mesh
            .properties
            .get(node as usize)
            .zip(mesh.caches.get(node as usize))
            .ok_or_else(|| {
                MshError::InvalidGeometry(format!("AniMesh.dll RVA 0x54e0: invalid node {node}"))
            })?;
        Ok(properties.node_flags_54e0(cache))
    }

    fn set_node_flags(
        &mut self,
        node: u32,
        mode: u32,
        mask: u32,
        _stack: &mut X87Stack,
    ) -> Result<(), MshError> {
        let mesh = &mut self.matrix.mesh;
        if node as usize >= mesh.properties.len() || mesh.properties.len() != mesh.caches.len() {
            return Err(MshError::InvalidGeometry(format!(
                "AniMesh.dll RVA 0x5500: invalid node {node}"
            )));
        }
        change_node_flags_5500(
            mesh.properties,
            mesh.caches,
            mesh.interpolation,
            mesh.visible,
            node as usize,
            mode,
            mask,
        )
        .map(|_| ())
        .map_err(|error| MshError::InvalidGeometry(format!("AniMesh.dll RVA 0x5500: {error}")))
    }

    fn lookup_point(&mut self, id: u32) -> Result<Option<SupportPoint>, MshError> {
        let Some(&link) = self.timeline.points().get(id as usize) else {
            return Ok(None);
        };
        Ok(link.resolve(self.controls).map(|point| SupportPoint {
            point: CameraPoint {
                node: link.node,
                position: point.position.map(f32::to_bits),
                direction: point.direction.map(f32::to_bits),
            },
            authored_node_08: point.raw_signed_field_08 as u32,
        }))
    }

    fn node_matrix(
        &mut self,
        node: u32,
        selector: u32,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<Option<[u32; 16]>, MshError> {
        self.matrix
            .node_matrix_5320(node, selector, &mut SceneArithmetic { stack, mxcsr, cell })
    }

    fn allocate_references(
        &mut self,
        capacity: u32,
    ) -> Result<Option<Vec<SupportReference>>, MshError> {
        (self.allocate_references)(capacity)
    }
}

#[cfg(test)]
mod tests;
