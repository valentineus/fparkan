//! Single SSE instructions over raw lane bits with an explicit MXCSR.

/// Four lanes, lane 0 first, raw IEEE bits.
pub type Xmm = [u32; 4];

// Every exception must stay masked: the original never unmasks one.
pub(crate) fn masked(mxcsr: u32) {
    assert_eq!(
        mxcsr & 0x1f80,
        0x1f80,
        "MXCSR {mxcsr:#x} unmasks an exception"
    );
}

// `a` is the destination operand. With two NaN operands it is the one
// that survives, so callers keep the original operand order.
macro_rules! binary {
    ($($(#[$doc:meta])* $name:ident => $op:literal;)+) => {$(
        $(#[$doc])*
        pub fn $name(a: Xmm, b: Xmm, mxcsr: &mut u32) -> Xmm {
            masked(*mxcsr);
            let mut out = a;
            x87!(
                "ldmxcsr dword ptr [{csr}]",
                "movups xmm0, [{a}]",
                "movups xmm1, [{b}]",
                $op,
                "movups [{a}], xmm0",
                "stmxcsr dword ptr [{csr}]";
                a = in(reg) out.as_mut_ptr(), b = in(reg) b.as_ptr(), csr = in(reg) mxcsr
            );
            out
        }
    )+};
}

binary! {
    /// MULPS a, b
    mulps => "mulps xmm0, xmm1";
    /// ADDPS a, b
    addps => "addps xmm0, xmm1";
    /// SUBPS a, b
    subps => "subps xmm0, xmm1";
    /// MULSS a, b; lanes 1..3 of `a` are kept.
    mulss => "mulss xmm0, xmm1";
    /// ADDSS a, b
    addss => "addss xmm0, xmm1";
    /// SUBSS a, b
    subss => "subss xmm0, xmm1";
    /// MAXSS a, b
    maxss => "maxss xmm0, xmm1";
    /// RSQRTSS a, b: lane 0 = rsqrt(b0), lanes 1..3 from `a`.
    rsqrtss => "rsqrtss xmm0, xmm1";
    /// CMPNEQPS a, b
    cmpneqps => "cmpneqps xmm0, xmm1";
}

/// RCPPS xmm, b
pub fn rcpps(b: Xmm, mxcsr: &mut u32) -> Xmm {
    masked(*mxcsr);
    let mut out = [0; 4];
    x87!(
        "ldmxcsr dword ptr [{csr}]",
        "movups xmm1, [{b}]",
        "rcpps xmm0, xmm1",
        "movups [{out}], xmm0",
        "stmxcsr dword ptr [{csr}]";
        out = in(reg) out.as_mut_ptr(), b = in(reg) b.as_ptr(), csr = in(reg) mxcsr
    );
    out
}

/// SHUFPS a, b, imm
pub fn shufps(a: Xmm, b: Xmm, imm: u8) -> Xmm {
    let lane = |shift: u8| usize::from((imm >> shift) & 3);
    [a[lane(0)], a[lane(2)], b[lane(4)], b[lane(6)]]
}

/// UNPCKLPS a, b
pub fn unpcklps(a: Xmm, b: Xmm) -> Xmm {
    [a[0], b[0], a[1], b[1]]
}

/// UNPCKHPS a, b
pub fn unpckhps(a: Xmm, b: Xmm) -> Xmm {
    [a[2], b[2], a[3], b[3]]
}

/// MOVMSKPS r32, a
pub fn movmskps(a: Xmm) -> u32 {
    a.iter()
        .enumerate()
        .fold(0, |mask, (i, lane)| mask | (lane >> 31) << i)
}

/// MOVSS xmm, m32
pub fn movss_load(v: u32) -> Xmm {
    [v, 0, 0, 0]
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: u32 = 0x3f80_0000;
    const TWO: u32 = 0x4000_0000;
    const THREE: u32 = 0x4040_0000;
    const QNAN_A: u32 = 0x7fc0_1234;
    const QNAN_B: u32 = 0xffc0_5678;
    const SNAN: u32 = 0x7f80_0111;

    #[test]
    fn packed_arithmetic() {
        let mut csr = 0x1f80;
        assert_eq!(
            mulps([TWO; 4], [THREE, ONE, 0, 0x8000_0000], &mut csr),
            [0x40c0_0000, TWO, 0, 0x8000_0000]
        );
        assert_eq!(addps([ONE; 4], [ONE; 4], &mut csr), [TWO; 4]);
        assert_eq!(subps([THREE; 4], [ONE; 4], &mut csr), [TWO; 4]);
        assert_eq!(csr, 0x1f80);
    }

    #[test]
    fn destination_nan_survives() {
        let mut csr = 0x1f80;
        assert_eq!(addps([QNAN_A; 4], [QNAN_B; 4], &mut csr), [QNAN_A; 4]);
        assert_eq!(addps([QNAN_B; 4], [QNAN_A; 4], &mut csr), [QNAN_B; 4]);
        assert_eq!(csr, 0x1f80);
        // A signaling NaN is quieted and raises IE.
        assert_eq!(mulps([SNAN; 4], [QNAN_B; 4], &mut csr), [0x7fc0_0111; 4]);
        assert_eq!(csr, 0x1f81);
    }

    #[test]
    fn flush_to_zero_and_precision() {
        let mut csr = 0x9f80;
        // 2^-100 * 2^-30 is denormal: flushed to +0 with UE and PE.
        let r = mulps([0x0d80_0000; 4], [0x3080_0000; 4], &mut csr);
        assert_eq!(r, [0; 4]);
        assert_eq!(csr, 0x9fb0);
        let mut csr = 0x1f80;
        addss([ONE, 7, 8, 9], [0x3080_0000, 1, 2, 3], &mut csr);
        assert_eq!(csr, 0x1fa0);
    }

    #[test]
    fn scalar_ops_keep_upper_lanes() {
        let mut csr = 0x1f80;
        assert_eq!(
            mulss([TWO, 5, 6, 7], [THREE, 1, 2, 3], &mut csr),
            [0x40c0_0000, 5, 6, 7]
        );
        assert_eq!(
            subss([THREE, 5, 6, 7], [ONE, 1, 2, 3], &mut csr),
            [TWO, 5, 6, 7]
        );
        // MAXSS returns the second operand for NaN and for equal zeros.
        assert_eq!(maxss([QNAN_A, 5, 6, 7], [ONE; 4], &mut csr)[0], ONE);
        assert_eq!(maxss([ONE, 5, 6, 7], [QNAN_B; 4], &mut csr)[0], QNAN_B);
        assert_eq!(
            maxss([0, 5, 6, 7], [0x8000_0000; 4], &mut csr)[0],
            0x8000_0000
        );
        assert_eq!(maxss([TWO, 5, 6, 7], [ONE; 4], &mut csr), [TWO, 5, 6, 7]);
        // MAXSS with a QNaN operand raises IE.
        assert_eq!(csr, 0x1f81);
    }

    #[test]
    fn reciprocal_estimates() {
        let mut csr = 0x1f80;
        let r = rsqrtss([9, 8, 7, 6], [0x4080_0000, 0, 0, 0], &mut csr);
        assert_eq!(&r[1..], &[8, 7, 6]);
        assert!((f32::from_bits(r[0]) - 0.5).abs() < 0.5 / 2048.0);
        let r = rcpps([0x4080_0000, TWO, ONE, 0], &mut csr);
        assert!((f32::from_bits(r[0]) - 0.25).abs() < 0.25 / 2048.0);
        assert!((f32::from_bits(r[1]) - 0.5).abs() < 0.5 / 2048.0);
        assert!((f32::from_bits(r[2]) - 1.0).abs() < 1.0 / 2048.0);
        assert_eq!(r[3], 0x7f80_0000);
        assert_eq!(csr, 0x1f80);
    }

    #[test]
    fn compare_not_equal() {
        let mut csr = 0x1f80;
        let r = cmpneqps(
            [ONE, QNAN_A, 0, 0x8000_0000],
            [ONE, QNAN_A, 0x8000_0000, TWO],
            &mut csr,
        );
        assert_eq!(r, [0, !0, 0, !0]);
        assert_eq!(movmskps(r), 0b1010);
        // Only a signaling NaN raises IE for the unordered predicate.
        assert_eq!(csr, 0x1f80);
        cmpneqps([SNAN; 4], [ONE; 4], &mut csr);
        assert_eq!(csr, 0x1f81);
    }

    #[test]
    fn lane_moves() {
        let a = [10, 11, 12, 13];
        let b = [20, 21, 22, 23];
        assert_eq!(shufps(a, b, 0x4e), [12, 13, 20, 21]);
        assert_eq!(shufps(a, b, 0x79), [11, 12, 23, 21]);
        assert_eq!(shufps(a, b, 0xef), [13, 13, 22, 23]);
        assert_eq!(unpcklps(a, b), [10, 20, 11, 21]);
        assert_eq!(unpckhps(a, b), [12, 22, 13, 23]);
        assert_eq!(movmskps([0x8000_0000, 0, !0, 1]), 0b0101);
        assert_eq!(movss_load(7), [7, 0, 0, 0]);
    }
}
