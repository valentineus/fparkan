//! Control.dll +0x1fe20, the primary collision interface target store.

/// Write EDX to the borrowed word at collision object +0x28.
pub fn set_collision_target_1fe20(target_word: &mut u32, edx: u32) {
    *target_word = edx;
}
