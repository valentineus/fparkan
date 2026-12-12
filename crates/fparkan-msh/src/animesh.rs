use crate::{read_u16, MshError};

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
