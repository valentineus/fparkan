//! Control.dll camera evaluation and publication.

use super::{
    camera_matrix_2376e,
    points::{try_evaluate_point_1b4f0, CameraPoint, PointArithmetic, PointError, PointOutputs},
};
use crate::control::{
    camera_motion::{
        camera_motion_offset_234c0, scale_vector_13a60, CameraMotion, CameraMotionError,
    },
    effect_basis::{
        companion::{cross_4350, matrix_42d0},
        effect_basis_3ef0,
        placement::length_squared_3650,
    },
};
use crate::X87Stack;

/// The receiver, binding table and mesh used by Control.dll RVA 0x234c0.
/// Binding and point selection represent reads of the current owner state.
pub trait CameraEvaluationHost {
    type MeshError;

    fn query_receiver(
        &mut self,
        iid: u32,
        motion: &mut CameraMotion,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
    );
    fn receiver_flags(
        &mut self,
        slot: u32,
        motion: &mut CameraMotion,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
    ) -> u32;
    /// Read the current owner clock after the receiver gate succeeds.
    fn clock(&mut self) -> u32;
    fn binding(&mut self) -> Option<u32>;
    fn point(&mut self, binding: u32, slot: u32) -> Option<(CameraPoint, [u32; 3])>;
    /// AniMesh+0x5320 can refresh the pose through +0x8b30, which uses
    /// the same Ngi32 length cell as the final camera normalization.
    fn mesh(
        &mut self,
        node: u32,
        mode: u32,
        motion: &mut CameraMotion,
        arithmetic: PointArithmetic<'_>,
        normalize_cell: &mut u32,
    ) -> Result<Option<[u32; 16]>, Self::MeshError>;
    fn camera_parameters(&mut self) -> (u32, [u32; 2]);
    fn publish(
        &mut self,
        selector: u32,
        matrix: &[u32; 16],
        motion: &mut CameraMotion,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraEvaluationError<E> {
    Motion(CameraMotionError),
    Point(PointError),
    Mesh(E),
    MissingBinding,
    MissingPoint { binding: u32, slot: u32 },
}

impl<E> From<PointError> for CameraEvaluationError<E> {
    fn from(error: PointError) -> Self {
        Self::Point(error)
    }
}

// Control.dll length bound at 0x2363f.
fn bounded_offset(stack: &mut X87Stack, mut offset: [u32; 3]) -> [u32; 3] {
    const ONE: u32 = 0x3f80_0000;
    length_squared_3650(stack, offset);
    stack.fsqrt();
    // FCOM keeps the length on the stack for the reciprocal.
    if stack.fcom_m32(ONE) & 0x4100 == 0 {
        stack.fdivr_m32(ONE);
        for value in &mut offset {
            stack.fld_m32(*value);
            stack.fmul_st0_st1();
            *value = stack.fstp_m32();
        }
    }
    stack.fstp_st0();
    offset
}

fn read_triple(memory: &[u8], offset: usize) -> [u32; 3] {
    std::array::from_fn(|i| {
        u32::from_le_bytes(
            memory[offset + i * 4..offset + i * 4 + 4]
                .try_into()
                .unwrap(),
        )
    })
}

fn selected_point<E>(
    host: &mut dyn CameraEvaluationHost<MeshError = E>,
    motion: &mut CameraMotion,
    binding: u32,
    slot: u32,
    outputs: PointOutputs,
    memory: &mut [u8; 88],
    arithmetic: PointArithmetic<'_>,
    normalize_cell: &mut u32,
) -> Result<(), CameraEvaluationError<E>> {
    let (point, scale) = host
        .point(binding, slot)
        .ok_or(CameraEvaluationError::MissingPoint { binding, slot })?;
    try_evaluate_point_1b4f0(
        point,
        scale,
        0,
        outputs,
        memory,
        arithmetic,
        |node, mode, memory, stack, mxcsr| {
            let Some(matrix) = host
                .mesh(
                    node,
                    mode,
                    motion,
                    PointArithmetic { stack, mxcsr },
                    normalize_cell,
                )
                .map_err(CameraEvaluationError::Mesh)?
            else {
                return Ok(None);
            };
            for (slot, word) in memory[..64].chunks_exact_mut(4).zip(matrix) {
                slot.copy_from_slice(&word.to_le_bytes());
            }
            Ok(Some(0))
        },
    )
}

/// Control.dll RVA 0x234c0. The host supplies live receiver and owner reads.
/// The shared Ngi32 length cell belongs to the caller and survives this call.
pub fn evaluate_camera_234c0<E>(
    motion: &mut CameraMotion,
    host: Option<&mut dyn CameraEvaluationHost<MeshError = E>>,
    arithmetic: PointArithmetic<'_>,
    normalize_cell: &mut u32,
) -> Result<(), CameraEvaluationError<E>> {
    let Some(host) = host else { return Ok(()) };
    let PointArithmetic { stack, mxcsr } = arithmetic;
    host.query_receiver(8, motion, stack, mxcsr);
    if host.receiver_flags(0x50, motion, stack, mxcsr) & 1 == 0 {
        return Ok(());
    }
    let clock = host.clock();
    camera_motion_offset_234c0(motion, stack, clock, true)
        .map_err(CameraEvaluationError::Motion)?;

    let binding = host
        .binding()
        .ok_or(CameraEvaluationError::MissingBinding)?;
    let mut memory = [0_u8; 88];
    selected_point(
        host,
        motion,
        binding,
        0,
        PointOutputs {
            position: Some(64),
            direction: Some(76),
        },
        &mut memory,
        PointArithmetic { stack, mxcsr },
        normalize_cell,
    )?;
    let position_a = read_triple(&memory, 64);
    let direction_a = read_triple(&memory, 76);
    selected_point(
        host,
        motion,
        binding,
        1,
        PointOutputs {
            position: None,
            direction: Some(76),
        },
        &mut memory,
        PointArithmetic { stack, mxcsr },
        normalize_cell,
    )?;
    let direction_b = read_triple(&memory, 76);

    let bounded = bounded_offset(stack, motion.offset);
    let delta = scale_vector_13a60(stack, bounded, 0x3ca3_d70a);
    let mut eye = [0; 3];
    stack.fld_m32(position_a[0]);
    stack.fadd_m32(delta[0]);
    eye[0] = stack.fstp_m32();
    for i in 1..3 {
        stack.fld_m32(delta[i]);
        stack.fadd_m32(position_a[i]);
        eye[i] = stack.fstp_m32();
    }

    let cross = cross_4350(stack, direction_a, direction_b);
    let mut normal = [0_u8; 12];
    for (slot, word) in normal.chunks_exact_mut(4).zip(cross) {
        slot.copy_from_slice(&word.to_le_bytes());
    }
    crate::ngi32::fast::normalize_length_1df50(&mut normal, 0, normalize_cell, mxcsr, stack);
    let cross = read_triple(&normal, 0);
    let basis = if stack.fcomp_m32(0) & 0x4100 != 0 {
        effect_basis_3ef0(stack, direction_b, eye, mxcsr)
    } else {
        let other = cross_4350(stack, direction_b, cross);
        matrix_42d0(direction_b, cross, other, eye, [0, 0, 0, 0x3f80_0000])
    };
    let (mode, phase) = host.camera_parameters();
    if let Some(matrix) = camera_matrix_2376e(mode, basis, phase, stack, mxcsr) {
        host.publish(0, &matrix, motion, stack, mxcsr);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
