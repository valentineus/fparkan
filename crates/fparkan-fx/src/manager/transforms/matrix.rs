//! Effect's instance matrix setter and its synchronous matrix queries.

use super::{
    read_word, rebuild_instance_transform_7c90, write_word, EffectArithmetic, TransformError,
};
use fparkan_x87::{
    animesh::matrix_inverse::{inverse_4x4, MatrixInverseError},
    ngi32::compose::compose,
    ngi32::driver::Heap,
    X87Stack,
};

/// A call through the mesh or scene's current virtual table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatrixQuery {
    Node {
        mesh: u32,
        method: u32,
        node: u32,
        selector: u32,
    },
    Scene {
        scene: u32,
        method: u32,
        selector: u32,
    },
}

/// The provider writes its output pointer and returns it to the setter.
/// The pointed-to matrix remains in `heap` and may alias the input or instance.
pub trait MatrixQueryHost {
    fn matrix(
        &mut self,
        query: MatrixQuery,
        heap: &mut Heap,
        arithmetic: &mut EffectArithmetic<'_>,
    ) -> Result<u32, TransformError>;
}

/// Effect.dll RVA 0x63d0. Return the first matching ordinal, or `u32::MAX`.
pub fn find_instance_ordinal_63d0(
    heap: &Heap,
    manager: u32,
    id: u32,
) -> Result<u32, TransformError> {
    let count = read_word(heap, manager.wrapping_add(0x4c), 0x63d0)?;
    if count == 0 {
        return Ok(u32::MAX);
    }
    let mut slot = read_word(heap, manager.wrapping_add(0x48), 0x63db)?;
    let mut ordinal = 0u32;
    while ordinal < count {
        let instance = read_word(heap, slot, 0x63e2)?;
        if read_word(heap, instance.wrapping_add(0x10), 0x63e4)? == id {
            return Ok(ordinal);
        }
        ordinal = ordinal.wrapping_add(1);
        slot = slot.wrapping_add(4);
    }
    Ok(u32::MAX)
}

pub(super) fn virtual_method(
    heap: &Heap,
    receiver: u32,
    table_rva: u32,
    slot: u32,
    rva: u32,
) -> Result<u32, TransformError> {
    let table = read_word(heap, receiver, table_rva)?;
    let method = read_word(heap, table.wrapping_add(slot), rva)?;
    if method == 0 {
        return Err(TransformError::Call {
            rva,
            address: method,
        });
    }
    Ok(method)
}

pub(super) fn read_matrix(
    heap: &Heap,
    address: u32,
    rva: u32,
) -> Result<[u32; 16], TransformError> {
    let mut words = [0; 16];
    for (i, word) in words.iter_mut().enumerate() {
        *word = read_word(heap, address.wrapping_add(i as u32 * 4), rva)?;
    }
    Ok(words)
}

fn write_matrix(
    heap: &mut Heap,
    address: u32,
    words: &[u32; 16],
    rva: u32,
) -> Result<(), TransformError> {
    for (i, &word) in words.iter().enumerate() {
        write_word(heap, address.wrapping_add(i as u32 * 4), word, rva)?;
    }
    Ok(())
}

// The native stack workspace places the destination at +0x38 and inverse
// at +0xf8. The input retains its low address bits for Ngi32's dispatch.
fn relative_matrix(
    inverse: &[u32; 16],
    input: &[u32; 16],
    input_address: u32,
    mxcsr: &mut u32,
) -> [u32; 16] {
    let mut memory = [0u8; 0x200];
    let right = 0x180 + (input_address & 15);
    for (offset, words) in [(0xf8, inverse), (right as usize, input)] {
        for (dst, word) in memory[offset..offset + 64].chunks_exact_mut(4).zip(words) {
            dst.copy_from_slice(&word.to_le_bytes());
        }
    }
    compose(&mut memory, 0x38, 0xf8, right, mxcsr);
    std::array::from_fn(|i| {
        let at = 0x38 + i * 4;
        u32::from_le_bytes(memory[at..at + 4].try_into().unwrap())
    })
}

// Publish the translation after the first 0x7c90. The Z load precedes the
// X store, and the Z conversion precedes the Y and Z stores.
fn publish_position(
    heap: &mut Heap,
    stack: &mut X87Stack,
    instance: u32,
    translation: [u32; 3],
) -> Result<(), TransformError> {
    stack.fld_m32(translation[0]);
    let x = stack.fstp_m32();
    stack.fld_m32(translation[1]);
    let y = stack.fstp_m32();
    stack.fld_m32(translation[2]);
    write_word(heap, instance.wrapping_add(0x44), x, 0x4a7c)?;
    let z = stack.fstp_m32();
    write_word(heap, instance.wrapping_add(0x48), y, 0x4a86)?;
    write_word(heap, instance.wrapping_add(0x4c), z, 0x4a89)
}

