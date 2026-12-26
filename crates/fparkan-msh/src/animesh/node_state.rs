//! Runtime stage and type-1 value in the AniMesh node record.

use super::RuntimeNodeProperties;
use crate::MshError;
use fparkan_x87::X87Stack;

/// The mutable words at node offsets +0x1c and +0x124.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeshNodeState {
    /// Raw binary32 value at +0x124.
    pub type1_value_bits: u32,
    /// Visible stage at +0x1c.
    pub visible_stage: u32,
}

impl Default for MeshNodeState {
    fn default() -> Self {
        // AniMesh.dll RVA 0x123e0 initializes both fields.
        Self {
            visible_stage: 0,
            type1_value_bits: 0x3f80_0000,
        }
    }
}

const NODE_STRIDE: u32 = 0x130;

fn field_offset(ordinal: u32, field: u32) -> usize {
    ordinal.wrapping_mul(NODE_STRIDE).wrapping_add(field) as usize
}

fn record_index(offset: usize, field: usize) -> Option<usize> {
    let record = offset.checked_sub(field)?;
    (record % NODE_STRIDE as usize == 0).then_some(record / NODE_STRIDE as usize)
}

// AniMesh.dll RVA 0x5810. All representations use the same wrapped byte address.
pub(super) fn write_stage_5810(
    ordinal: u32,
    stage: u32,
    store: impl FnOnce(usize, u32) -> Option<()>,
) -> Result<u32, MshError> {
    let offset = field_offset(ordinal, 0x1c);
    store(offset, stage).ok_or_else(|| {
        MshError::InvalidGeometry(format!("AniMesh.dll RVA 0x5810: stage offset {offset:#x}"))
    })?;
    Ok(stage)
}

/// Apply the stage write to the mesh state retained by a provider table.
///
/// # Errors
/// Fails if the native address does not identify a stage word in this table.
pub fn set_projected_stage<T>(
    rows: &mut [T],
    ordinal: u32,
    stage: u32,
    state: impl FnOnce(&mut T) -> Option<&mut MeshNodeState>,
) -> Result<u32, MshError> {
    write_stage_5810(ordinal, stage, |offset, bits| {
        state(rows.get_mut(record_index(offset, 0x1c)?)?)?.visible_stage = bits;
        Some(())
    })
}

/// Store and return the complete stage DWORD on a runtime mesh.
///
/// # Errors
/// Returns an error if the wrapped address cannot be represented by this node slice.
pub fn set_node_stage_5810(
    nodes: &mut [RuntimeNodeProperties],
    ordinal: u32,
    stage: u32,
) -> Result<u32, MshError> {
    set_projected_stage(nodes, ordinal, stage, |node| Some(&mut node.state))
}

/// AniMesh.dll RVA 0x5750. Update the type-1 value for selector 0x200.
///
/// The FLD precedes the destination access and FSTP, including for NaN inputs.
///
/// # Errors
/// Returns an error if the selected wrapped address is outside the node slice.
pub fn set_node_type1_5750(
    nodes: &mut [RuntimeNodeProperties],
    ordinal: u32,
    selector: u32,
    bits: u32,
    stack: &mut X87Stack,
) -> Result<(), MshError> {
    if selector != 0x200 {
        return Ok(());
    }
    stack.fld_m32(bits);
    let offset = field_offset(ordinal, 0x124);
    let node = record_index(offset, 0x124)
        .and_then(|i| nodes.get_mut(i))
        .ok_or_else(|| {
            MshError::InvalidGeometry(format!(
                "AniMesh.dll RVA 0x5750: node field offset {offset:#x}"
            ))
        })?;
    node.state.type1_value_bits = stack.fstp_m32();
    Ok(())
}

#[cfg(test)]
mod tests;
