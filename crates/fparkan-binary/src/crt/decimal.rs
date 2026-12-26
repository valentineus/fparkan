//! Integer arithmetic used by the CRT decimal conversion.

use super::ld12::Ld12;

pub mod parse;
mod powers;

const MASK80: u128 = (1u128 << 80) - 1;
const MASK96: u128 = (1u128 << 96) - 1;

fn parts(value: Ld12) -> (u128, u16) {
    let bytes = value.to_le_bytes();
    let mut significand = [0; 16];
    significand[..10].copy_from_slice(&bytes[..10]);
    (
        u128::from_le_bytes(significand),
        u16::from_le_bytes([bytes[10], bytes[11]]),
    )
}

fn from_parts(significand: u128, exponent: u16) -> Ld12 {
    debug_assert!(significand <= MASK80);
    let mut bytes = [0; 12];
    bytes[..10].copy_from_slice(&significand.to_le_bytes()[..10]);
    bytes[10..].copy_from_slice(&exponent.to_le_bytes());
    Ld12::from_le_bytes(bytes)
}

/// World3D.dll RVA 0x1ec02. Convert a positive unpacked decimal coefficient.
///
/// The input has 1 to 24 digits, the first is nonzero, and the last may be 10.
/// All preceding digits are in 0..=9. The CRT also accepts that final carry.
/// Returns `None` for inputs outside this domain.
pub fn coefficient_1ec02(digits: &[u8]) -> Option<Ld12> {
    if !(1..=24).contains(&digits.len())
        || digits[0] == 0
        || digits[digits.len() - 1] > 10
        || digits[..digits.len() - 1].iter().any(|&digit| digit > 9)
    {
        return None;
    }

    let mut integer = 0u128;
    for &digit in digits {
        integer = integer * 10 + u128::from(digit);
    }
    let bits = 128 - integer.leading_zeros();
    let significand = integer << (80 - bits);
    Some(from_parts(significand, (0x3fff + bits - 1) as u16))
}

/// World3D.dll RVA 0x1f7ee. Return the product of two raw CRT extended values.
pub fn multiply_1f7ee(left: Ld12, right: Ld12) -> Ld12 {
    let (a, ia) = parts(left);
    let (b, ib) = parts(right);
    let sign = (ia ^ ib) & 0x8000;
    let ea = i32::from(ia & 0x7fff);
    let eb = i32::from(ib & 0x7fff);
    let mut exponent = ea + eb;
    let infinity = from_parts(1 << 79, sign | 0x7fff);
    if ea == 0x7fff || eb == 0x7fff || exponent > 0xbffd {
        return infinity;
    }
    if exponent <= 0x3fbf || (ea == 0 && a == 0) || (eb == 0 && b == 0) {
        return from_parts(0, 0);
    }
    exponent += i32::from(ea == 0) + i32::from(eb == 0);

    // The CRT accumulates only the upper product diagonals in a 96-bit word.
    // Discarding lower diagonals can change the rounded result by multiple ulps.
    let mut high = 0u128;
    for i in 0..5 {
        for j in 0..5 {
            if i + j >= 4 {
                let x = (a >> (16 * i)) & 0xffff;
                let y = (b >> (16 * j)) & 0xffff;
                high = (high + ((x * y) << (16 * (i + j - 4)))) & MASK96;
            }
        }
    }
    exponent -= 0x3ffe;
    let normalization = if high == 0 {
        exponent.max(0) as u32
    } else {
        high.leading_zeros() - (128 - 96)
    };
    let left_shift = (exponent.max(0) as u32).min(normalization);
    if high != 0 {
        high <<= left_shift;
    }
    exponent -= left_shift as i32;
    if exponent <= 0 {
        let right_shift = (1 - exponent) as u32;
        let sticky = high & ((1u128 << right_shift) - 1) != 0;
        high = (high >> right_shift) | u128::from(sticky);
        exponent = 0;
    }

    let tail = high as u16;
    let mut mantissa = high >> 16;
    if tail > 0x8000 || (tail == 0x8000 && mantissa & 1 != 0) {
        mantissa += 1;
    }
    if mantissa > MASK80 {
        mantissa = 1 << 79;
        exponent += 1;
    }
    if exponent >= 0x7fff {
        infinity
    } else {
        from_parts(mantissa, sign | exponent as u16)
    }
}

/// World3D.dll RVA 0x1fa0e. Scale by a decimal power in -5200..=5200.
///
/// A zero mode discards the low significand word before a nonzero scale.
/// Returns `None` when the exponent is outside the supported range.
pub fn scale_1fa0e(mut value: Ld12, exponent: i32, mode: u32) -> Option<Ld12> {
    if !(-5200..=5200).contains(&exponent) {
        return None;
    }
    if exponent == 0 {
        return Some(value);
    }
    if mode == 0 {
        let (significand, sign_exponent) = parts(value);
        value = from_parts(significand & !0xffff, sign_exponent);
    }
    let negative = exponent < 0;
    let mut remaining = exponent.unsigned_abs();
    let mut group = 0;
    while remaining != 0 {
        let digit = remaining & 7;
        if digit != 0 {
            let index = usize::from(negative) * 29 + group * 7 + digit as usize - 1;
            value = multiply_1f7ee(value, powers::POWERS[index]);
        }
        group += 1;
        remaining >>= 3;
    }
    Some(value)
}

#[cfg(test)]
mod tests;
