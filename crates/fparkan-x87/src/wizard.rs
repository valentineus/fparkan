use crate::{fistp64, Real};

/// Wizard.dll RVA 0x6130. ST(0) and status before the caller pops the result.
pub use crate::crt::exp2stack;

/// Wizard.dll RVA 0x9f50. __allmul, EDX:EAX.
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

/// Wizard.dll RVA 0x9f90. __allshl, EDX:EAX and the final ECX.
pub fn allshl(value: u64, ecx: u32) -> (u64, u32) {
    let count = ecx as u8;
    if count >= 64 {
        return (0, ecx);
    }
    if count >= 32 {
        let high = value as u32;
        let ecx = ecx & !0xe0;
        return (u64::from(high << (ecx as u8)) << 32, ecx);
    }
    // SHLD EDX,EAX,CL followed by SHL EAX,CL.
    (value << count, ecx)
}

/// Wizard.dll RVA 0x1000. FISTP stores both halves at RVA 0xd090.
pub fn round_to_word(value: Real, scratch: &mut i64) -> u32 {
    *scratch = fistp64(value);
    *scratch as u32
}
