use super::{NodePosePhase, PoseInterpolation, PoseNodeCache};
use crate::MshError;
use fparkan_x87::{animesh::pose::invalidate_0a2a0, X87Stack};

/// AniMesh.dll RVA 0x56c0, vtable +0x30. Compare the four node
/// endpoints in address order. An unordered FCOMP has C3 set and continues
/// the comparison, including when the raw words differ. The result is the
/// native EAX at return, including the final status word when unchanged.
/// Control's two input pairs are separate from the node's phase fields.
///
/// # Errors
/// Returns an error when the node is missing from either supplied slice.
pub fn set_node_endpoints_56c0(
    pose: &mut PoseInterpolation,
    caches: &mut [PoseNodeCache],
    phases: &mut [NodePosePhase],
    stack: &mut X87Stack,
    index: u32,
    endpoints: [[u32; 2]; 2],
) -> Result<u32, MshError> {
    let at = index as usize;
    let error = || MshError::InvalidGeometry(format!("AniMesh.dll RVA 0x56c0: node {index}"));
    if at >= caches.len() {
        return Err(error());
    }
    let node = phases.get_mut(at).ok_or_else(error)?;
    let offset = index.wrapping_mul(0x130);
    for (old_pair, new_pair) in node.phase_words.iter().zip(endpoints) {
        for (&old, new) in old_pair.iter().zip(new_pair) {
            stack.fld_m32(old);
            if stack.fcomp_m32(new) & 0x4000 == 0 {
                node.phase_words = endpoints;
                invalidate_0a2a0(pose, caches, Some(at));
                return Ok(offset);
            }
        }
    }
    Ok((offset & 0xffff0000) | u32::from(stack.status))
}

#[cfg(test)]
mod tests;
