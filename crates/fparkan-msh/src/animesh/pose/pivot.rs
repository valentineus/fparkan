//! AniMesh.dll root-node pivot used by the controlled owner.

use super::{evaluate::node_local_matrix_12560, sample::NodeSampleInput, PoseInterpolation};
use crate::MshError;
use fparkan_x87::X87Stack;

/// AniMesh.dll RVA 0x26c60 after initialization of the GOG build.
const ROTATION_DECODE_SCALE: u32 = 0x3800_0100;

/// AniMesh.dll RVA 0x5df0. The native selector is unused. The first node is
/// sampled using its authored row and its translation is optionally multiplied
/// by the mesh scale.
///
/// # Errors
/// Returns the node evaluator's error for invalid or unselected samples.
pub fn root_node_pivot_5df0<'a>(
    source: impl Into<NodeSampleInput<'a>>,
    root_author: u32,
    pose: PoseInterpolation,
    scale_enabled: u8,
    scale: [u32; 3],
    stack: &mut X87Stack,
    length_cell: &mut u32,
    mxcsr: &mut u32,
) -> Result<[u32; 3], MshError> {
    const ONE: u32 = 0x3f80_0000;
    stack.fld_m32(pose.alpha);
    stack.fld_m32(pose.alpha);
    stack.fld_m32(ONE);
    stack.fsub_st0_st(1);
    stack.fmul_m32(pose.phase_words[1][0]);
    stack.fxch(1);
    stack.fmul_m32(pose.phase_words[1][1]);
    stack.faddp_st1();
    let phase_b = stack.fstp_m32();

    stack.fld_m32(ONE);
    stack.fsub_st0_st(1);
    stack.fmul_m32(pose.phase_words[0][0]);
    stack.fxch(1);
    stack.fmul_m32(pose.phase_words[0][1]);
    stack.faddp_st1();
    let phase_a = stack.fstp_m32();

    let local = node_local_matrix_12560(
        source,
        root_author,
        [phase_a, phase_b],
        pose.weight,
        ROTATION_DECODE_SCALE,
        stack,
        length_cell,
        mxcsr,
    )?;
    let mut pivot = [0; 3];
    for (value, index) in pivot.iter_mut().zip([3, 7, 11]) {
        stack.fld_m32(local.words[index]);
        *value = stack.fstp_m32();
    }
    if scale_enabled != 0 {
        for (value, factor) in pivot.iter_mut().zip(scale) {
            stack.fld_m32(factor);
            stack.fmul_m32(*value);
            *value = stack.fstp_m32();
        }
    }
    Ok(pivot)
}

#[cfg(test)]
mod tests;
