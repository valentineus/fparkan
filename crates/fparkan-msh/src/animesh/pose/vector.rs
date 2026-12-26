//! AniMesh vector operations and the key rotation scale initializer.

use crate::MshError;
use fparkan_x87::X87Stack;

const CONTROL: u16 = 0x007f;

fn invalid(rva: u32) -> MshError {
    MshError::InvalidGeometry(format!("AniMesh.dll RVA {rva:#x}: invalid vector operand"))
}

fn unsupported_control(rva: u32, control: u16) -> MshError {
    MshError::InvalidGeometry(format!(
        "AniMesh.dll RVA {rva:#x}: x87 control word {control:#06x} is unavailable"
    ))
}

/// AniMesh.dll RVA 0x12c50/0x12c80, with the engine's 0x007f control word.
pub(super) fn vector_component_words(
    left: [u32; 3],
    right: [u32; 3],
    subtract: bool,
    stack: &mut X87Stack,
) -> [u32; 3] {
    // Both native functions load Z, Y, X before storing X, Y, Z.
    for i in (0..3).rev() {
        stack.fld_m32(left[i]);
        if subtract {
            stack.fsub_m32(right[i]);
        } else {
            stack.fadd_m32(right[i]);
        }
    }
    std::array::from_fn(|_| stack.fstp_m32())
}

fn vector_at(
    memory: &mut [u8],
    destination: usize,
    left: usize,
    right: usize,
    control: u16,
    stack: &mut X87Stack,
    subtract: bool,
    rva: u32,
) -> Result<usize, MshError> {
    if control != CONTROL {
        return Err(unsupported_control(rva, control));
    }
    if [destination, left, right]
        .iter()
        .any(|&at| at.checked_add(12).is_none_or(|end| end > memory.len()))
    {
        return Err(invalid(rva));
    }
    let read = |at: usize| {
        std::array::from_fn(|i| {
            u32::from_le_bytes(memory[at + i * 4..at + i * 4 + 4].try_into().unwrap())
        })
    };
    let result = vector_component_words(read(left), read(right), subtract, stack);
    for (i, word) in result.into_iter().enumerate() {
        memory[destination + i * 4..destination + i * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
    Ok(destination)
}

/// AniMesh.dll RVA 0x12c50. The returned offset identifies the EAX destination.
/// Byte offsets may overlap and need not be aligned.
///
/// # Errors
/// Returns an error for an out-of-range operand or an unsupported control word.
pub fn vector_add_12c50(
    memory: &mut [u8],
    destination: usize,
    left: usize,
    right: usize,
    control: u16,
    stack: &mut X87Stack,
) -> Result<usize, MshError> {
    vector_at(
        memory,
        destination,
        left,
        right,
        control,
        stack,
        false,
        0x12c50,
    )
}

/// AniMesh.dll RVA 0x12c80. The returned offset identifies the EAX destination.
/// Byte offsets may overlap and need not be aligned.
///
/// # Errors
/// Returns an error for an out-of-range operand or an unsupported control word.
pub fn vector_subtract_12c80(
    memory: &mut [u8],
    destination: usize,
    left: usize,
    right: usize,
    control: u16,
    stack: &mut X87Stack,
) -> Result<usize, MshError> {
    vector_at(
        memory,
        destination,
        left,
        right,
        control,
        stack,
        true,
        0x12c80,
    )
}

/// AniMesh.dll RVA 0x13030. Initialize +0x26c60 and preserve incoming EAX.
///
/// # Errors
/// Returns an error for a control word other than 0x007f, 0x027f or 0x037f.
pub fn initialize_key_scale_13030(
    scale: &mut u32,
    eax: u32,
    control: u16,
    stack: &mut X87Stack,
) -> Result<u32, MshError> {
    if !matches!(control, CONTROL | 0x027f | 0x037f) {
        return Err(unsupported_control(0x13030, control));
    }
    let mut control = control;
    *scale = stack.fdiv_binary32_with_control(&mut control, 0x3f80_0000, 0x46ff_fe00);
    Ok(eax)
}

#[cfg(test)]
mod tests;
