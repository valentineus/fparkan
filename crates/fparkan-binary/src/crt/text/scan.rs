//! C-locale conversions used by the profile format.

use crate::crt::decimal::parse::{parse_ld12_1ecc9, DecimalOptions};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CrtScanError {
    EndOfInput,
    NoMatch,
}

/// A cursor over logical bytes of CRT input. For a C string, cut the slice
/// at its first NUL before passing it to the cursor.
pub struct CrtScanCursor<'a> {
    remaining: &'a [u8],
}

fn whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | 9..=13)
}

fn digit_end(bytes: &[u8], start: usize, limit: usize) -> usize {
    let mut position = start;
    while position < limit && bytes[position].is_ascii_digit() {
        position += 1;
    }
    position
}

impl<'a> CrtScanCursor<'a> {
    pub const fn new(remaining: &'a [u8]) -> Self {
        Self { remaining }
    }

    pub const fn remaining(&self) -> &'a [u8] {
        self.remaining
    }

    /// Read through the next newline, as the profile loader does after its
    /// formatted read, or consume the source at EOF.
    pub fn skip_through_line_end(&mut self) {
        let count = self
            .remaining
            .iter()
            .position(|&byte| byte == b'\n')
            .map_or(self.remaining.len(), |newline| newline + 1);
        self.remaining = &self.remaining[count..];
    }

    fn skip_whitespace(&mut self) {
        let count = self
            .remaining
            .iter()
            .position(|&byte| !whitespace(byte))
            .unwrap_or(self.remaining.len());
        self.remaining = &self.remaining[count..];
    }

    fn no_conversion(&self) -> CrtScanError {
        if self.remaining.is_empty() {
            CrtScanError::EndOfInput
        } else {
            CrtScanError::NoMatch
        }
    }

    /// World3D.dll RVA 0x1bc61, unbounded narrow %s conversion.
    pub fn scan_word_1bc61(&mut self) -> Result<&'a [u8], CrtScanError> {
        self.skip_whitespace();
        if self.remaining.is_empty() {
            return Err(CrtScanError::EndOfInput);
        }
        let count = self
            .remaining
            .iter()
            .position(|&byte| whitespace(byte))
            .unwrap_or(self.remaining.len());
        let (word, rest) = self.remaining.split_at(count);
        self.remaining = rest;
        Ok(word)
    }

    /// World3D.dll RVA 0x1bc61, unbounded %d conversion to a 32-bit word.
    pub fn scan_decimal_word_1bc61(&mut self) -> Result<u32, CrtScanError> {
        self.skip_whitespace();
        let negative = self.remaining.first() == Some(&b'-');
        if matches!(self.remaining.first(), Some(b'+' | b'-')) {
            self.remaining = &self.remaining[1..];
        }
        let count = digit_end(self.remaining, 0, self.remaining.len());
        if count == 0 {
            return Err(self.no_conversion());
        }
        let (digits, rest) = self.remaining.split_at(count);
        self.remaining = rest;
        let value = digits.iter().fold(0u32, |value, &byte| {
            value.wrapping_mul(10).wrapping_add(u32::from(byte - b'0'))
        });
        Ok(if negative {
            value.wrapping_neg()
        } else {
            value
        })
    }

    /// World3D.dll RVA 0x1bebf, the unbounded %f path inside 0x1bc61.
    /// The sign is outside the CRT's 349-byte limit. A partial exponent is
    /// consumed from the FILE even when 0x1ecc9 rolls that exponent back.
    pub fn scan_float_word_1bc61(&mut self) -> Result<u32, CrtScanError> {
        self.skip_whitespace();
        let source = self.remaining;
        let first_digit = usize::from(matches!(source.first(), Some(b'+' | b'-')));
        let limit = source.len().min(first_digit + 349);
        let mut end = digit_end(source, first_digit, limit);
        let mut digits = end - first_digit;
        if end < limit && source[end] == b'.' {
            end += 1;
            let fraction = end;
            end = digit_end(source, end, limit);
            digits += end - fraction;
        }
        if digits == 0 {
            self.remaining = &source[end..];
            return Err(self.no_conversion());
        }
        if end < limit && matches!(source[end], b'e' | b'E') {
            end += 1;
            if end < limit && matches!(source[end], b'+' | b'-') {
                end += 1;
            }
            end = digit_end(source, end, limit);
        }
        self.remaining = &source[end..];
        // __fassign uses 0x1d4f5 with four zero controls and stores IEEE32.
        Ok(parse_ld12_1ecc9(&source[..end], DecimalOptions::default())
            .value
            .to_ieee32()
            .0)
    }
}

#[cfg(test)]
mod tests;
