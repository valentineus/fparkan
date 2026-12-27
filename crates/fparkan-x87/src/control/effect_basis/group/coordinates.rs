use super::{EffectArithmetic, EffectRow};

/// Virtual methods of the owner called by effect types 12 and 13.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectCoordinateSlot {
    Slot0c,
    Slot10,
}

// Control.dll RVA 0x2800, type 12 and 13 coordinate conversion.
pub(super) fn effect_coordinates_2800(row: &EffectRow, fp: &mut EffectArithmetic<'_>) -> [u32; 3] {
    std::array::from_fn(|i| {
        fp.stack.fild_m32(row[4 + i] as i32);
        fp.stack.fmul_m32(0x3a83_126f);
        fp.stack.fstp_m32()
    })
}
