use crate::{fdiv, fild32, fld32, fmul, fst32};

/// services.dll RVA 0x13e40. __allmul, EDX:EAX.
pub fn allmul(left: u64, right: u64) -> u64 {
    let a = left as u32;
    let b = right as u32;
    let ah = (left >> 32) as u32;
    let bh = (right >> 32) as u32;
    if ah | bh == 0 {
        return u64::from(a) * u64::from(b);
    }
    let cross = ah.wrapping_mul(b).wrapping_add(a.wrapping_mul(bh));
    let product = u64::from(a) * u64::from(b);
    let high = ((product >> 32) as u32).wrapping_add(cross);
    (u64::from(high) << 32) | u64::from(product as u32)
}

/// services.dll RVA 0x4610. The returned pointer aliases the input record.
pub fn set_dimensions(record: &mut [u32; 6], width: i32, height: i32, flags: u32) -> &mut [u32; 6] {
    let w = fild32(width);
    let h = fild32(height);
    record[0] = width as u32;
    let aspect = fdiv(w, h);
    record[1] = height as u32;
    record[2] = flags;
    record[3] = fst32(aspect).to_bits();
    record[4] = fst32(fmul(w, fld32(f32::from_bits(0x3acc_cccd)))).to_bits();
    record[5] = fst32(fmul(h, fld32(f32::from_bits(0x3b08_8889)))).to_bits();
    record
}
