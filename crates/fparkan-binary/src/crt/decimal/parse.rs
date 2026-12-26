//! The CRT's C-locale decimal scanner and extended-value conversion.

use super::{coefficient_1ec02, from_parts, parts, scale_1fa0e, Ld12};

/// The four native controls of World3D.dll RVA 0x1ecc9.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DecimalOptions {
    /// A nonzero value preserves the low significand word during scaling.
    pub scale_mode: u32,
    /// Applied when the input has no accepted explicit exponent.
    pub default_exponent: i32,
    /// Fractional places implied when the input has no decimal point.
    pub implicit_fraction: i32,
    /// A nonzero value permits a sign to introduce an exponent.
    pub implicit_exponent: u32,
}

/// The native return value from the decimal scanner.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum DecimalStatus {
    /// Conversion completed.
    Success = 0,
    /// The effective decimal exponent is below the supported range.
    Underflow = 1,
    /// The effective decimal exponent is above the supported range.
    Overflow = 2,
    /// No decimal number was recognized.
    NoConversion = 4,
}

/// The full native result and the end-pointer offset into the input.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DecimalParse {
    /// Raw twelve-byte CRT extended representation.
    pub value: Ld12,
    /// Byte offset of the native end pointer.
    pub consumed: usize,
    /// Native return status.
    pub status: DecimalStatus,
}

/// World3D.dll RVA 0x1ecc9, using the game's C-locale decimal point.
///
/// A zero byte terminates the input. The end of the slice also acts as a
/// terminator. The returned offset follows the CRT's sign and point handling.
pub fn parse_ld12_1ecc9(input: &[u8], options: DecimalOptions) -> DecimalParse {
    let end = input
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(input.len());
    let input = &input[..end];
    let mut pos = 0;
    while matches!(input.get(pos), Some(b' ' | b'\t' | b'\r' | b'\n')) {
        pos += 1;
    }
    let first = pos;
    let started = matches!(input.get(pos), Some(b'+' | b'-' | b'.'));
    let sign = if input.get(pos) == Some(&b'-') {
        0x8000
    } else {
        0
    };
    if matches!(input.get(pos), Some(b'+' | b'-')) {
        pos += 1;
    }

    let mut digits = [0u8; 25];
    let mut count = 0;
    let mut exponent = 0i32;
    let mut dot = false;
    let mut valid = false;
    while let Some(&byte) = input.get(pos) {
        if byte == b'.' && !dot {
            dot = true;
        } else if byte.is_ascii_digit() {
            let digit = byte - b'0';
            valid = true;
            if count == digits.len() {
                if !dot {
                    exponent = exponent.wrapping_add(1);
                }
            } else {
                if digit != 0 || count != 0 {
                    digits[count] = digit;
                    count += 1;
                }
                if dot {
                    exponent = exponent.wrapping_sub(1);
                }
            }
        } else {
            break;
        }
        pos += 1;
    }
    if !valid {
        return DecimalParse {
            value: from_parts(0, sign),
            consumed: if started { 0 } else { first },
            status: DecimalStatus::NoConversion,
        };
    }

    let mut had_exponent = false;
    if let Some(&marker) = input.get(pos) {
        let letter = matches!(marker, b'e' | b'E' | b'd' | b'D');
        if letter || (options.implicit_exponent != 0 && matches!(marker, b'+' | b'-')) {
            let mut trial = pos + usize::from(letter);
            let negative = input.get(trial) == Some(&b'-');
            if matches!(input.get(trial), Some(b'+' | b'-')) {
                trial += 1;
            }
            let first_digit = trial;
            let mut explicit = 0i32;
            while let Some(&byte) = input.get(trial) {
                if !byte.is_ascii_digit() {
                    break;
                }
                explicit = (explicit * 10 + i32::from(byte - b'0')).min(5201);
                trial += 1;
            }
            if trial != first_digit {
                exponent = exponent.wrapping_add(if negative { -explicit } else { explicit });
                pos = trial;
                had_exponent = true;
            }
        }
    }

    if count == digits.len() {
        count -= 1;
        if digits[count - 1] >= 5 {
            digits[count - 1] += 1;
        }
        exponent = exponent.wrapping_add(1);
    }
    while count != 0 && digits[count - 1] == 0 {
        count -= 1;
        exponent = exponent.wrapping_add(1);
    }
    if count == 0 {
        return DecimalParse {
            value: from_parts(0, sign),
            consumed: pos,
            status: DecimalStatus::Success,
        };
    }
    if !had_exponent {
        exponent = exponent.wrapping_add(options.default_exponent);
    }
    if !dot {
        exponent = exponent.wrapping_sub(options.implicit_fraction);
    }
    let (value, status) = if exponent > 5200 {
        (from_parts(1 << 79, sign | 0x7fff), DecimalStatus::Overflow)
    } else if exponent < -5200 {
        (from_parts(0, sign), DecimalStatus::Underflow)
    } else {
        // The scanner leaves 1..=24 digits and permits a final carry of ten.
        let coefficient = coefficient_1ec02(&digits[..count]).expect("valid scanner coefficient");
        let scaled = scale_1fa0e(coefficient, exponent, options.scale_mode)
            .expect("checked decimal exponent");
        let (significand, exponent) = parts(scaled);
        (
            from_parts(significand, exponent | sign),
            DecimalStatus::Success,
        )
    };
    DecimalParse {
        value,
        consumed: pos,
        status,
    }
}

#[cfg(test)]
mod tests;
