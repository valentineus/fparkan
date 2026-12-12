use crate::{fild64, fst32};

/// ai.dll RVA 0x5c70. Zero-extend each DWORD before signed FILD m64.
pub fn store_coordinates(record: &mut [u32; 3], x: u32, y: u32) {
    let x = fild64(i64::from(x));
    record[1] = fst32(x).to_bits();
    record[2] = fst32(fild64(i64::from(y))).to_bits();
}
