//! World3D's 12-byte CRT floating-point representation and IEEE conversion.

/// Ten little-endian significand bytes followed by the sign and biased exponent.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(transparent)]
pub struct Ld12([u8; 12]);

/// EAX returned by the CRT conversion.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum Ld12Status {
    Success = 0,
    Overflow = 1,
    Underflow = 2,
}

const MASK96: u128 = (1u128 << 96) - 1;

// The CRT omits the bit immediately below the guard from its sticky test.
fn round96(value: u128, precision: u32) -> (u128, i32) {
    let step = 1u128 << (96 - precision);
    let increment = value & (step >> 1) != 0 && value & ((step >> 2) - 1) != 0;
    let rounded = (value & !(step - 1)) + if increment { step } else { 0 };
    (rounded & MASK96, (rounded >> 96) as i32)
}

impl Ld12 {
    /// Preserve the complete native representation, including unnormal values.
    pub const fn from_le_bytes(bytes: [u8; 12]) -> Self {
        Self(bytes)
    }

    /// Return the original native bytes.
    pub const fn to_le_bytes(self) -> [u8; 12] {
        self.0
    }

    fn encode(self, precision: u32, exponent_bits: u32) -> (u64, Ld12Status) {
        let mut significand = [0u8; 16];
        significand[..10].copy_from_slice(&self.0[..10]);
        let significand = u128::from_le_bytes(significand);
        let sign_exponent = u16::from_le_bytes([self.0[10], self.0[11]]);
        let sign = u64::from(sign_exponent >> 15) << (precision + exponent_bits - 1);
        let biased = i32::from(sign_exponent & 0x7fff);
        if biased == 0 {
            return (
                sign,
                if significand == 0 {
                    Ld12Status::Success
                } else {
                    Ld12Status::Underflow
                },
            );
        }

        let original = significand << 16;
        let (rounded, carry) = round96(original, precision);
        let exponent = biased - 0x3fff + carry;
        let bias = (1i32 << (exponent_bits - 1)) - 1;
        if exponent < -bias - precision as i32 {
            return (sign, Ld12Status::Underflow);
        }
        if exponent <= -bias {
            // The second rounding starts with the original significand. Its
            // carry is discarded, while the first carry remains in exponent.
            let shifted = original >> (-bias - exponent) as u32;
            let (denormal, _) = round96(shifted, precision);
            return (
                sign | (denormal >> (97 - precision)) as u64,
                Ld12Status::Underflow,
            );
        }
        if exponent > bias {
            let infinity = ((1u64 << exponent_bits) - 1) << (precision - 1);
            return (sign | infinity, Ld12Status::Overflow);
        }

        let fraction_mask = (1u64 << (precision - 1)) - 1;
        let fraction = (rounded >> (96 - precision)) as u64 & fraction_mask;
        let exponent = ((exponent + bias) as u64) << (precision - 1);
        (sign | exponent | fraction, Ld12Status::Success)
    }

    /// World3D.dll RVA 0x1d4b2. Return IEEE binary32 bits and native status.
    pub fn to_ieee32(self) -> (u32, Ld12Status) {
        let (bits, status) = self.encode(24, 8);
        (bits as u32, status)
    }

    /// World3D.dll RVA 0x1d49c. Return IEEE binary64 bits and native status.
    pub fn to_ieee64(self) -> (u64, Ld12Status) {
        self.encode(53, 11)
    }
}

#[cfg(test)]
mod tests;
