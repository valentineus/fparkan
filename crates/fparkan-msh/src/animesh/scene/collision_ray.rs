//! AniMesh collision traversal and node sphere queries.

use super::setter::SceneArithmetic;
use crate::{ModelAsset, MshError, NodeId, SlotId};

pub mod cast;
mod sphere;
pub use sphere::{node_sphere_15b60, sphere_scale_active_0e3e0, NodeSphereQuery};

/// Live runtime node fields used by the native scanner and its visitors.
pub struct MeshScanNode<'a> {
    /// Model containing the authored node and its geometry streams.
    pub model: &'a ModelAsset,
    /// Model-local Res1 node index.
    pub node: NodeId,
    /// Runtime node flags at +0x14.
    pub flags14: u32,
    /// Current state at +0x1c, used by the slot lookup.
    pub stage: i32,
    /// Runtime matrix at +0x20 when its backing was captured.
    pub world: Option<&'a [u32; 16]>,
}

/// Runtime node array at mesh +0x1a8/+0x1ac. A callback may change the live
/// fields and node count. The backing model for a published node must remain
/// addressable at its ordinal while the native scanner holds its pointers.
pub trait MeshScanHost {
    /// Current number of runtime nodes. The scanner reads this after each node.
    fn node_count(&self) -> u32;
    /// Resolve a runtime ordinal in the current node array.
    ///
    /// # Errors
    /// Return an error if the native node address has no backing object.
    fn node(&self, ordinal: u32) -> Result<MeshScanNode<'_>, MshError>;
}

/// Fields published before the node callback at +0x7f52.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeshScanNodeEvent {
    /// Runtime node ordinal in the mesh.
    pub ordinal: u32,
    /// Model-local authored node.
    pub node: NodeId,
    /// Slot selected before the callback.
    pub slot: SlotId,
}

/// Fields published before the batch callback at +0x8003.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeshScanBatchEvent {
    /// Current runtime node and its selected slot.
    pub node: MeshScanNodeEvent,
    /// Model-global Batch20 ordinal.
    pub batch: u32,
    /// Type-7 descriptor cursor at the start of this batch.
    pub descriptor: u32,
    /// Index stream offset in 16-bit elements.
    pub index_start: u32,
    /// Position stream offset in vertices.
    pub base_vertex: u32,
}

/// Fields published before the triangle callback at +0x8049.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeshScanTriangleEvent {
    /// Batch fields latched before its callback.
    pub batch: MeshScanBatchEvent,
    /// Triangle ordinal within this batch.
    pub triangle: u32,
    /// Current index-stream cursor in 16-bit elements.
    pub index_start: u32,
    /// Current model-global type-7 descriptor ordinal.
    pub descriptor: u32,
}

impl MeshScanTriangleEvent {
    /// Read the three index words when the visitor actually needs them.
    ///
    /// # Errors
    /// Return an error if the index stream does not contain the requested words.
    pub fn indices(self, model: &ModelAsset) -> Result<[u16; 3], MshError> {
        let start = self.index_start;
        let words = model
            .indices
            .get(start as usize..)
            .and_then(|v| v.get(..3))
            .ok_or_else(|| missing("triangle index stream"))?;
        Ok(words.try_into().unwrap())
    }
}

/// Virtual callbacks at the first three slots of the native scanner object.
/// Only the low byte of each return value is tested. Callbacks may change the
/// host and arithmetic state before the scanner continues.
pub trait MeshScanVisitor<H: MeshScanHost> {
    /// Virtual slot +0, called after the authored node mask passes.
    fn node(
        &mut self,
        host: &mut H,
        event: MeshScanNodeEvent,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError>;
    /// Virtual slot +4, called after the batch mask passes.
    fn batch(
        &mut self,
        host: &mut H,
        event: MeshScanBatchEvent,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError>;
    /// Virtual slot +8, called after the triangle descriptor mask passes.
    fn triangle(
        &mut self,
        host: &mut H,
        event: MeshScanTriangleEvent,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError>;
}

fn missing(field: &'static str) -> MshError {
    MshError::InvalidGeometry(format!("AniMesh.dll RVA 0x7e90: missing {field}"))
}

fn matches_mask(value: u32, include: u32, exclude: u32) -> bool {
    value & include == include && value & exclude == 0
}

fn slot<'a>(
    host: &'a impl MeshScanHost,
    event: MeshScanNodeEvent,
) -> Result<&'a crate::Slot, MshError> {
    host.node(event.ordinal)?
        .model
        .slots
        .get(event.slot.0 as usize)
        .ok_or_else(|| missing("selected Res2 slot"))
}

fn batch<'a>(
    host: &'a impl MeshScanHost,
    event: MeshScanNodeEvent,
    index: u32,
) -> Result<&'a crate::Batch, MshError> {
    host.node(event.ordinal)?
        .model
        .batches
        .get(index as usize)
        .ok_or_else(|| missing("Batch20"))
}

