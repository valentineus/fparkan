use super::super::cache::{PoseMatrixMesh, PoseMatrixNode};
use crate::MshError;
use fparkan_x87::{animesh::pose::invalidate_0a2a0, X87Stack};

/// The 16 words supplied to AniMesh.dll 0x53b0. A node source addresses the
/// contiguous native world, model and local matrices in that order.
#[derive(Clone, Copy, Debug)]
pub enum MatrixWriteSource<'a> {
    External(&'a [u32; 16]),
    NodeWords { ordinal: u32, start: usize },
}

fn missing(rva: u32, field: &'static str) -> MshError {
    MshError::InvalidGeometry(format!("AniMesh.dll RVA {rva:#x}: {field}"))
}

// The native node offset is calculated with a 32-bit multiply.
fn node_index(ordinal: u32) -> Option<usize> {
    let offset = ordinal.wrapping_mul(0x130);
    (offset % 0x130 == 0).then_some((offset / 0x130) as usize)
}

fn node_address(mesh: &PoseMatrixMesh<'_>, ordinal: u32) -> Option<usize> {
    mesh.matrices
        .get(node_index(ordinal)?)
        .map(|node| node as *const PoseMatrixNode as usize)
}

fn retained_node(
    mesh: &PoseMatrixMesh<'_>,
    address: Option<usize>,
    rva: u32,
) -> Result<usize, MshError> {
    let address = address.ok_or_else(|| missing(rva, "node address"))?;
    let bytes = address
        .checked_sub(mesh.matrices.as_ptr() as usize)
        .ok_or_else(|| missing(rva, "retained node backing"))?;
    let size = std::mem::size_of::<PoseMatrixNode>();
    let index = bytes / size;
    if bytes % size != 0 || index >= mesh.matrices.len() {
        return Err(missing(rva, "retained node backing"));
    }
    Ok(index)
}

fn node_word(node: &PoseMatrixNode, index: usize) -> Option<u32> {
    match index {
        0..=15 => Some(node.world[index]),
        16..=31 => Some(node.model[index - 16]),
        32..=47 => Some(node.local[index - 32]),
        _ => None,
    }
}

// REP MOVSD reads the source again for each word, including after writes that
// overlap it. The second copy restarts at the original source address.
fn copy_matrix(
    mesh: &mut PoseMatrixMesh<'_>,
    destination: Option<usize>,
    source: MatrixWriteSource<'_>,
    source_address: Option<usize>,
    model: bool,
) -> Result<(), MshError> {
    let rva = if model { 0x53fd } else { 0x53f1 };
    let dst = retained_node(mesh, destination, rva)?;
    let start = match source {
        MatrixWriteSource::External(words) => {
            if model {
                mesh.matrices[dst].model = *words;
            } else {
                mesh.matrices[dst].world = *words;
            }
            return Ok(());
        }
        MatrixWriteSource::NodeWords { start, .. } => start,
    };
    let src = retained_node(mesh, source_address, rva)?;
    for i in 0..16 {
        let at = start
            .checked_add(i)
            .ok_or_else(|| missing(rva, "source word"))?;
        let value =
            node_word(&mesh.matrices[src], at).ok_or_else(|| missing(rva, "source word"))?;
        if model {
            mesh.matrices[dst].model[i] = value;
        } else {
            mesh.matrices[dst].world[i] = value;
        }
    }
    Ok(())
}

/// AniMesh.dll RVA 0x53b0. Publish a world matrix, invalidate the node, and
/// update the +0x150 extent from the retained world matrix after notification.
/// The mode argument is unused by the native function. The source address is
/// retained across the first notification and the destination across the
/// second. Both notifications share the caller's floating-point state.
///
/// # Errors
/// Returns an error if a native access cannot be represented by the current
/// typed backing, or if either notification fails. Earlier writes remain visible.
#[allow(clippy::too_many_arguments)]
pub fn set_node_matrix_53b0<'a>(
    mesh: &mut PoseMatrixMesh<'a>,
    extent: &mut u32,
    node: u32,
    _mode: u32,
    source: MatrixWriteSource<'_>,
    stack: &mut X87Stack,
    length_cell: &mut u32,
    mxcsr: &mut u32,
    mut notify: impl FnMut(
        &mut PoseMatrixMesh<'a>,
        &mut u32,
        u32,
        u32,
        &mut X87Stack,
        &mut u32,
        &mut u32,
    ) -> Result<(), MshError>,
) -> Result<(), MshError> {
    let source_address = match source {
        MatrixWriteSource::External(_) => None,
        MatrixWriteSource::NodeWords { ordinal, .. } => node_address(mesh, ordinal),
    };
    notify(mesh, extent, node, 4, stack, length_cell, mxcsr)?;
    let destination = node_address(mesh, node);
    copy_matrix(mesh, destination, source, source_address, false)?;
    copy_matrix(mesh, destination, source, source_address, true)?;

    let cache = node_index(node)
        .filter(|&index| index < mesh.caches.len())
        .ok_or_else(|| missing(0x5401, "node cache"))?;
    invalidate_0a2a0(mesh.interpolation, mesh.caches, Some(cache));
    notify(mesh, extent, node, 5, stack, length_cell, mxcsr)?;

    let dst = retained_node(mesh, destination, 0x5416)?;
    let world = &mesh.matrices[dst].world;
    stack.fld_m32(world[3]);
    stack.fld_m32(world[7]);
    let y = stack.fstp_m32();
    stack.fld_m32(world[11]);
    let z = stack.fstp_m32();
    stack.fld_m32(mesh.root_world[7]);
    let center_y = stack.fstp_m32();
    stack.fld_m32(mesh.root_world[11]);
    let center_z = stack.fstp_m32();
    stack.fsubr_m32(mesh.root_world[3]);
    stack.fld_m32(center_y);
    stack.fsub_m32(y);
    stack.fld_m32(center_z);
    stack.fsub_m32(z);
    stack.fld_st(0);
    stack.fmul_st0_st1();
    stack.fld_st(2);
    stack.fmul_st0_st3();
    stack.faddp_st1();
    stack.fld_st(3);
    stack.fmul_st0_st4();
    stack.faddp_st1();
    stack.fsqrt();
    stack.fstp_st3();
    stack.fstp_st0();
    stack.fstp_st0();
    let candidate = stack.fstp_m32();
    stack.fld_m32(*extent);
    let status = stack.fcomp_m32(candidate);
    *extent = if status & 0x4100 != 0 {
        candidate
    } else {
        // 0x547e reloads the live extent before writing it back.
        *extent
    };
    Ok(())
}

#[cfg(test)]
#[path = "setter/tests.rs"]
mod tests;
