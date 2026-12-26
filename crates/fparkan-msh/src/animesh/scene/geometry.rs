//! AniMesh mesh geometry queries used by the bounds prepass.

use crate::animesh::pose::matrix::{node_matrix_5320, NodeMatrixTable};
use crate::animesh::scene::setter::SceneArithmetic;
use crate::{ModelAsset, MshError, NodeId, Slot};
use fparkan_x87::{ngi32::point::transform_23fc0, X87Stack};

mod corners;
mod sphere;
pub use corners::{mesh_corners_f760, mesh_corners_overlapping_f760, CornerArgument};
pub use sphere::{mesh_sphere_f3b0, GeometrySphereEax};

/// Raw slot fields at +8 through +0x2f.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GeometrySlot {
    pub minimum: [u32; 3],
    pub maximum: [u32; 3],
    pub sphere: [u32; 4],
}

impl From<&Slot> for GeometrySlot {
    fn from(slot: &Slot) -> Self {
        Self {
            minimum: slot.aabb_min.map(f32::to_bits),
            maximum: slot.aabb_max.map(f32::to_bits),
            sphere: [
                slot.sphere_center[0].to_bits(),
                slot.sphere_center[1].to_bits(),
                slot.sphere_center[2].to_bits(),
                slot.sphere_radius.to_bits(),
            ],
        }
    }
}

impl ModelAsset {
    /// AniMesh.dll RVA 0x124d0, with native LOD 0 and state -1.
    ///
    /// # Errors
    /// Returns an error when the raw node or slot backing is incomplete.
    pub fn geometry_slot_124d0(
        &self,
        node: NodeId,
        current_stage: i32,
    ) -> Result<Option<&Slot>, MshError> {
        if self.node_stride != 38 {
            return Err(missing(0x124d0, "Res1 stride"));
        }
        let address = crate::animesh::slot_address(
            Some(&self.nodes_raw),
            0x8c,
            node.0,
            current_stage,
            0,
            -1,
        )?;
        if address == 0 {
            return Ok(None);
        }
        let index = (address - 0x8c) / 68;
        self.slots
            .get(index as usize)
            .map(Some)
            .ok_or_else(|| missing(0x124d0, "Res2 slot"))
    }
}

/// Live mesh fields and the synchronous pose refresh used by 0x5320.
pub trait GeometryHost {
    fn matrix_table(&self) -> NodeMatrixTable;
    /// Execute 0x8b30, updating the supplied table if the backing changes.
    fn refresh_pose(
        &mut self,
        table: &mut NodeMatrixTable,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError>;
    /// Resolve a matrix address returned by 0x5320.
    fn matrix(&self, address: u32) -> Option<&[u32; 16]>;
    /// Read the current node and execute its 0x124d0 slot query.
    fn slot(&self, node: u32) -> Result<Option<GeometrySlot>, MshError>;
    /// The mesh scale when its +0x154 byte is set.
    fn scale(&self) -> Option<[u32; 3]>;
    /// Invoke the owning scene's +0x20 matrix getter.
    fn scene_matrix(
        &mut self,
        _selector: u32,
        _arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<[u32; 16], MshError> {
        Err(missing(0x2470, "missing scene matrix provider"))
    }
    /// Read the selected root sphere after the scene callback.
    fn root_sphere(&self, _filtered: bool) -> Result<[u32; 4], MshError> {
        Err(missing(0xf3b0, "missing root sphere"))
    }
    /// Read the selected root corners after the scene callback.
    fn root_corners(&self, _filtered: bool) -> Result<[[u32; 3]; 8], MshError> {
        Err(missing(0xf760, "missing root corners"))
    }
    /// Current authored Res1 flags for a global node.
    fn node_flags(&self, _node: u32) -> Result<u16, MshError> {
        Err(missing(0xf760, "missing node flags"))
    }
    /// Current global parent index at node +0x18.
    fn node_parent(&self, _node: u32) -> Result<u32, MshError> {
        Err(missing(0xf760, "missing node parent"))
    }
}

fn missing(rva: u32, field: &'static str) -> MshError {
    MshError::InvalidGeometry(format!("AniMesh.dll RVA {rva:#x}: {field}"))
}

const IDENTITY: [u32; 16] = [
    0x3f80_0000,
    0,
    0,
    0,
    0,
    0x3f80_0000,
    0,
    0,
    0,
    0,
    0x3f80_0000,
    0,
    0,
    0,
    0,
    0x3f80_0000,
];

const FILTERED_OPTIONS: [u32; 4] = [0xfff, 0, 1, 2];

fn source(
    host: &mut impl GeometryHost,
    node: u32,
    selector: u32,
    arithmetic: &mut SceneArithmetic<'_>,
    rva: u32,
) -> Result<([u32; 16], Option<GeometrySlot>), MshError> {
    let mut table = host.matrix_table();
    let mut address = 0;
    node_matrix_5320(&mut table, node, selector, &mut address, |table| {
        host.refresh_pose(table, arithmetic)
    })?;
    let slot = host.slot(node)?;
    let matrix = match selector {
        1 => IDENTITY,
        0 | 2 => *host
            .matrix(address)
            .ok_or_else(|| missing(rva, "node matrix"))?,
        _ => return Err(missing(rva, "0x5320 left the matrix address unset")),
    };
    Ok((matrix, slot))
}

pub(super) fn transform(matrix: &[u32; 16], points: &mut [[u32; 3]], stack: &mut X87Stack) {
    let mut memory = [0u8; 60];
    for (word, bytes) in matrix[..12].iter().zip(memory[..48].chunks_exact_mut(4)) {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    for point in points {
        for (word, bytes) in point.iter().zip(memory[48..].chunks_exact_mut(4)) {
            bytes.copy_from_slice(&word.to_le_bytes());
        }
        transform_23fc0(&mut memory, 0, 48, stack);
        *point = std::array::from_fn(|i| {
            u32::from_le_bytes(memory[48 + 4 * i..52 + 4 * i].try_into().unwrap())
        });
    }
}

fn maximum_scale(stack: &mut X87Stack, scale: [u32; 3]) {
    stack.fld_m32(scale[0]);
    for factor in &scale[1..] {
        if stack.fcom_m32(*factor) & 0x0100 != 0 {
            stack.fstp_st0();
            stack.fld_m32(*factor);
        }
    }
}

#[cfg(test)]
mod tests;
