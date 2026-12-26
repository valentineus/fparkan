use super::{PoseInterpolation, PoseNodeCache};
use crate::MshError;
use fparkan_x87::{animesh::pose::invalidate_0a2a0, X87Stack};

const C3: u16 = 0x4000;

/// The words in one 0x130-byte AniMesh node used by the phase setters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodePosePhase {
    /// Pairs at +0x100/+0x104 and +0x108/+0x10c.
    pub phase_words: [[u32; 2]; 2],
    /// Raw word at +0x114.
    pub alpha: u32,
    /// Raw word at +0x118.
    pub weight: u32,
    /// Binary32 word at +0x128.
    pub metric_128: u32,
}

fn node_error(rva: u32, index: u32) -> MshError {
    MshError::InvalidGeometry(format!("AniMesh.dll RVA {rva:#x}: node {index}"))
}

/// AniMesh.dll RVA 0x5630, vtable +0x28. The return is the native EAX.
/// The phase and cache slices describe the same indexed nodes.
///
/// # Errors
/// Returns an error when the index is outside either supplied node slice.
pub fn set_node_sample_5630(
    pose: &mut PoseInterpolation,
    caches: &mut [PoseNodeCache],
    phases: &mut [NodePosePhase],
    stack: &mut X87Stack,
    index: u32,
    alpha: u32,
    weight: u32,
) -> Result<u32, MshError> {
    let at = index as usize;
    if at >= caches.len() {
        return Err(node_error(0x5630, index));
    }
    let node = phases
        .get_mut(at)
        .ok_or_else(|| node_error(0x5630, index))?;
    let offset = index.wrapping_mul(0x130);

    stack.fld_m32(node.alpha);
    let status = stack.fcomp_m32(alpha);
    if status & C3 != 0 {
        return Ok((offset & 0xffff0000) | u32::from(status));
    }

    stack.fld_m32(node.phase_words[0][0]);
    let mut status = stack.fcomp_m32(node.phase_words[0][1]);
    node.alpha = alpha;
    node.weight = weight;
    if status & C3 != 0 {
        stack.fld_m32(node.phase_words[1][0]);
        status = stack.fcomp_m32(node.phase_words[1][1]);
    }
    if status & C3 == 0 {
        invalidate_0a2a0(pose, caches, Some(at));
        Ok(offset)
    } else {
        Ok((weight & 0xffff0000) | u32::from(status))
    }
}

/// AniMesh.dll RVA 0x56a0, vtable +0x2c. The FLD/FSTP pair writes +0x128.
/// `nodes_base` is the modeled 32-bit value of the mesh's +0x1a8 pointer,
/// which remains in EAX on return.
///
/// # Errors
/// Returns an error when the index is outside the supplied node slice.
pub fn set_node_metric_56a0(
    phases: &mut [NodePosePhase],
    stack: &mut X87Stack,
    index: u32,
    metric: u32,
    nodes_base: u32,
) -> Result<u32, MshError> {
    let node = phases
        .get_mut(index as usize)
        .ok_or_else(|| node_error(0x56a0, index))?;
    stack.fld_m32(metric);
    node.metric_128 = stack.fstp_m32();
    Ok(nodes_base)
}

#[cfg(test)]
mod tests;
