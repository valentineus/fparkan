use crate::{read_u16, read_u32, MshError};

mod component_nodes;
mod model_cameras;
pub mod node_property;
pub mod pose;
pub(crate) mod runtime_node;
pub mod scene;
mod visibility;
pub use component_nodes::{count_component_nodes_57c0, first_component_node_5780};
pub use model_cameras::ModelCameras;
pub use runtime_node::{change_node_flags_5500, RuntimeNodeProperties};
pub use visibility::VisibleNodeTable;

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

/// AniMesh.dll RVA 0x101d0, draw-mode subset 0x10314..0x10389.
/// The class query is the agent's slot +0x2c (RVA 0x2fd0).
pub fn packet_mode(group: u32, header_flags: u16, class_is_three: impl FnOnce() -> bool) -> u32 {
    if group != 4 {
        0
    } else if header_flags & 0x20 != 0 {
        2
    } else if class_is_three() {
        0
    } else {
        1
    }
}

#[cfg(test)]
#[test]
fn packet_modes_from_original() {
    // Per flag, expected (mode, kind queries) for classes 3 and 4.
    let flags = [0x0, 0x10, 0x20, 0x30, 0x104, 0x800];
    let expected = [
        [[(0, 0), (0, 0)]; 6],
        [
            [(0, 1), (1, 1)],
            [(0, 1), (1, 1)],
            [(2, 0), (2, 0)],
            [(2, 0), (2, 0)],
            [(0, 1), (1, 1)],
            [(0, 1), (1, 1)],
        ],
    ];
    for (group, expected) in [0, 4].into_iter().zip(expected) {
        for (flags, expected) in flags.into_iter().zip(expected) {
            for (kind, expected) in [3, 4].into_iter().zip(expected) {
                let mut queries = 0;
                let mode = packet_mode(group, flags, || {
                    queries += 1;
                    kind == 3
                });
                assert_eq!((mode, queries), expected, "{group}:{flags:04x}:{kind}");
            }
        }
    }
}
