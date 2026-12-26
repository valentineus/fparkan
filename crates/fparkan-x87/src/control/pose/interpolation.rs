//! Controlled owner pose interpolation and scene-pivot correction.

use crate::{
    control::camera_motion::{add_vectors_15f80, scale_vector_13a60},
    ngi32::{
        fast::{matrix_product_1c540, quaternion_matrix_17d70, quaternion_slerp_15d80},
        point::transform_240a0,
    },
    X87Stack,
};

/// Fields used by Control.dll RVA 0x15a50. Matrix and quaternion components
/// retain their binary32 representation. Only `published` is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PoseInterpolationState {
    pub flags: u32,           // owner +0x104
    pub old_pivot: [u32; 3],  // owner +0x168
    pub new_pivot: [u32; 3],  // owner +0x184
    pub relative: [u32; 4],   // owner +0x20c
    pub previous: [u32; 4],   // owner +0x234
    pub current: [u32; 4],    // owner +0x244
    pub prior: [u32; 16],     // owner +0x264
    pub base: [u32; 16],      // owner +0x2a4
    pub published: [u32; 16], // owner +0x2e4
}

// The Ngi32 entry points operate on byte offsets. Use separate, 16-byte
// aligned slots for each native stack object and the owner matrices.
const Q0: u32 = 0;
const Q1: u32 = 16;
const Q_RESULT: u32 = 32;
const ROTATION: u32 = 48;
const BASE: u32 = 112;
const COMPOSED: u32 = 176;
const OUTPUT: u32 = 240;
const BLEND: u32 = 304;
const PIVOT: u32 = 320;

fn put<const N: usize>(memory: &mut [u8], at: u32, words: [u32; N]) {
    for (slot, word) in memory[at as usize..at as usize + N * 4]
        .chunks_exact_mut(4)
        .zip(words)
    {
        slot.copy_from_slice(&word.to_le_bytes());
    }
}

fn get<const N: usize>(memory: &[u8], at: u32) -> [u32; N] {
    std::array::from_fn(|i| {
        let start = at as usize + i * 4;
        u32::from_le_bytes(memory[start..start + 4].try_into().unwrap())
    })
}

fn interpolate_rotation(
    memory: &mut [u8],
    from: [u32; 4],
    to: [u32; 4],
    alpha: u32,
    cell: &mut u32,
    mxcsr: &mut u32,
    stack: &mut X87Stack,
) {
    put(memory, Q0, from);
    put(memory, Q1, to);
    quaternion_slerp_15d80(memory, Q0, Q1, Q_RESULT, alpha, cell, mxcsr, stack);
    quaternion_matrix_17d70(memory, Q_RESULT, ROTATION, stack);
}

/// Control.dll RVA 0x15a50. The scene callback supplies a pivot only on the
/// branch where bit 0x10000 is clear. It sees the live arithmetic state.
pub fn interpolate_owner_pose_15a50<E>(
    state: &mut PoseInterpolationState,
    alpha: u32,
    weight: u32,
    stack: &mut X87Stack,
    mxcsr: &mut u32,
    cell: &mut u32,
    query_pivot: impl FnOnce(&mut [u32; 3], &mut X87Stack, &mut u32, &mut u32) -> Result<(), E>,
) -> Result<(), E> {
    let mut memory = [0_u8; 336];
    interpolate_rotation(
        &mut memory,
        [0x3f80_0000, 0, 0, 0],
        state.relative,
        alpha,
        cell,
        mxcsr,
        stack,
    );
    put(&mut memory, BASE, state.base);
    matrix_product_1c540(&mut memory, COMPOSED, BASE, ROTATION, mxcsr, stack);

    let shift = if state.flags & 0x1_0000 != 0 {
        // X remains live while Y and Z differences are stored to binary32.
        stack.fld_m32(state.prior[3]);
        stack.fsub_m32(state.base[3]);
        let mut tail = [0; 2];
        for (component, index) in tail.iter_mut().zip([7, 11]) {
            stack.fld_m32(state.prior[index]);
            stack.fsub_m32(state.base[index]);
            *component = stack.fstp_m32();
        }
        stack.fmul_m32(alpha);
        let mut shift = [stack.fstp_m32(), 0, 0];
        for (component, difference) in shift[1..].iter_mut().zip(tail) {
            stack.fld_m32(difference);
            stack.fmul_m32(alpha);
            *component = stack.fstp_m32();
        }
        shift
    } else {
        let mut pivot = [0; 3];
        query_pivot(&mut pivot, stack, mxcsr, cell)?;

        // Keep 1-weight live across the Z, Y and X products.
        stack.fld_m32(0x3f80_0000);
        stack.fsub_m32(weight);
        let mut old_scaled = [0; 3];
        for i in [2, 1] {
            stack.fld_st(0);
            stack.fmul_m32(state.old_pivot[i]);
            old_scaled[i] = stack.fstp_m32();
        }
        stack.fmul_m32(state.old_pivot[0]);
        old_scaled[0] = stack.fstp_m32();
        let new_scaled = scale_vector_13a60(stack, state.new_pivot, weight);
        let blend = add_vectors_15f80(stack, new_scaled, old_scaled);

        put(&mut memory, BLEND, blend);
        put(&mut memory, PIVOT, pivot);
        transform_240a0(&mut memory, COMPOSED, BLEND, stack);
        transform_240a0(&mut memory, COMPOSED, PIVOT, stack);
        let blend = get::<3>(&memory, BLEND);
        let pivot = get::<3>(&memory, PIVOT);
        std::array::from_fn(|i| {
            stack.fld_m32(pivot[i]);
            stack.fsub_m32(blend[i]);
            stack.fstp_m32()
        })
    };

    // X loads the matrix first. Y and Z load the shift first.
    let mut composed = get::<16>(&memory, COMPOSED);
    for (i, index) in [3, 7, 11].into_iter().enumerate() {
        let (first, second) = if i == 0 {
            (composed[index], shift[i])
        } else {
            (shift[i], composed[index])
        };
        stack.fld_m32(first);
        stack.fadd_m32(second);
        composed[index] = stack.fstp_m32();
    }
    put(&mut memory, COMPOSED, composed);
    interpolate_rotation(
        &mut memory,
        state.previous,
        state.current,
        alpha,
        cell,
        mxcsr,
        stack,
    );
    matrix_product_1c540(&mut memory, OUTPUT, COMPOSED, ROTATION, mxcsr, stack);
    state.published = get(&memory, OUTPUT);
    Ok(())
}

#[cfg(test)]
mod tests;
