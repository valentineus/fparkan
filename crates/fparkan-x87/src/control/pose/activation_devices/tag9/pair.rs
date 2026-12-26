//! Control.dll tag 9 effect name setter.

use super::Tag9EffectAttachment;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag9NameError {
    Unterminated,
    TooLong,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Tag9PairError<E> {
    Input {
        index: usize,
        rva: u32,
        reason: Tag9NameError,
    },
    Refresh(E),
}

fn name_prefix<E>(name: &[u8], index: usize) -> Result<&[u8], Tag9PairError<E>> {
    let scan_rva = [0x25618, 0x25647][index];
    let copy_rva = [0x2562b, 0x2565a][index];
    let Some(end) = name.iter().position(|&byte| byte == 0) else {
        return Err(Tag9PairError::Input {
            index,
            rva: scan_rva,
            reason: Tag9NameError::Unterminated,
        });
    };
    if end >= 32 {
        return Err(Tag9PairError::Input {
            index,
            rva: copy_rva,
            reason: Tag9NameError::TooLong,
        });
    }
    Ok(&name[..=end])
}

// Control.dll 0x3a670 uses the C locale's ASCII case folding.
fn equal_name(stored: &[u8; 32], prefix: &[u8]) -> bool {
    stored
        .iter()
        .zip(prefix)
        .all(|(a, b)| a.eq_ignore_ascii_case(b))
}

/// Control.dll RVA 0x25600. Both input strings include their NUL terminator.
/// Bytes past each terminator in the stored fields remain untouched.
///
/// # Errors
/// Rejects strings that cannot fit the native 32-byte locals and propagates
/// refresh errors after copying the names, before setting the flag.
pub fn set_tag9_effect_pair_25600<M, E>(
    device: &mut Tag9EffectAttachment<M>,
    flags: &mut u32,
    first: &[u8],
    second: &[u8],
    refresh: impl FnOnce(&mut Tag9EffectAttachment<M>) -> Result<(), E>,
) -> Result<(), Tag9PairError<E>> {
    let first = name_prefix(first, 0)?;
    let second = name_prefix(second, 1)?;
    if equal_name(&device.names[0], first) && equal_name(&device.names[1], second) {
        return Ok(());
    }
    device.names[0][..first.len()].copy_from_slice(first);
    device.names[1][..second.len()].copy_from_slice(second);
    refresh(device).map_err(Tag9PairError::Refresh)?;
    *flags |= 0x0040_0000;
    Ok(())
}

#[cfg(test)]
mod tests;
