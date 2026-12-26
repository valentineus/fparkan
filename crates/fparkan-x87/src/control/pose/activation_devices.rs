//! Scene-kind latch used by Control.dll pose activation devices.

pub mod tag9;

/// Control.dll RVA 0x22b00. Query the scene through its slot +0x2c.
/// Only kind 3 sets the byte at device +0x94. Other kinds leave it untouched.
///
/// # Errors
/// A failed scene query leaves the latch unchanged.
pub fn latch_scene_kind_22b00<E>(
    flag: &mut u8,
    kind: impl FnOnce() -> Result<u32, E>,
) -> Result<(), E> {
    if kind()? == 3 {
        *flag = 1;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
