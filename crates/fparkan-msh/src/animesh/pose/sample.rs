//! AniMesh.dll key sampling for a node.

use crate::MshError;
use fparkan_x87::{ngi32::fast::quaternion_slerp_15d80, X87Stack};

mod tables;
#[cfg(test)]
pub(super) use tables::licensed_samples;
pub use tables::NodeSampleInput;

/// The two words at +4 and +6 of an AniMesh author row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeSampleAuthor {
    pub map_start: u16,
    pub last_key: u16,
}

/// A 0x18-byte key from the model's +0x18 table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeSampleKey {
    pub position: [u32; 3],
    pub frame: u32,
    pub rotation: [i16; 4],
}

/// The model tables read by AniMesh.dll RVA 0x12880.
#[derive(Clone, Copy, Debug)]
pub struct NodeSampleSource<'a> {
    pub authors: &'a [NodeSampleAuthor],
    pub frame_map: &'a [u16],
    pub keys: &'a [NodeSampleKey],
    pub frame_count: u32,
}

/// Native EAX, with output pointers represented by their object identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeSampleEax {
    Quaternion,
    Position,
    PositionZ(u32),
}

fn invalid() -> MshError {
    MshError::InvalidGeometry("AniMesh.dll RVA 0x12880: invalid key table".into())
}

fn unpack_rotation(
    key: &NodeSampleKey,
    scale: u32,
    order: [usize; 4],
    reload_last: bool,
    stack: &mut X87Stack,
) -> [u32; 4] {
    let mut result = [0; 4];
    for i in order {
        stack.fild_m32(i32::from(key.rotation[i]));
        stack.fmul_m32(scale);
        result[i] = stack.fstp_m32();
    }
    if reload_last {
        stack.fld_m32(result[0]);
        result[0] = stack.fstp_m32();
    }
    result
}

pub(super) fn interpolate_rotation_15d80(
    first: [u32; 4],
    second: [u32; 4],
    ratio: u32,
    length_cell: &mut u32,
    mxcsr: &mut u32,
    stack: &mut X87Stack,
) -> [u32; 4] {
    let mut memory = [0_u8; 48];
    for (i, word) in first.into_iter().chain(second).enumerate() {
        memory[4 * i..4 * i + 4].copy_from_slice(&word.to_le_bytes());
    }
    quaternion_slerp_15d80(&mut memory, 0, 16, 32, ratio, length_cell, mxcsr, stack);
    std::array::from_fn(|i| u32::from_le_bytes(memory[32 + 4 * i..36 + 4 * i].try_into().unwrap()))
}

/// AniMesh.dll RVA 0x12880. Sample one node into quaternion and position.
/// `scale` is AniMesh+0x26c60, initialized by RVA 0x13030. The interpolation
/// call uses Ngi32.dll RVA 0x15d80 and its shared arithmetic state.
///
/// # Errors
/// Returns an error if the supplied model tables cannot satisfy a native read.
#[allow(clippy::too_many_arguments)]
pub fn sample_node_12880<'a>(
    source: impl Into<NodeSampleInput<'a>>,
    node: u32,
    time: u32,
    quaternion: &mut [u32; 4],
    position: &mut [u32; 3],
    scale: u32,
    stack: &mut X87Stack,
    length_cell: &mut u32,
    mxcsr: &mut u32,
) -> Result<NodeSampleEax, MshError> {
    let source = source.into();
    let author = source.author(node).ok_or_else(invalid)?;
    stack.fld_m32(time);
    stack.fsub_m32(0x3f00_0000);
    let frame = stack.fistp_m64() as u32;

    let current = if frame >= source.frame_count() || author.map_start == u16::MAX {
        None
    } else {
        let map_index = u32::from(author.map_start).wrapping_add(frame) as usize;
        let key = source.mapped_key(map_index).ok_or_else(invalid)?;
        (key < author.last_key).then_some(usize::from(key))
    };
    let Some(index) = current else {
        let key = source
            .key(usize::from(author.last_key))
            .ok_or_else(invalid)?;
        // RVA 0x12c13 reloads the stored W before publishing it at 0x12c23.
        *quaternion = unpack_rotation(&key, scale, [3, 2, 1, 0], true, stack);
        *position = key.position;
        return Ok(NodeSampleEax::PositionZ(position[2]));
    };
    let key = source.key(index).ok_or_else(invalid)?;
    stack.fld_m32(time);
    if stack.fcomp_m32(key.frame) & 0x4000 != 0 {
        *quaternion = unpack_rotation(&key, scale, [0, 3, 2, 1], true, stack);
        *position = key.position;
        return Ok(NodeSampleEax::PositionZ(position[2]));
    }
    let next = source.key(index + 1).ok_or_else(invalid)?;
    stack.fld_m32(time);
    if stack.fcomp_m32(next.frame) & 0x4000 != 0 {
        *quaternion = unpack_rotation(&next, scale, [0, 3, 2, 1], true, stack);
        *position = next.position;
        return Ok(NodeSampleEax::Position);
    }

    // 0x12a39 stores the quotient before using it for translation and slerp.
    stack.fld_m32(time);
    stack.fsub_m32(key.frame);
    stack.fld_m32(next.frame);
    stack.fsub_m32(key.frame);
    stack.fdivp_st1();
    let ratio = stack.fstp_m32();
    stack.fld_m32(0x3f80_0000);
    stack.fsub_m32(ratio);
    stack.fld_st(0);
    stack.fmul_m32(key.position[0]);
    let x0 = stack.fstp_m32();
    stack.fld_st(0);
    stack.fmul_m32(key.position[1]);
    let y0 = stack.fstp_m32();
    stack.fmul_m32(key.position[2]);
    stack.fld_m32(ratio);
    stack.fmul_m32(next.position[0]);
    stack.fld_m32(ratio);
    stack.fmul_m32(next.position[1]);
    let y1 = stack.fstp_m32();
    stack.fld_m32(ratio);
    stack.fmul_m32(next.position[2]);
    let z1 = stack.fstp_m32();
    stack.fadd_m32(x0);
    position[0] = stack.fstp_m32();
    stack.fld_m32(y1);
    stack.fadd_m32(y0);
    position[1] = stack.fstp_m32();
    stack.fld_m32(z1);
    stack.fadd_st0_st(1);
    position[2] = stack.fstp_m32();
    stack.fstp_st0();

    // The next quaternion is converted first, then the current quaternion.
    let next_q = unpack_rotation(&next, scale, [0, 3, 2, 1], false, stack);
    let current_q = unpack_rotation(&key, scale, [3, 2, 1, 0], false, stack);
    *quaternion = interpolate_rotation_15d80(current_q, next_q, ratio, length_cell, mxcsr, stack);
    Ok(NodeSampleEax::Quaternion)
}

#[cfg(test)]
mod tests;
