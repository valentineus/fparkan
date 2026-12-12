use crate::{fld32, fsin, fst32};

/// iron3d.dll RVA 0x41270. Constant at RVA 0xe5db8, destination at 0x10918c.
pub fn init_sine(destination: &mut f32) {
    *destination = fst32(fsin(fld32(f32::from_bits(0x3f06_0a92))));
}
