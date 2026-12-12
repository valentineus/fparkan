use crate::{fistp64, Real};

/// Wizard.dll RVA 0x1000. FISTP stores both halves at RVA 0xd090.
pub fn round_to_word(value: Real, scratch: &mut i64) -> u32 {
    *scratch = fistp64(value);
    *scratch as u32
}
