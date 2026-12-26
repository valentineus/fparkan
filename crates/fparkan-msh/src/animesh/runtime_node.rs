//! Runtime node flags and their derived bytes in AniMesh.

use super::{
    node_state::MeshNodeState,
    pose::{PoseInterpolation, PoseNodeCache},
    VisibleNodeTable,
};
use fparkan_x87::animesh::pose::invalidate_0a2a0;
use std::collections::TryReserveError;

/// The runtime node words used by AniMesh RVA 0x5500.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuntimeNodeProperties {
    /// Global parent ordinal, or the native all-ones root value.
    pub parent: u32,
    /// The high three bytes of the flags DWORD at +0x14. Byte 0 is in PoseNodeCache.
    pub flags_upper: [u8; 3],
    /// Derived bytes at +0x111, +0x112 and +0x113.
    pub hidden: u8,
    pub own_phases: u8,
    pub world_rotation: u8,
    /// Mutable stage and type-1 value.
    pub state: MeshNodeState,
}

impl RuntimeNodeProperties {
    /// AniMesh.dll RVA 0x54e0 reads the complete flags word at node +0x14.
    pub fn node_flags_54e0(&self, cache: &PoseNodeCache) -> u32 {
        u32::from_le_bytes([
            cache.flags,
            self.flags_upper[0],
            self.flags_upper[1],
            self.flags_upper[2],
        ])
    }
}

/// AniMesh.dll RVA 0x5500. The slices share the same global node order.
/// Recursive parent links must be acyclic.
///
/// # Panics
/// Panics if the ordinal is outside the slices or their lengths differ.
///
/// # Errors
/// Returns an allocation error from the visibility-table rebuild.
pub fn change_node_flags_5500(
    nodes: &mut [RuntimeNodeProperties],
    caches: &mut [PoseNodeCache],
    pose: &mut PoseInterpolation,
    visible: &mut VisibleNodeTable,
    ordinal: usize,
    mode: u32,
    mask: u32,
) -> Result<usize, TryReserveError> {
    assert_eq!(nodes.len(), caches.len());
    let node = &mut nodes[ordinal];
    let cache = &mut caches[ordinal];
    let old_hidden = node.hidden;
    let old_own_phases = node.own_phases;
    let old_world_rotation = node.world_rotation;
    let flags = node.node_flags_54e0(cache);
    let flags = if mode & 1 != 0 {
        flags & !mask
    } else {
        flags | mask
    };
    let bytes = flags.to_le_bytes();
    cache.flags = bytes[0];
    node.flags_upper.copy_from_slice(&bytes[1..]);
    node.hidden = ((flags >> 2) & 1) as u8;
    node.own_phases = ((flags >> 3) & 1) as u8;
    node.world_rotation = ((flags >> 4) & 1) as u8;

    if old_own_phases != node.own_phases || old_world_rotation != node.world_rotation {
        invalidate_0a2a0(pose, caches, Some(ordinal));
    }
    if old_hidden != node.hidden {
        visible.rebuild_visible_nodes_93c0(nodes.iter().map(|node| node.hidden))?;
    }
    if mode & 0x200 != 0 {
        for child in 0..nodes.len() {
            if nodes[child].parent == ordinal as u32 {
                change_node_flags_5500(nodes, caches, pose, visible, child, mode, mask)?;
            }
        }
    }
    Ok(nodes.len())
}

#[cfg(test)]
mod tests;
