//! AniMesh.dll pose interpolation state and node-cache invalidation.

use crate::X87Stack;

const C3: u16 = 0x4000;

/// Mesh fields at +0x1e4 through +0x1fc. Float values retain their raw bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PoseInterpolation {
    pub phase_words: [[u32; 2]; 2],
    pub alpha: u32,
    pub weight: u32,
    pub dirty: u8,
}

/// Node fields at +0x14 and +0x110 in each 0x130-byte record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PoseNodeCache {
    pub flags: u8,
    pub valid: u8,
}

/// AniMesh.dll RVA 0x0a2a0. `None` visits every node. An individual index
/// must refer to an existing node, as required by the native caller.
pub fn invalidate_0a2a0(
    pose: &mut PoseInterpolation,
    nodes: &mut [PoseNodeCache],
    index: Option<usize>,
) {
    if let Some(index) = index {
        nodes[index].valid = 0;
    } else {
        for node in nodes {
            if node.flags & 0x0c == 0 {
                node.valid = 0;
            }
        }
    }
    pose.dirty = 1;
}

/// AniMesh.dll RVA 0x5890. Equal or unordered alpha values leave both
/// sample words unchanged. The two endpoint comparisons can invalidate nodes.
pub fn set_pose_sample_5890(
    pose: &mut PoseInterpolation,
    nodes: &mut [PoseNodeCache],
    stack: &mut X87Stack,
    alpha: u32,
    weight: u32,
) {
    stack.fld_m32(pose.alpha);
    if stack.fcomp_m32(alpha) & C3 != 0 {
        return;
    }

    stack.fld_m32(pose.phase_words[0][0]);
    let first = stack.fcomp_m32(pose.phase_words[0][1]);
    pose.alpha = alpha;
    pose.weight = weight;
    if first & C3 == 0 {
        invalidate_0a2a0(pose, nodes, None);
        return;
    }

    stack.fld_m32(pose.phase_words[1][0]);
    if stack.fcomp_m32(pose.phase_words[1][1]) & C3 == 0 {
        invalidate_0a2a0(pose, nodes, None);
    }
}

/// AniMesh.dll RVA 0x58f0. Compare in address order and publish all four
/// endpoint words on the first unequal comparison.
pub fn set_pose_endpoints_58f0(
    pose: &mut PoseInterpolation,
    nodes: &mut [PoseNodeCache],
    stack: &mut X87Stack,
    endpoints: [[u32; 2]; 2],
) {
    for (pair, new_pair) in endpoints.iter().enumerate() {
        for (index, &new) in new_pair.iter().enumerate() {
            let old = pose.phase_words[pair][index];
            stack.fld_m32(old);
            if stack.fcomp_m32(new) & C3 == 0 {
                pose.phase_words = endpoints;
                invalidate_0a2a0(pose, nodes, None);
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests;
