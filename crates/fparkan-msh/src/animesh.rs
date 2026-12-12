use crate::{read_u16, read_u32, MshError};

/// AniMesh.dll RVA 0x2fd0, vtable 0x201d4 + 0x2c. Returns the complete DWORD.
///
/// # Errors
/// The supplied agent must contain the word at offset 0x6d8.
pub fn agent_kind(agent: &[u8]) -> Result<u32, MshError> {
    read_u32(agent, 0x6d8)
        .map_err(|_| MshError::InvalidGeometry("AniMesh.dll RVA 0x2fd0: missing class".into()))
}

/// AniMesh.dll RVA 0x5810. `nodes` starts at the pointer in self + 0x1a8.
///
/// # Errors
/// Returns an error if the addressed stage word lies outside the node buffer.
pub fn set_node_stage(nodes: &mut [u8], node: u32, stage: u32) -> Result<u32, MshError> {
    let scaled = node.wrapping_add(node.wrapping_mul(8));
    let record = node.wrapping_add(scaled.wrapping_mul(2)) << 4;
    let offset = record.wrapping_add(0x1c) as usize;
    let field = nodes
        .get_mut(offset..)
        .and_then(|tail| tail.get_mut(..4))
        .ok_or_else(|| {
            MshError::InvalidGeometry(format!("AniMesh.dll RVA 0x5810: stage offset {offset:#x}"))
        })?;
    field.copy_from_slice(&stage.to_le_bytes());
    Ok(stage)
}

/// AniMesh.dll RVA 0x124d0. The model supplies the node stream and the
/// address of slot zero. The two stack arguments are LOD, then state.
pub(super) fn slot_address(
    nodes: Option<&[u8]>,
    slot_base: u32,
    node: u32,
    current_state: i32,
    lod: u32,
    mut state: i32,
) -> Result<u32, MshError> {
    let Some(nodes) = nodes else {
        return Ok(0);
    };
    if state == -1 {
        state = current_state;
    }
    let row = (state as u32).wrapping_mul(5);
    let column = lod.wrapping_add(node.wrapping_mul(9).wrapping_mul(2));
    let word = row.wrapping_add(column.wrapping_add(node));
    let offset = word.wrapping_mul(2).wrapping_add(8);
    let slot = read_u16(nodes, offset as usize).ok_or_else(|| {
        MshError::InvalidGeometry(format!("AniMesh.dll RVA 0x124d0: Res1 offset {offset:#x}"))
    })?;
    if slot == u16::MAX {
        return Ok(0);
    }
    let slot = u32::from(slot);
    let record = (slot << 4) + slot;
    Ok(slot_base.wrapping_add(record * 4))
}
