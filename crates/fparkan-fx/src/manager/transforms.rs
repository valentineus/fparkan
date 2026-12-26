//! Effect.dll instance lookup and transform publication.

use fparkan_x87::{animesh::matrix_inverse::MatrixInverseError, ngi32::driver::Heap, X87Stack};

/// The first inaccessible byte of a native memory operand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransformError {
    Read {
        rva: u32,
        address: u32,
    },
    Write {
        rva: u32,
        address: u32,
    },
    /// A virtual call has no callable target.
    Call {
        rva: u32,
        address: u32,
    },
    /// The native matrix factorization could not address its pivot scratch.
    Inverse {
        rva: u32,
        cause: MatrixInverseError,
    },
}

impl std::fmt::Display for TransformError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            Self::Read { rva, address } => {
                write!(f, "Effect.dll RVA {rva:#x}: read at {address:#x}")
            }
            Self::Write { rva, address } => {
                write!(f, "Effect.dll RVA {rva:#x}: write at {address:#x}")
            }
            Self::Call { rva, address } => {
                write!(f, "Effect.dll RVA {rva:#x}: call at {address:#x}")
            }
            Self::Inverse { rva, cause } => write!(f, "Effect.dll RVA {rva:#x}: {cause}"),
        }
    }
}

impl std::error::Error for TransformError {}

/// Live arithmetic state shared with Effect's synchronous virtual calls.
pub struct EffectArithmetic<'a> {
    pub stack: &'a mut X87Stack,
    pub mxcsr: &'a mut u32,
    pub cell: &'a mut u32,
}

pub(super) fn read_word(heap: &Heap, address: u32, rva: u32) -> Result<u32, TransformError> {
    let mut bytes = [0; 4];
    for (i, byte) in bytes.iter_mut().enumerate() {
        let at = address
            .checked_add(i as u32)
            .ok_or(TransformError::Read { rva, address: 0 })?;
        if at == 0 || !heap.mapped(at) {
            return Err(TransformError::Read { rva, address: at });
        }
        *byte = heap.byte(at, rva);
    }
    Ok(u32::from_le_bytes(bytes))
}

pub(super) fn write_word(
    heap: &mut Heap,
    address: u32,
    value: u32,
    rva: u32,
) -> Result<(), TransformError> {
    heap.try_store_u32(address, value)
        .map_err(|address| TransformError::Write { rva, address })
}

// A faulting FSTP has not popped the register or published its status.
pub(super) fn store_stack(
    heap: &mut Heap,
    stack: &mut X87Stack,
    address: u32,
    rva: u32,
) -> Result<(), TransformError> {
    let mut next = *stack;
    let value = next.fstp_m32();
    write_word(heap, address, value, rva)?;
    *stack = next;
    Ok(())
}

/// Effect.dll RVA 0x6390. Return the first instance with the requested ID.
pub fn find_instance_6390(heap: &Heap, manager: u32, id: u32) -> Result<u32, TransformError> {
    let count = read_word(heap, manager.wrapping_add(0x4c), 0x6390)?;
    if count == 0 {
        return Ok(0);
    }
    let slots = read_word(heap, manager.wrapping_add(0x48), 0x639c)?;
    let mut ordinal = 0u32;
    while ordinal < count {
        let slot = slots.wrapping_add(ordinal.wrapping_mul(4));
        let instance = read_word(heap, slot, 0x63a5)?;
        if read_word(heap, instance.wrapping_add(0x10), 0x63a7)? == id {
            return read_word(heap, slot, 0x63bc);
        }
        ordinal = ordinal.wrapping_add(1);
    }
    Ok(0)
}

