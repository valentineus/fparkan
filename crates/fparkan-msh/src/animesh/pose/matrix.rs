use crate::MshError;

pub mod setter;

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
        *out = 0x10025d88;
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
