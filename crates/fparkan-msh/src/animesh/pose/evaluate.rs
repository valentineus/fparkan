use super::sample::{interpolate_rotation_15d80, sample_node_12880, NodeSampleInput};
use super::vector::vector_component_words;
use crate::MshError;
use fparkan_x87::{ngi32::fast::quaternion_matrix_1d830, X87Stack};

const ONE: u32 = 0x3f80_0000;
const C0: u16 = 0x0100;
const C3: u16 = 0x4000;

/// Native EAX on return from AniMesh.dll RVA 0x12560.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalMatrixEax {
    PositionZ(u32),
    QuaternionMatrixStack,
}

/// Row-major affine matrix returned by AniMesh.dll RVA 0x12560.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalNodeMatrix {
    pub words: [u32; 16],
    pub eax: LocalMatrixEax,
}

/// Words consumed at RVA 0x126b5 when neither key sample wrote its temporaries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalPoseScratch {
    pub quaternions: [[u32; 4]; 2],
    pub positions: [[u32; 3]; 2],
}

/// Two phase arguments and optional contents of the untouched local buffers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalPoseRequest<'a> {
    pub phase: [u32; 2],
    pub scratch: Option<&'a LocalPoseScratch>,
}

impl From<[u32; 2]> for LocalPoseRequest<'_> {
    fn from(phase: [u32; 2]) -> Self {
        Self {
            phase,
            scratch: None,
        }
    }
}

fn quaternion_matrix(q: [u32; 4], mxcsr: &mut u32, stack: &mut X87Stack) -> [u32; 16] {
    let mut bytes = [0; 80];
    for (word, output) in q.into_iter().zip(bytes[..16].chunks_exact_mut(4)) {
        output.copy_from_slice(&word.to_le_bytes());
    }
    quaternion_matrix_1d830(&mut bytes, 0, 16, mxcsr, stack);
    std::array::from_fn(|index| {
        let at = 16 + index * 4;
        u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
    })
}

// AniMesh.dll RVA 0x12c50 or 0x12c80 receives the three vector components.
fn quaternion_components(
    first: [u32; 4],
    second: [u32; 4],
    subtract: bool,
    stack: &mut X87Stack,
) -> [u32; 4] {
    let [a, ax, ay, az] = first;
    let [b, bx, by, bz] = second;
    stack.fld_m32(a);
    if subtract {
        stack.fsub_m32(b);
    } else {
        stack.fadd_m32(b);
    }
    let scalar = stack.fstp_m32();
    let [x, y, z] = vector_component_words([ax, ay, az], [bx, by, bz], subtract, stack);
    [scalar, x, y, z]
}

fn push_norm_squared(q: [u32; 4], stack: &mut X87Stack) {
    stack.fld_m32(q[3]);
    stack.fmul_m32(q[3]);
    for index in (0..3).rev() {
        stack.fld_m32(q[index]);
        stack.fmul_m32(q[index]);
        stack.faddp_st1();
    }
}

/// AniMesh.dll RVA 0x12560. Selects up to two key samples and produces a
/// local node matrix using the original quaternion and translation paths.
/// Shared Ngi32 state is threaded through the key samples and rotation blend.
///
/// # Errors
/// Invalid model tables are reported by the sampler. When neither phase is
/// selected, the caller must supply the words already in the native buffers.
#[allow(clippy::too_many_arguments)]
pub fn node_local_matrix_12560<'a, 'b>(
    source: impl Into<NodeSampleInput<'a>>,
    node: u32,
    request: impl Into<LocalPoseRequest<'b>>,
    weight: u32,
    scale: u32,
    stack: &mut X87Stack,
    length_cell: &mut u32,
    mxcsr: &mut u32,
) -> Result<LocalNodeMatrix, MshError> {
    let LocalPoseRequest { phase, scratch } = request.into();
    let source = source.into();
    stack.fld_m32(weight);
    let first = stack.fcomp_m32(ONE) & C0 != 0 && {
        stack.fld_m32(phase[0]);
        stack.fcomp_m32(0) & C0 == 0
    };
    stack.fld_m32(weight);
    let second = stack.fcomp_m32(0) & (C0 | C3) == 0 && {
        stack.fld_m32(phase[1]);
        stack.fcomp_m32(0) & C0 == 0
    };

    let mut read = |time| {
        let mut q = [0; 4];
        let mut position = [0; 3];
        sample_node_12880(
            source,
            node,
            time,
            &mut q,
            &mut position,
            scale,
            stack,
            length_cell,
            mxcsr,
        )?;
        Ok::<_, MshError>((q, position))
    };
    let a = first.then(|| read(phase[0])).transpose()?;
    let b = second.then(|| read(phase[1])).transpose()?;
    let (a, b) = match (a, b, scratch) {
        (None, None, Some(scratch)) => {
            let [qa, qb] = scratch.quaternions;
            let [old, new] = scratch.positions;
            (Some((qa, old)), Some((qb, new)))
        }
        _ => (a, b),
    };
    let (mut words, position, eax) = match (a, b) {
        (Some((q, position)), None) | (None, Some((q, position))) => (
            quaternion_matrix(q, mxcsr, stack),
            position,
            LocalMatrixEax::PositionZ(position[2]),
        ),
        (Some((qa, old)), Some((mut qb, new))) => {
            let difference = quaternion_components(qa, qb, true, stack);
            let sum = quaternion_components(qa, qb, false, stack);
            push_norm_squared(difference, stack);
            push_norm_squared(sum, stack);
            if stack.fcompp() & C0 != 0 {
                for value in &mut qb {
                    stack.fld_m32(*value);
                    stack.fchs();
                    *value = stack.fstp_m32();
                }
            }
            let q = interpolate_rotation_15d80(qa, qb, weight, length_cell, mxcsr, stack);
            let matrix = quaternion_matrix(q, mxcsr, stack);

            // Only the old X/Y and new Y/Z products are stored separately.
            stack.fld_m32(ONE);
            stack.fsub_m32(weight);
            stack.fld_m32(old[0]);
            stack.fmul_st0_st1();
            let x0 = stack.fstp_m32();
            stack.fld_m32(old[1]);
            stack.fmul_st0_st1();
            let y0 = stack.fstp_m32();
            stack.fmul_m32(old[2]);
            stack.fld_m32(new[0]);
            stack.fmul_m32(weight);
            stack.fld_m32(new[1]);
            stack.fmul_m32(weight);
            let y1 = stack.fstp_m32();
            stack.fld_m32(new[2]);
            stack.fmul_m32(weight);
            let z1 = stack.fstp_m32();
            stack.fadd_m32(x0);
            stack.fld_m32(y1);
            stack.fadd_m32(y0);
            let y = stack.fstp_m32();
            stack.fld_m32(z1);
            stack.fadd_st0_st(2);
            let z = stack.fstp_m32();
            let x = stack.fstp_m32();
            stack.fstp_st0();
            (matrix, [x, y, z], LocalMatrixEax::QuaternionMatrixStack)
        }
        (None, None) => {
            return Err(MshError::InvalidGeometry(
                "AniMesh.dll RVA 0x126b5: scratch required when neither phase is selected".into(),
            ));
        }
    };
    [words[3], words[7], words[11]] = position;
    Ok(LocalNodeMatrix { words, eax })
}

#[cfg(test)]
mod tests;