/// Effect.dll RVA 0x4930. Set an instance's matrix in the requested frame.
/// The input is an address in `heap`. A missing ID never reads it.
///
/// # Errors
/// Returns the first inaccessible operand, missing virtual method, inverse
/// failure or provider error. Earlier writes and arithmetic effects remain.
pub fn set_instance_matrix_4930(
    heap: &mut Heap,
    manager: u32,
    id: u32,
    selector: u32,
    input: u32,
    arithmetic: &mut EffectArithmetic<'_>,
    host: &mut impl MatrixQueryHost,
) -> Result<u32, TransformError> {
    let ordinal = find_instance_ordinal_63d0(heap, manager, id)?;
    if ordinal == u32::MAX {
        return Ok(u32::MAX);
    }
    let instances = read_word(heap, manager.wrapping_add(0x48), 0x4956)?;
    let anchors = read_word(heap, manager.wrapping_add(0x58), 0x4959)?;
    let instance = read_word(
        heap,
        instances.wrapping_add(ordinal.wrapping_mul(4)),
        0x495c,
    )?;
    let anchor_slot = anchors.wrapping_add(ordinal.wrapping_mul(4));
    let anchor = read_word(heap, anchor_slot, 0x495f)?;
    if anchor == u32::MAX {
        for i in 0..16u32 {
            let word = read_word(heap, input.wrapping_add(i * 4), 0x4ab1)?;
            write_word(heap, instance.wrapping_add(0x50 + i * 4), word, 0x4ab1)?;
        }
        rebuild_instance_transform_7c90(heap, arithmetic.stack, instance)?;
        let x = read_word(heap, input.wrapping_add(0x0c), 0x4aba)?;
        arithmetic.stack.fld_m32(x);
        let x = arithmetic.stack.fstp_m32();
        let y = read_word(heap, input.wrapping_add(0x1c), 0x4ac1)?;
        arithmetic.stack.fld_m32(y);
        let y = arithmetic.stack.fstp_m32();
        let z = read_word(heap, input.wrapping_add(0x2c), 0x4acf)?;
        arithmetic.stack.fld_m32(z);
        write_word(heap, instance.wrapping_add(0x44), x, 0x4ad6)?;
        let z = arithmetic.stack.fstp_m32();
        write_word(heap, instance.wrapping_add(0x48), y, 0x4ae0)?;
        write_word(heap, instance.wrapping_add(0x4c), z, 0x4ae3)?;
    } else {
        let mesh = read_word(heap, manager.wrapping_add(0x1c), 0x496e)?;
        let query = if mesh != 0 {
            let node = read_word(heap, anchor_slot, 0x4975)?;
            let method = virtual_method(heap, mesh, 0x4977, 0x10, 0x4988)?;
            MatrixQuery::Node {
                mesh,
                method,
                node,
                selector,
            }
        } else {
            let scene = read_word(heap, manager.wrapping_add(0x0c), 0x498d)?;
            let method = virtual_method(heap, scene, 0x499b, 0x20, 0x49a0)?;
            MatrixQuery::Scene {
                scene,
                method,
                selector,
            }
        };
        let source = host.matrix(query, heap, arithmetic)?;
        let source = read_matrix(heap, source, 0x49b4)?;
        let inverse = inverse_4x4(source, arithmetic.stack).map_err(|cause| {
            let rva = match cause {
                MatrixInverseError::UnselectedPivot { .. } => 0x527a,
                MatrixInverseError::InvalidPivot { .. } => 0x5091,
            };
            TransformError::Inverse { rva, cause }
        })?;
        let right = read_matrix(heap, input, 0x4a45)?;
        let local = relative_matrix(&inverse, &right, input, arithmetic.mxcsr);
        write_matrix(heap, instance.wrapping_add(0x50), &local, 0x4a54)?;
        rebuild_instance_transform_7c90(heap, arithmetic.stack, instance)?;
        publish_position(
            heap,
            arithmetic.stack,
            instance,
            [local[3], local[7], local[11]],
        )?;
    }
    rebuild_instance_transform_7c90(heap, arithmetic.stack, instance)
}

#[cfg(test)]
mod tests;
