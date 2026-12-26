use super::Ld12;

const UNIT: u128 = 1 << 119;

// Bounds for a normalized 120-bit significand. The two bounds enclose the
// exact power after every multiplication or division by ten.
const fn times_ten(lo: u128, hi: u128, exponent: i32) -> (u128, u128, i32) {
    let a = 5 * lo;
    let b = 5 * hi;
    let shift = (128 - a.leading_zeros()) - 120;
    (
        a >> shift,
        (b + (1 << shift) - 1) >> shift,
        exponent + shift as i32 + 1,
    )
}

const fn divided_by_ten(lo: u128, hi: u128, exponent: i32) -> (u128, u128, i32) {
    let shift = if lo << 2 >= 5 * UNIT { 2 } else { 3 };
    (
        (lo << shift) / 5,
        ((hi << shift) + 4) / 5,
        exponent - shift - 1,
    )
}

const fn nearest_80(value: u128) -> u128 {
    let q = value >> 40;
    let r = value & ((1 << 40) - 1);
    q + (r > 1 << 39 || (r == 1 << 39 && q & 1 != 0)) as u128
}

const fn factor(significand: u128, exponent: i32) -> Ld12 {
    assert!(significand >= 1 << 79 && significand < 1 << 80);
    let bytes = significand.to_le_bytes();
    let biased = (0x3fff + exponent) as u16;
    let mut out = [0; 12];
    let mut i = 0;
    while i < 10 {
        out[i] = bytes[i];
        i += 1;
    }
    let e = biased.to_le_bytes();
    out[10] = e[0];
    out[11] = e[1];
    Ld12::from_le_bytes(out)
}

// Eighty-bit rounded powers 10^(±d*8^r), d=1..7, up to 4096.
// Both interval endpoints must round identically for each generated value.
const fn build_powers() -> [Ld12; 58] {
    let mut result = [Ld12::from_le_bytes([0; 12]); 58];
    let mut sign = 0;
    while sign < 2 {
        let mut lo = UNIT;
        let mut hi = UNIT;
        let mut exponent = 0;
        let mut power = 0;
        let mut group = 0;
        while group < 5 {
            let mut digit = 1;
            while digit <= 7 {
                let target = digit << (3 * group);
                if target <= 4096 {
                    while power < target {
                        let next = if sign == 0 {
                            times_ten(lo, hi, exponent)
                        } else {
                            divided_by_ten(lo, hi, exponent)
                        };
                        lo = next.0;
                        hi = next.1;
                        exponent = next.2;
                        power += 1;
                        assert!(UNIT <= lo && lo <= hi && hi < 2 * UNIT);
                    }
                    let rounded = nearest_80(lo);
                    assert!(rounded == nearest_80(hi));
                    result[sign * 29 + group * 7 + digit - 1] = factor(rounded, exponent);
                }
                digit += 1;
            }
            group += 1;
        }
        sign += 1;
    }
    result
}

pub(super) static POWERS: [Ld12; 58] = build_powers();
