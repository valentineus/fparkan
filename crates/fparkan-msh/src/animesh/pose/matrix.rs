use super::cache::PoseMatrixNode;
use crate::MshError;

pub mod setter;

const IDENTITY_ADDRESS: u32 = 0x1002_5d88;

/// AniMesh.dll RVA 0x65a0. The module initializer fills the sixteen words
/// addressed by selector 1 before the first mesh query.
pub(super) const fn initialize_identity_65a0() -> [u32; 16] {
    let mut words = [0; 16];
    let mut index = 0;
    while index < 16 {
        words[index] = 0x3f80_0000;
        index += 5;
    }
    words
}

/// Dereference a previously returned address on a mesh whose rows use
/// base zero. No cache update occurs between the lookup and this read.
pub fn matrix_at_offset_5320(nodes: &[PoseMatrixNode], address: u32) -> Option<&[u32; 16]> {
    static IDENTITY: [u32; 16] = initialize_identity_65a0();
    if address == IDENTITY_ADDRESS {
        return Some(&IDENTITY);
    }
    let node = nodes.get((address / 0x130) as usize)?;
    match address % 0x130 {
        0x20 => Some(&node.world),
        0x60 => Some(&node.model),
        _ => None,
    }
}

/// Node storage fields at AniMesh mesh offsets +0x1a8 and +0x1ac.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeMatrixTable {
    pub base: u32,
    pub count: u32,
}

/// AniMesh.dll RVA 0x5320. The output identifies a matrix in the caller's
/// address space. The identity matrix uses the preferred image address.
/// The refresh callback implements AniMesh+0x8b30 and may replace the table.
pub fn node_matrix_5320(
    table: &mut NodeMatrixTable,
    node: u32,
    selector: u32,
    out: &mut u32,
    refresh: impl FnOnce(&mut NodeMatrixTable) -> Result<(), MshError>,
) -> Result<u32, MshError> {
    if selector == 1 {
        *out = IDENTITY_ADDRESS;
        return Ok(table.count);
    }

    refresh(table)?;
    let offset = match selector {
        0 => 0x60,
        2 => 0x20,
        _ => return Ok(table.count),
    };
    *out = table
        .base
        .wrapping_add(node.wrapping_mul(0x130))
        .wrapping_add(offset);
    Ok(table.count)
}

#[cfg(test)]
mod tests;