/// Effect.dll RVA 0x47d0. Update the effective scale and rebuild the transform.
pub fn set_instance_scale_47d0(
    heap: &mut Heap,
    stack: &mut X87Stack,
    manager: u32,
    id: u32,
    scale: u32,
) -> Result<u32, TransformError> {
    let instance = find_instance_6390(heap, manager, id)?;
    if instance == 0 {
        return Ok(0);
    }
    let descriptor = read_word(heap, instance.wrapping_add(4), 0x47e5)?;
    stack.fld_m32(read_word(heap, scale, 0x47ef)?);
    stack.fmul_m32(read_word(heap, descriptor.wrapping_add(0x30), 0x47f1)?);
    let x = stack.fstp_m32();
    stack.fld_m32(read_word(heap, descriptor.wrapping_add(0x34), 0x47f7)?);
    stack.fmul_m32(read_word(heap, scale.wrapping_add(4), 0x47fa)?);
    let y = stack.fstp_m32();
    stack.fld_m32(read_word(heap, descriptor.wrapping_add(0x38), 0x4801)?);
    stack.fmul_m32(read_word(heap, scale.wrapping_add(8), 0x4804)?);
    write_word(heap, instance.wrapping_add(0x38), x, 0x480e)?;
    // The third product is still on ST(0) until the first scale write.
    let z = stack.fstp_m32();
    write_word(heap, instance.wrapping_add(0x3c), y, 0x4819)?;
    write_word(heap, instance.wrapping_add(0x40), z, 0x4820)?;
    rebuild_instance_transform_7c90(heap, stack, instance)
}

/// Effect.dll RVA 0x7c90. Copy the matrix, publish position and scale columns.
/// The return value is the address of the instance's matrix at +0xe4.
pub fn rebuild_instance_transform_7c90(
    heap: &mut Heap,
    stack: &mut X87Stack,
    instance: u32,
) -> Result<u32, TransformError> {
    let matrix = instance.wrapping_add(0xe4);
    // REP MOVSD copies in increasing address order.
    for i in 0..16u32 {
        let value = read_word(heap, instance.wrapping_add(0x50 + i * 4), 0x7ca4)?;
        write_word(heap, matrix.wrapping_add(i * 4), value, 0x7ca4)?;
    }
    for (src, dst, read_rva, write_rva) in [
        (0x44, 0x0c, 0x7ca6, 0x7caa),
        (0x48, 0x1c, 0x7cad, 0x7cb0),
        (0x4c, 0x2c, 0x7cb3, 0x7cb6),
    ] {
        let value = read_word(heap, instance.wrapping_add(src), read_rva)?;
        write_word(heap, matrix.wrapping_add(dst), value, write_rva)?;
    }
    for (dst, fld, fmul, fstp) in [
        (0, 0x7cba, 0x7cbc, 0x7cbf),
        (0x10, 0x7cc1, 0x7cc4, 0x7cc7),
        (0x20, 0x7cca, 0x7ccd, 0x7cd0),
    ] {
        let destination = matrix.wrapping_add(dst);
        stack.fld_m32(read_word(heap, destination, fld)?);
        stack.fmul_m32(read_word(heap, instance.wrapping_add(0x38), fmul)?);
        store_stack(heap, stack, destination, fstp)?;
    }
    for (scale, dst, fld, fmul, fstp) in [
        (0x3c, 0x04, 0x7cd3, 0x7cd6, 0x7cd9),
        (0x3c, 0x14, 0x7cdc, 0x7cdf, 0x7ce2),
        (0x3c, 0x24, 0x7ce5, 0x7ce8, 0x7ceb),
        (0x40, 0x08, 0x7cee, 0x7cf1, 0x7cf4),
        (0x40, 0x18, 0x7cf7, 0x7cfa, 0x7cfd),
        (0x40, 0x28, 0x7d00, 0x7d03, 0x7d06),
    ] {
        stack.fld_m32(read_word(heap, instance.wrapping_add(scale), fld)?);
        let destination = matrix.wrapping_add(dst);
        stack.fmul_m32(read_word(heap, destination, fmul)?);
        store_stack(heap, stack, destination, fstp)?;
    }
    Ok(matrix)
}

#[cfg(test)]
mod tests;

mod matrix;
pub use matrix::{
    find_instance_ordinal_63d0, set_instance_matrix_4930, MatrixQuery, MatrixQueryHost,
};
mod position;
pub use position::{set_instance_position_4830, PositionPointTransform};