fn triangle(
    host: &impl MeshScanHost,
    event: MeshScanNodeEvent,
    index: u32,
) -> Result<u16, MshError> {
    host.node(event.ordinal)?
        .model
        .triangle_descriptors
        .as_ref()
        .and_then(|v| v.get(index as usize))
        .map(|v| v.tri_flags)
        .ok_or_else(|| missing("type-7 descriptor"))
}

/// AniMesh.dll RVA 0x7e90. Visit nodes, batches and triangles in native order.
/// `masks` holds the node, batch and triangle include/exclude pairs at +4..+1c.
/// The return value is the OR of the normalized low-byte triangle results.
///
/// # Errors
/// Propagates callback errors and reports missing backing streams with the RVA.
pub fn scan_mesh_7e90<H: MeshScanHost>(
    host: &mut H,
    visitor: &mut impl MeshScanVisitor<H>,
    masks: &[u32; 8],
    arithmetic: &mut SceneArithmetic<'_>,
) -> Result<u32, MshError> {
    let mut hit = 0;
    let mut ordinal = 0u32;
    while ordinal < host.node_count() {
        let node = host.node(ordinal)?;
        let Some(slot_index) = node
            .model
            .geometry_slot_index_124d0(node.node, node.stage)?
        else {
            ordinal = ordinal.wrapping_add(1);
            continue;
        };
        let selected = node
            .model
            .slots
            .get(slot_index.0 as usize)
            .ok_or_else(|| missing("selected Res2 slot"))?;
        let event = MeshScanNodeEvent {
            ordinal,
            node: node.node,
            slot: slot_index,
        };
        // The descriptor pointer is published before the node callback.
        let mut descriptor = u32::from(selected.tri_start);
        let flags = crate::node38_metadata(node.model, node.node)
            .ok_or_else(|| missing("Res1 header"))?
            .header_flags;
        if matches_mask(u32::from(flags), masks[1], masks[2])
            && visitor.node(host, event, arithmetic)? as u8 != 0
        {
            // Both slot fields are loaded after the node callback.
            let selected = slot(host, event)?;
            let first = u32::from(selected.batch_start);
            let end = first + u32::from(selected.batch_count);
            for index in first..end {
                let b = batch(host, event, index)?;
                let current = MeshScanBatchEvent {
                    node: event,
                    batch: index,
                    descriptor,
                    index_start: b.index_start,
                    base_vertex: b.base_vertex,
                };
                let flags = u32::from(b.batch_flags) | (u32::from(b.material_index_hi) << 16);
                let accepted = matches_mask(flags, masks[4], masks[5])
                    && visitor.batch(host, current, arithmetic)? as u8 != 0;
                // A rejected batch advances by floor(count / 3). An accepted
                // batch visits ceil(count / 3), even for an incomplete tail.
                let count = u32::from(batch(host, event, index)?.index_count);
                if accepted {
                    for local in 0..count.div_ceil(3) {
                        let flags = triangle(host, event, descriptor)?;
                        if matches_mask(u32::from(flags), masks[6], masks[7]) {
                            let tri = MeshScanTriangleEvent {
                                batch: current,
                                triangle: local,
                                index_start: current
                                    .index_start
                                    .wrapping_add(local.wrapping_mul(3)),
                                descriptor,
                            };
                            hit |= u32::from(visitor.triangle(host, tri, arithmetic)? as u8 != 0);
                        }
                        descriptor = descriptor.wrapping_add(1);
                    }
                } else {
                    descriptor = descriptor.wrapping_add(count / 3);
                }
            }
        }
        ordinal = ordinal.wrapping_add(1);
    }
    Ok(hit)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod live_tests;
