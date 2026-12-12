use crate::{fistp64, Real};

/// Behavior.dll RVA 0x1000. Preserve the whole scratch QWORD at RVA 0x5d0e0.
pub fn round_to_word(value: Real, scratch: &mut i64) -> u32 {
    *scratch = fistp64(value);
    *scratch as u32
}
