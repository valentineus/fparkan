//! Owned projection of the fields consumed by the AniMesh pose path.

use super::cache::{PoseMatrixMesh, PoseMatrixNode};
use super::{NodePosePhase, PoseInterpolation, PoseNodeCache};
use crate::animesh::{runtime_node::RuntimeNodeProperties, VisibleNodeTable};
use crate::{node38_metadata, ModelAsset, MshError, NodeId};

const ONE: u32 = 0x3f80_0000;
const IDENTITY: [u32; 16] = super::matrix::initialize_identity_65a0();

// AniMesh.dll RVA 0x123e0, followed by the fields written by 0xa460.
fn node_from_template(
    component: u32,
    author: u32,
    parent: u32,
    flags: u32,
) -> (
    PoseMatrixNode,
    RuntimeNodeProperties,
    NodePosePhase,
    PoseNodeCache,
) {
    let [low, high, middle, upper] = flags.to_le_bytes();
    (
        PoseMatrixNode {
            component,
            authored_node: author,
            sampled_phases: [0xbf80_0000; 2],
            local: IDENTITY,
            model: IDENTITY,
            world: IDENTITY,
            world_quaternions: [[ONE, 0, 0, 0]; 2],
        },
        RuntimeNodeProperties {
            parent,
            flags_upper: [high, middle, upper],
            hidden: 0,
            own_phases: 0,
            world_rotation: 0,
            state: crate::animesh::node_state::MeshNodeState::default(),
        },
        NodePosePhase {
            phase_words: [[0; 2]; 2],
            alpha: 0,
            weight: ONE,
            metric_128: 0,
        },
        PoseNodeCache {
            flags: low,
            valid: 0,
        },
    )
}

/// Owned fields shared by pose evaluation, node setters and scene assembly.
/// Each slice is indexed by the same global node ordinal.
pub struct OwnedPoseMesh {
    matrices: Vec<PoseMatrixNode>,
    properties: Vec<RuntimeNodeProperties>,
    phases: Vec<NodePosePhase>,
    caches: Vec<PoseNodeCache>,
    visible: VisibleNodeTable,
    interpolation: PoseInterpolation,
    world_dirty: u8,
    root_world: [u32; 16],
    scale_enabled: u8,
    scale: [u32; 3],
    extent: u32,
}

impl Default for OwnedPoseMesh {
    fn default() -> Self {
        Self::new()
    }
}

impl OwnedPoseMesh {
    /// AniMesh.dll RVA 0x68a0, pose fields after construction.
    pub fn new() -> Self {
        Self {
            matrices: Vec::new(),
            properties: Vec::new(),
            phases: Vec::new(),
            caches: Vec::new(),
            visible: VisibleNodeTable::default(),
            interpolation: PoseInterpolation {
                phase_words: [[0; 2]; 2],
                alpha: 0,
                weight: ONE,
                dirty: 1,
            },
            world_dirty: 1,
            root_world: IDENTITY,
            scale_enabled: 0,
            scale: [ONE; 3],
            extent: 0,
        }
    }

    /// Read a matrix after other calls have completed, without refreshing the pose.
    pub fn matrix_at_offset_5320(&self, address: u32) -> Option<&[u32; 16]> {
        super::matrix::matrix_at_offset_5320(&self.matrices, address)
    }

