//! Control.dll CPT point and direction evaluation.

use std::ops::Range;

use crate::{
    ngi32::point::{transform_23fc0, transform_240a0},
    X87Stack,
};

/// The node and two binary32 triples from a CPT entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CameraPoint {
    pub node: u32,
    pub position: [u32; 3],
    pub direction: [u32; 3],
}

/// Optional byte offsets in the supplied memory.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PointOutputs {
    pub position: Option<u32>,
    pub direction: Option<u32>,
}

/// Arithmetic state shared with the mesh query.
pub struct PointArithmetic<'a> {
    pub stack: &'a mut X87Stack,
    pub mxcsr: &'a mut u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointError {
    NullMatrix,
    MemoryRange { offset: u32, size: u32 },
}

fn checked_range(memory: &[u8], offset: u32, size: u32) -> Result<Range<usize>, PointError> {
    let error = PointError::MemoryRange { offset, size };
    let end = offset.checked_add(size).ok_or(error)?;
    let range = offset as usize..end as usize;
    if range.end > memory.len() {
        return Err(error);
    }
    Ok(range)
}

fn store_triple(memory: &mut [u8], offset: u32, words: [u32; 3]) -> Result<(), PointError> {
    for (index, word) in words.into_iter().enumerate() {
        let at = offset
            .checked_add(index as u32 * 4)
            .ok_or(PointError::MemoryRange { offset, size: 12 })?;
        let range = checked_range(memory, at, 4)?;
        memory[range].copy_from_slice(&word.to_le_bytes());
    }
    Ok(())
}

/// Control.dll RVA 0x1b4f0 with an infallible mesh provider.
pub fn evaluate_point_1b4f0(
    point: CameraPoint,
    scale: [u32; 3],
    mode: u32,
    outputs: PointOutputs,
    memory: &mut [u8],
    arithmetic: PointArithmetic<'_>,
    mesh: impl FnOnce(u32, u32, &mut [u8], &mut X87Stack, &mut u32) -> Option<u32>,
) -> Result<(), PointError> {
    try_evaluate_point_1b4f0(
        point,
        scale,
        mode,
        outputs,
        memory,
        arithmetic,
        |node, selector, memory, stack, mxcsr| Ok(mesh(node, selector, memory, stack, mxcsr)),
    )
}

/// Control.dll RVA 0x1b4f0. A failed mesh refresh stops inside the call,
/// before the position store that precedes a null matrix read.
pub(in crate::control) fn try_evaluate_point_1b4f0<E: From<PointError>>(
    point: CameraPoint,
    scale: [u32; 3],
    mode: u32,
    outputs: PointOutputs,
    memory: &mut [u8],
    arithmetic: PointArithmetic<'_>,
    mesh: impl FnOnce(u32, u32, &mut [u8], &mut X87Stack, &mut u32) -> Result<Option<u32>, E>,
) -> Result<(), E> {
    let PointArithmetic { stack, mxcsr } = arithmetic;
    let mut position = [0; 3];
    let mut direction = [0; 3];
    for i in 0..3 {
        stack.fld_m32(scale[i]);
        stack.fmul_m32(point.position[i]);
        position[i] = stack.fstp_m32();
    }
    for i in 0..3 {
        stack.fld_m32(point.direction[i]);
        stack.fmul_m32(scale[i]);
        direction[i] = stack.fstp_m32();
    }

    if mode == 1 {
        if let Some(offset) = outputs.position {
            store_triple(memory, offset, position)?;
        }
        if let Some(offset) = outputs.direction {
            store_triple(memory, offset, direction)?;
        }
        return Ok(());
    }

    let matrix = mesh(point.node, mode, memory, stack, mxcsr)?;
    if let Some(offset) = outputs.position {
        store_triple(memory, offset, position)?;
        let matrix = matrix.ok_or(PointError::NullMatrix)?;
        checked_range(memory, matrix, 48)?;
        transform_23fc0(memory, matrix, offset, stack);
    }
    if let Some(offset) = outputs.direction {
        let matrix = matrix.ok_or(PointError::NullMatrix)?;
        // Copy the complete matrix after the position transform and before
        // writing the direction. The output can overlap the source matrix.
        let matrix_range = checked_range(memory, matrix, 64)?;
        let mut scratch = [0_u8; 76];
        scratch[..64].copy_from_slice(&memory[matrix_range]);
        store_triple(memory, offset, direction)?;
        let output_range = checked_range(memory, offset, 12)?;
        scratch[64..].copy_from_slice(&memory[output_range.clone()]);
        transform_240a0(&mut scratch, 0, 64, stack);
        memory[output_range].copy_from_slice(&scratch[64..]);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