    /// Reborrow the live fields for AniMesh pose operations.
    pub fn view(&mut self) -> PoseMatrixMesh<'_> {
        self.view_with_extent().0
    }

    /// Reborrow the pose fields and the separate +0x150 cell used by 0x53b0.
    pub fn view_with_extent(&mut self) -> (PoseMatrixMesh<'_>, &mut u32) {
        let scale = (self.scale_enabled != 0).then_some(self.scale);
        (
            PoseMatrixMesh {
                matrices: &mut self.matrices,
                properties: &mut self.properties,
                phases: &mut self.phases,
                caches: &mut self.caches,
                visible: &mut self.visible,
                interpolation: &mut self.interpolation,
                world_dirty: &mut self.world_dirty,
                root_world: &mut self.root_world,
                scale,
            },
            &mut self.extent,
        )
    }

    /// The raw scale-enable byte and the three scale words at +0x154..+0x160.
    pub fn scale_parts_mut(&mut self) -> (&mut u8, &mut [u32; 3]) {
        (&mut self.scale_enabled, &mut self.scale)
    }

    /// The native scale-enable byte and its three raw words.
    pub fn scale_words(&self) -> (u8, [u32; 3]) {
        (self.scale_enabled, self.scale)
    }

    /// AniMesh.dll RVA 0xa460, node append portion. `component` is the
    /// runtime component ID. A nonzero ID omits author node zero. `mount` is
    /// the global mounting ordinal and `mount_name` is its Res10 name.
    ///
    /// # Errors
    /// Rejects malformed Node38 metadata or allocation failure. The mount
    /// ordinal is stored as a native word and is validated by its consumers.
    /// Existing node values are retained across successful appends.
    pub fn append_pose_0a460(
        &mut self,
        model: &ModelAsset,
        component: u32,
        mount: u32,
        mount_name: Option<&str>,
    ) -> Result<(), MshError> {
        let invalid =
            || MshError::InvalidGeometry("AniMesh.dll RVA 0xa460: invalid Node38 assembly".into());
        let old = self.matrices.len();
        let start = usize::from(component != 0);
        if model.node_stride != 38
            || model.node_count.checked_mul(38) != Some(model.nodes_raw.len())
            || model.node_count > u32::MAX as usize
            || model
                .node_names
                .as_ref()
                .is_some_and(|names| names.len() != model.node_count)
            || (component != 0 && model.node_count == 0)
        {
            return Err(invalid());
        }
        let count = model.node_count.saturating_sub(start);
        if old.checked_add(count).is_none_or(|n| n > u32::MAX as usize) {
            return Err(invalid());
        }
        let name = if component == 0 && mount == 0 {
            model
                .node_names
                .as_ref()
                .and_then(|names| names.first())
                .and_then(Option::as_deref)
        } else {
            mount_name
        };
        let central = name
            .map(|s| s.split('\0').next().unwrap_or_default().as_bytes())
            .is_some_and(|s| s.windows(b"central".len()).any(|part| part == b"central"));
        let base = if component == 0 {
            0
        } else {
            (old as u32).wrapping_sub(1)
        };
        let allocation =
            |_| MshError::InvalidGeometry("AniMesh.dll RVA 0xa460: node allocation".into());
        self.matrices.try_reserve(count).map_err(allocation)?;
        self.properties.try_reserve(count).map_err(allocation)?;
        self.phases.try_reserve(count).map_err(allocation)?;
        self.caches.try_reserve(count).map_err(allocation)?;
        for author in start..model.node_count {
            let meta = node38_metadata(model, NodeId(author as u32)).ok_or_else(invalid)?;
            let raw = meta.parent_or_link_raw;
            let parent = if raw == 0 {
                mount
            } else if raw == u16::MAX {
                base.wrapping_sub(1)
            } else {
                base.wrapping_add(u32::from(raw))
            };
            let first = author == start;
            let flags = u32::from(first) * 0x0100_0000
                | u32::from(meta.header_flags & 0x0800 != 0 && central);
            let (matrix, properties, phase, cache) =
                node_from_template(component, author as u32, parent, flags);
            self.matrices.push(matrix);
            self.properties.push(properties);
            self.phases.push(phase);
            self.caches.push(cache);
        }
        self.interpolation.dirty = 1;
        self.world_dirty = 1;
        self.visible
            .rebuild_visible_nodes_93c0(self.properties.iter().map(|node| node.hidden))
            .map_err(|_| {
                MshError::InvalidGeometry("AniMesh.dll RVA 0x93c0: visibility allocation".into())
            })
    }
}

#[cfg(test)]
mod tests;
