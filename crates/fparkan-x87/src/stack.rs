//! One x87 or MMX instruction per call on an `X87Stack` image.
//!
//! MMn aliases physical x87 register n. Every MMX instruction except EMMS
//! sets TOP to 0 and tags all registers valid, so the image carries it.

use crate::sse::{masked, Xmm};
use crate::{Real, X87Stack};

// Register numbers are encoded in the instruction, so each index selects
// a literal asm string. `$ops` is a parenthesized operand list.
macro_rules! by_index {
    (@arm $stack:ident; $($text:literal),+; ($($ops:tt)*)) => {
        x87!(@stack $stack; $($text),+; $($ops)*)
    };
    ($stack:ident, $index:expr, $what:literal, $ops:tt; $($n:pat => [$($text:literal),+]),+ $(,)?) => {
        match $index {
            $($n => by_index!(@arm $stack; $($text),+; $ops),)+
            other => panic!("{}: register index {:?} outside 0..=7", $what, other),
        }
    };
}

impl X87Stack {
    /// FILD m32int
    pub fn fild_m32(&mut self, value: i32) {
        x87!(@stack self; "fild dword ptr [{v}]"; v = in(reg) &raw const value);
    }

    /// FILD m64int
    pub fn fild_m64(&mut self, value: i64) {
        x87!(@stack self; "fild qword ptr [{v}]"; v = in(reg) &raw const value);
    }

    /// FDIV ST(0), ST(1)
    pub fn fdiv_st0_st1(&mut self) {
        x87!(@stack self; "fdiv st(0), st(1)";);
    }

    /// FDIV ST(0), ST(1) with the caller's control word.
    pub(crate) fn fdiv_st0_st1_cw(&mut self, control: &mut u16) {
        x87!(@stack self, control; "fdiv st(0), st(1)";);
    }

    /// FPTAN
    pub fn fptan(&mut self) {
        x87!(@stack self; "fptan";);
    }

    /// FPATAN
    pub fn fpatan(&mut self) {
        x87!(@stack self; "fpatan";);
    }

    /// FSQRT
    pub fn fsqrt(&mut self) {
        x87!(@stack self; "fsqrt";);
    }

    /// FLD m32real
    pub fn fld_m32(&mut self, bits: u32) {
        x87!(@stack self; "fld dword ptr [{v}]"; v = in(reg) &raw const bits);
    }

    /// FLD m64real
    pub fn fld_m64(&mut self, bits: u64) {
        x87!(@stack self; "fld qword ptr [{v}]"; v = in(reg) &raw const bits);
    }

    /// FLD m80real
    pub fn fld_m80(&mut self, value: Real) {
        x87!(@stack self; "fld tbyte ptr [{v}]"; v = in(reg) value.as_ptr());
    }

    /// FLD ST(i)
    pub fn fld_st(&mut self, i: u8) {
        by_index! { self, i, "FLD ST(i)", ();
            0 => ["fld st(0)"], 1 => ["fld st(1)"],
            2 => ["fld st(2)"], 3 => ["fld st(3)"],
            4 => ["fld st(4)"], 5 => ["fld st(5)"],
            6 => ["fld st(6)"], 7 => ["fld st(7)"],
        }
    }

    /// FADD ST(0), m32real
    pub fn fadd_m32(&mut self, bits: u32) {
        x87!(@stack self; "fadd dword ptr [{v}]"; v = in(reg) &raw const bits);
    }

    /// FIADD ST(0), m32int
    pub fn fiadd_m32(&mut self, value: i32) {
        x87!(@stack self; "fiadd dword ptr [{v}]"; v = in(reg) &raw const value);
    }

    /// FSUB ST(0), m32real
    pub fn fsub_m32(&mut self, bits: u32) {
        x87!(@stack self; "fsub dword ptr [{v}]"; v = in(reg) &raw const bits);
    }

    /// FSUBR ST(0), m32real
    pub fn fsubr_m32(&mut self, bits: u32) {
        x87!(@stack self; "fsubr dword ptr [{v}]"; v = in(reg) &raw const bits);
    }

    /// FMUL ST(0), m32real
    pub fn fmul_m32(&mut self, bits: u32) {
        x87!(@stack self; "fmul dword ptr [{v}]"; v = in(reg) &raw const bits);
    }

    /// FMUL ST(0), m32real with the caller's control word.
    pub(crate) fn fmul_m32_cw(&mut self, bits: u32, control: &mut u16) {
        x87!(@stack self, control; "fmul dword ptr [{v}]"; v = in(reg) &raw const bits);
    }

    /// FMUL ST(0), m64real
    pub fn fmul_m64(&mut self, bits: u64) {
        x87!(@stack self; "fmul qword ptr [{v}]"; v = in(reg) &raw const bits);
    }

    /// FCOS
    pub fn fcos(&mut self) {
        x87!(@stack self; "fcos";);
    }

    /// FSIN. An out-of-range argument sets C2 and leaves ST(0) in place.
    pub(crate) fn fsin(&mut self) {
        x87!(@stack self; "fsin";);
    }

    /// FSINCOS. An out-of-range argument sets C2 and leaves ST(0) in place.
    pub fn fsincos(&mut self) {
        x87!(@stack self; "fsincos";);
    }

    /// FCHS
    pub fn fchs(&mut self) {
        x87!(@stack self; "fchs";);
    }

    /// FABS
    pub fn fabs(&mut self) {
        x87!(@stack self; "fabs";);
    }

    /// FMUL ST(0), ST(1)
    pub fn fmul_st0_st1(&mut self) {
        x87!(@stack self; "fmul st(0), st(1)";);
    }

    /// FMUL ST(0), ST(2)
    pub fn fmul_st0_st2(&mut self) {
        x87!(@stack self; "fmul st(0), st(2)";);
    }

    /// FMUL ST(0), ST(3)
    pub fn fmul_st0_st3(&mut self) {
        x87!(@stack self; "fmul st(0), st(3)";);
    }

    /// FMUL ST(0), ST(4)
    pub fn fmul_st0_st4(&mut self) {
        x87!(@stack self; "fmul st(0), st(4)";);
    }

    /// FMUL ST(0), ST(5)
    pub(crate) fn fmul_st0_st5(&mut self) {
        x87!(@stack self; "fmul st(0), st(5)";);
    }

    /// FADDP ST(1), ST(0)
    pub fn faddp_st1(&mut self) {
        x87!(@stack self; "faddp st(1), st(0)";);
    }

    /// FADDP ST(2), ST(0)
    pub(crate) fn faddp_st2(&mut self) {
        x87!(@stack self; "faddp st(2), st(0)";);
    }

    /// FADDP ST(3), ST(0)
    pub fn faddp_st3(&mut self) {
        x87!(@stack self; "faddp st(3), st(0)";);
    }

    /// FSUBP ST(1), ST(0)
    pub fn fsubp_st1(&mut self) {
        x87!(@stack self; "fsubp st(1), st(0)";);
    }

    /// FDIVP ST(1), ST(0)
    pub fn fdivp_st1(&mut self) {
        x87!(@stack self; "fdivp st(1), st(0)";);
    }

    /// FDIVRP ST(1), ST(0)
    pub(crate) fn fdivrp_st1(&mut self) {
        x87!(@stack self; "fdivrp st(1), st(0)";);
    }

    /// FDIV ST(0), m32real
    pub fn fdiv_m32(&mut self, bits: u32) {
        x87!(@stack self; "fdiv dword ptr [{v}]"; v = in(reg) &raw const bits);
    }

    /// FLD m32real, FDIV m32real, FSTP m32real under the supplied control word.
    /// All x87 exceptions must be masked.
    pub fn fdiv_binary32_with_control(
        &mut self,
        control: &mut u16,
        numerator: u32,
        denominator: u32,
    ) -> u32 {
        let mut result = 0_u32;
        x87!(@stack self, control;
            "fld dword ptr [{numerator}]",
            "fdiv dword ptr [{denominator}]",
            "fstp dword ptr [{result}]";
            numerator = in(reg) &raw const numerator,
            denominator = in(reg) &raw const denominator,
            result = in(reg) &raw mut result
        );
        result
    }

    /// FIDIV ST(0), m32int
    pub fn fidiv_m32(&mut self, value: i32) {
        x87!(@stack self; "fidiv dword ptr [{v}]"; v = in(reg) &raw const value);
    }

    /// FDIVR ST(0), m32real
    pub fn fdivr_m32(&mut self, bits: u32) {
        x87!(@stack self; "fdivr dword ptr [{v}]"; v = in(reg) &raw const bits);
    }

    /// FADD ST(0), ST(i)
    pub fn fadd_st0_st(&mut self, i: u8) {
        by_index! { self, i, "FADD ST(0), ST(i)", ();
            0 => ["fadd st(0), st(0)"], 1 => ["fadd st(0), st(1)"],
            2 => ["fadd st(0), st(2)"], 3 => ["fadd st(0), st(3)"],
            4 => ["fadd st(0), st(4)"], 5 => ["fadd st(0), st(5)"],
            6 => ["fadd st(0), st(6)"], 7 => ["fadd st(0), st(7)"],
        }
    }

    /// FSUB ST(0), ST(i)
    pub fn fsub_st0_st(&mut self, i: u8) {
        by_index! { self, i, "FSUB ST(0), ST(i)", ();
            0 => ["fsub st(0), st(0)"], 1 => ["fsub st(0), st(1)"],
            2 => ["fsub st(0), st(2)"], 3 => ["fsub st(0), st(3)"],
            4 => ["fsub st(0), st(4)"], 5 => ["fsub st(0), st(5)"],
            6 => ["fsub st(0), st(6)"], 7 => ["fsub st(0), st(7)"],
        }
    }

    /// FMULP ST(i), ST(0)
    pub fn fmulp_st(&mut self, i: u8) {
        by_index! { self, i, "FMULP ST(i), ST(0)", ();
            0 => ["fmulp st(0), st(0)"], 1 => ["fmulp st(1), st(0)"],
            2 => ["fmulp st(2), st(0)"], 3 => ["fmulp st(3), st(0)"],
            4 => ["fmulp st(4), st(0)"], 5 => ["fmulp st(5), st(0)"],
            6 => ["fmulp st(6), st(0)"], 7 => ["fmulp st(7), st(0)"],
        }
    }

    /// FXCH ST(i)
    pub fn fxch(&mut self, i: u8) {
        by_index! { self, i, "FXCH ST(i)", ();
            0 => ["fxch st(0)"], 1 => ["fxch st(1)"],
            2 => ["fxch st(2)"], 3 => ["fxch st(3)"],
            4 => ["fxch st(4)"], 5 => ["fxch st(5)"],
            6 => ["fxch st(6)"], 7 => ["fxch st(7)"],
        }
    }

    /// FSTP m32real
    pub fn fstp_m32(&mut self) -> u32 {
        let mut bits = 0_u32;
        x87!(@stack self; "fstp dword ptr [{v}]"; v = in(reg) &raw mut bits);
        bits
    }

    /// FSTP m64real
    pub fn fstp_m64(&mut self) -> u64 {
        let mut bits = 0_u64;
        x87!(@stack self; "fstp qword ptr [{v}]"; v = in(reg) &raw mut bits);
        bits
    }

    /// FISTP m32int
    pub fn fistp_m32(&mut self) -> i32 {
        let mut value = 0_i32;
        x87!(@stack self; "fistp dword ptr [{v}]"; v = in(reg) &raw mut value);
        value
    }

    /// FISTP m64int
    pub fn fistp_m64(&mut self) -> i64 {
        let mut value = 0_i64;
        x87!(@stack self; "fistp qword ptr [{v}]"; v = in(reg) &raw mut value);
        value
    }

    /// FSTP ST(0)
    pub fn fstp_st0(&mut self) {
        x87!(@stack self; "fstp st(0)";);
    }

    /// FSTP ST(3)
    pub fn fstp_st3(&mut self) {
        x87!(@stack self; "fstp st(3)";);
    }

    /// FST m32real (no pop)
    pub fn fst_m32(&mut self) -> u32 {
        let mut bits = 0_u32;
        x87!(@stack self; "fst dword ptr [{v}]"; v = in(reg) &raw mut bits);
        bits
    }

    /// FCOMP m32real. Returns the status word as FNSTSW reads it next.
    pub fn fcomp_m32(&mut self, bits: u32) -> u16 {
        x87!(@stack self; "fcomp dword ptr [{v}]"; v = in(reg) &raw const bits);
        self.status
    }

    /// FCOMP ST(1). Returns the status word after removing ST(0).
    pub fn fcomp_st1(&mut self) -> u16 {
        x87!(@stack self; "fcomp st(1)";);
        self.status
    }

    /// FCOM ST(2). Returns the status word without popping the stack.
    pub fn fcom_st2(&mut self) -> u16 {
        x87!(@stack self; "fcom st(2)";);
        self.status
    }

    /// FCOMPP. Returns the status word after removing both operands.
    pub fn fcompp(&mut self) -> u16 {
        x87!(@stack self; "fcompp";);
        self.status
    }

    /// FCOM m32real. Returns the status word as FNSTSW reads it next.
    pub fn fcom_m32(&mut self, bits: u32) -> u16 {
        x87!(@stack self; "fcom dword ptr [{v}]"; v = in(reg) &raw const bits);
        self.status
    }

    /// FCOM m64real. Returns the status word as FNSTSW reads it next.
    pub fn fcom_m64(&mut self, bits: u64) -> u16 {
        x87!(@stack self; "fcom qword ptr [{v}]"; v = in(reg) &raw const bits);
        self.status
    }

    /// CVTPS2PI MMn, xmm with the given MXCSR (lanes 0 and 1 of `x`).
    pub fn cvtps2pi(&mut self, mm: u8, x: Xmm, mxcsr: &mut u32) {
        masked(*mxcsr);
        by_index! { self, mm, "CVTPS2PI MMn, xmm", (x = in(reg) x.as_ptr(), csr = in(reg) mxcsr);
            0 => ["ldmxcsr dword ptr [{csr}]", "movups xmm0, [{x}]",
                "cvtps2pi mm0, xmm0", "stmxcsr dword ptr [{csr}]"],
            1 => ["ldmxcsr dword ptr [{csr}]", "movups xmm0, [{x}]",
                "cvtps2pi mm1, xmm0", "stmxcsr dword ptr [{csr}]"],
            2 => ["ldmxcsr dword ptr [{csr}]", "movups xmm0, [{x}]",
                "cvtps2pi mm2, xmm0", "stmxcsr dword ptr [{csr}]"],
            3 => ["ldmxcsr dword ptr [{csr}]", "movups xmm0, [{x}]",
                "cvtps2pi mm3, xmm0", "stmxcsr dword ptr [{csr}]"],
            4 => ["ldmxcsr dword ptr [{csr}]", "movups xmm0, [{x}]",
                "cvtps2pi mm4, xmm0", "stmxcsr dword ptr [{csr}]"],
            5 => ["ldmxcsr dword ptr [{csr}]", "movups xmm0, [{x}]",
                "cvtps2pi mm5, xmm0", "stmxcsr dword ptr [{csr}]"],
            6 => ["ldmxcsr dword ptr [{csr}]", "movups xmm0, [{x}]",
                "cvtps2pi mm6, xmm0", "stmxcsr dword ptr [{csr}]"],
            7 => ["ldmxcsr dword ptr [{csr}]", "movups xmm0, [{x}]",
                "cvtps2pi mm7, xmm0", "stmxcsr dword ptr [{csr}]"],
        }
    }

    /// PACKSSDW MMd, MMs
    pub fn packssdw(&mut self, dst: u8, src: u8) {
        by_index! { self, (dst, src), "PACKSSDW MMd, MMs", ();
            (0, 0) => ["packssdw mm0, mm0"], (0, 1) => ["packssdw mm0, mm1"],
            (0, 2) => ["packssdw mm0, mm2"], (0, 3) => ["packssdw mm0, mm3"],
            (0, 4) => ["packssdw mm0, mm4"], (0, 5) => ["packssdw mm0, mm5"],
            (0, 6) => ["packssdw mm0, mm6"], (0, 7) => ["packssdw mm0, mm7"],
            (1, 0) => ["packssdw mm1, mm0"], (1, 1) => ["packssdw mm1, mm1"],
            (1, 2) => ["packssdw mm1, mm2"], (1, 3) => ["packssdw mm1, mm3"],
            (1, 4) => ["packssdw mm1, mm4"], (1, 5) => ["packssdw mm1, mm5"],
            (1, 6) => ["packssdw mm1, mm6"], (1, 7) => ["packssdw mm1, mm7"],
            (2, 0) => ["packssdw mm2, mm0"], (2, 1) => ["packssdw mm2, mm1"],
            (2, 2) => ["packssdw mm2, mm2"], (2, 3) => ["packssdw mm2, mm3"],
            (2, 4) => ["packssdw mm2, mm4"], (2, 5) => ["packssdw mm2, mm5"],
            (2, 6) => ["packssdw mm2, mm6"], (2, 7) => ["packssdw mm2, mm7"],
            (3, 0) => ["packssdw mm3, mm0"], (3, 1) => ["packssdw mm3, mm1"],
            (3, 2) => ["packssdw mm3, mm2"], (3, 3) => ["packssdw mm3, mm3"],
            (3, 4) => ["packssdw mm3, mm4"], (3, 5) => ["packssdw mm3, mm5"],
            (3, 6) => ["packssdw mm3, mm6"], (3, 7) => ["packssdw mm3, mm7"],
            (4, 0) => ["packssdw mm4, mm0"], (4, 1) => ["packssdw mm4, mm1"],
            (4, 2) => ["packssdw mm4, mm2"], (4, 3) => ["packssdw mm4, mm3"],
            (4, 4) => ["packssdw mm4, mm4"], (4, 5) => ["packssdw mm4, mm5"],
            (4, 6) => ["packssdw mm4, mm6"], (4, 7) => ["packssdw mm4, mm7"],
            (5, 0) => ["packssdw mm5, mm0"], (5, 1) => ["packssdw mm5, mm1"],
            (5, 2) => ["packssdw mm5, mm2"], (5, 3) => ["packssdw mm5, mm3"],
            (5, 4) => ["packssdw mm5, mm4"], (5, 5) => ["packssdw mm5, mm5"],
            (5, 6) => ["packssdw mm5, mm6"], (5, 7) => ["packssdw mm5, mm7"],
            (6, 0) => ["packssdw mm6, mm0"], (6, 1) => ["packssdw mm6, mm1"],
            (6, 2) => ["packssdw mm6, mm2"], (6, 3) => ["packssdw mm6, mm3"],
            (6, 4) => ["packssdw mm6, mm4"], (6, 5) => ["packssdw mm6, mm5"],
            (6, 6) => ["packssdw mm6, mm6"], (6, 7) => ["packssdw mm6, mm7"],
            (7, 0) => ["packssdw mm7, mm0"], (7, 1) => ["packssdw mm7, mm1"],
            (7, 2) => ["packssdw mm7, mm2"], (7, 3) => ["packssdw mm7, mm3"],
            (7, 4) => ["packssdw mm7, mm4"], (7, 5) => ["packssdw mm7, mm5"],
            (7, 6) => ["packssdw mm7, mm6"], (7, 7) => ["packssdw mm7, mm7"],
        }
    }

    /// PACKUSWB MMd, MMs
    pub fn packuswb(&mut self, dst: u8, src: u8) {
        by_index! { self, (dst, src), "PACKUSWB MMd, MMs", ();
            (0, 0) => ["packuswb mm0, mm0"], (0, 1) => ["packuswb mm0, mm1"],
            (0, 2) => ["packuswb mm0, mm2"], (0, 3) => ["packuswb mm0, mm3"],
            (0, 4) => ["packuswb mm0, mm4"], (0, 5) => ["packuswb mm0, mm5"],
            (0, 6) => ["packuswb mm0, mm6"], (0, 7) => ["packuswb mm0, mm7"],
            (1, 0) => ["packuswb mm1, mm0"], (1, 1) => ["packuswb mm1, mm1"],
            (1, 2) => ["packuswb mm1, mm2"], (1, 3) => ["packuswb mm1, mm3"],
            (1, 4) => ["packuswb mm1, mm4"], (1, 5) => ["packuswb mm1, mm5"],
            (1, 6) => ["packuswb mm1, mm6"], (1, 7) => ["packuswb mm1, mm7"],
            (2, 0) => ["packuswb mm2, mm0"], (2, 1) => ["packuswb mm2, mm1"],
            (2, 2) => ["packuswb mm2, mm2"], (2, 3) => ["packuswb mm2, mm3"],
            (2, 4) => ["packuswb mm2, mm4"], (2, 5) => ["packuswb mm2, mm5"],
            (2, 6) => ["packuswb mm2, mm6"], (2, 7) => ["packuswb mm2, mm7"],
            (3, 0) => ["packuswb mm3, mm0"], (3, 1) => ["packuswb mm3, mm1"],
            (3, 2) => ["packuswb mm3, mm2"], (3, 3) => ["packuswb mm3, mm3"],
            (3, 4) => ["packuswb mm3, mm4"], (3, 5) => ["packuswb mm3, mm5"],
            (3, 6) => ["packuswb mm3, mm6"], (3, 7) => ["packuswb mm3, mm7"],
            (4, 0) => ["packuswb mm4, mm0"], (4, 1) => ["packuswb mm4, mm1"],
            (4, 2) => ["packuswb mm4, mm2"], (4, 3) => ["packuswb mm4, mm3"],
            (4, 4) => ["packuswb mm4, mm4"], (4, 5) => ["packuswb mm4, mm5"],
            (4, 6) => ["packuswb mm4, mm6"], (4, 7) => ["packuswb mm4, mm7"],
            (5, 0) => ["packuswb mm5, mm0"], (5, 1) => ["packuswb mm5, mm1"],
            (5, 2) => ["packuswb mm5, mm2"], (5, 3) => ["packuswb mm5, mm3"],
            (5, 4) => ["packuswb mm5, mm4"], (5, 5) => ["packuswb mm5, mm5"],
            (5, 6) => ["packuswb mm5, mm6"], (5, 7) => ["packuswb mm5, mm7"],
            (6, 0) => ["packuswb mm6, mm0"], (6, 1) => ["packuswb mm6, mm1"],
            (6, 2) => ["packuswb mm6, mm2"], (6, 3) => ["packuswb mm6, mm3"],
            (6, 4) => ["packuswb mm6, mm4"], (6, 5) => ["packuswb mm6, mm5"],
            (6, 6) => ["packuswb mm6, mm6"], (6, 7) => ["packuswb mm6, mm7"],
            (7, 0) => ["packuswb mm7, mm0"], (7, 1) => ["packuswb mm7, mm1"],
            (7, 2) => ["packuswb mm7, mm2"], (7, 3) => ["packuswb mm7, mm3"],
            (7, 4) => ["packuswb mm7, mm4"], (7, 5) => ["packuswb mm7, mm5"],
            (7, 6) => ["packuswb mm7, mm6"], (7, 7) => ["packuswb mm7, mm7"],
        }
    }

    /// PSHUFW MMd, MMs, imm. The original only uses imm 0xc6.
    pub fn pshufw(&mut self, dst: u8, src: u8, imm: u8) {
        assert_eq!(imm, 0xc6, "PSHUFW: immediate {imm:#x} is not ported");
        by_index! { self, (dst, src), "PSHUFW MMd, MMs, 0xc6", ();
            (0, 0) => ["pshufw mm0, mm0, 0xc6"], (0, 1) => ["pshufw mm0, mm1, 0xc6"],
            (0, 2) => ["pshufw mm0, mm2, 0xc6"], (0, 3) => ["pshufw mm0, mm3, 0xc6"],
            (0, 4) => ["pshufw mm0, mm4, 0xc6"], (0, 5) => ["pshufw mm0, mm5, 0xc6"],
            (0, 6) => ["pshufw mm0, mm6, 0xc6"], (0, 7) => ["pshufw mm0, mm7, 0xc6"],
            (1, 0) => ["pshufw mm1, mm0, 0xc6"], (1, 1) => ["pshufw mm1, mm1, 0xc6"],
            (1, 2) => ["pshufw mm1, mm2, 0xc6"], (1, 3) => ["pshufw mm1, mm3, 0xc6"],
            (1, 4) => ["pshufw mm1, mm4, 0xc6"], (1, 5) => ["pshufw mm1, mm5, 0xc6"],
            (1, 6) => ["pshufw mm1, mm6, 0xc6"], (1, 7) => ["pshufw mm1, mm7, 0xc6"],
            (2, 0) => ["pshufw mm2, mm0, 0xc6"], (2, 1) => ["pshufw mm2, mm1, 0xc6"],
            (2, 2) => ["pshufw mm2, mm2, 0xc6"], (2, 3) => ["pshufw mm2, mm3, 0xc6"],
            (2, 4) => ["pshufw mm2, mm4, 0xc6"], (2, 5) => ["pshufw mm2, mm5, 0xc6"],
            (2, 6) => ["pshufw mm2, mm6, 0xc6"], (2, 7) => ["pshufw mm2, mm7, 0xc6"],
            (3, 0) => ["pshufw mm3, mm0, 0xc6"], (3, 1) => ["pshufw mm3, mm1, 0xc6"],
            (3, 2) => ["pshufw mm3, mm2, 0xc6"], (3, 3) => ["pshufw mm3, mm3, 0xc6"],
            (3, 4) => ["pshufw mm3, mm4, 0xc6"], (3, 5) => ["pshufw mm3, mm5, 0xc6"],
            (3, 6) => ["pshufw mm3, mm6, 0xc6"], (3, 7) => ["pshufw mm3, mm7, 0xc6"],
            (4, 0) => ["pshufw mm4, mm0, 0xc6"], (4, 1) => ["pshufw mm4, mm1, 0xc6"],
            (4, 2) => ["pshufw mm4, mm2, 0xc6"], (4, 3) => ["pshufw mm4, mm3, 0xc6"],
            (4, 4) => ["pshufw mm4, mm4, 0xc6"], (4, 5) => ["pshufw mm4, mm5, 0xc6"],
            (4, 6) => ["pshufw mm4, mm6, 0xc6"], (4, 7) => ["pshufw mm4, mm7, 0xc6"],
            (5, 0) => ["pshufw mm5, mm0, 0xc6"], (5, 1) => ["pshufw mm5, mm1, 0xc6"],
            (5, 2) => ["pshufw mm5, mm2, 0xc6"], (5, 3) => ["pshufw mm5, mm3, 0xc6"],
            (5, 4) => ["pshufw mm5, mm4, 0xc6"], (5, 5) => ["pshufw mm5, mm5, 0xc6"],
            (5, 6) => ["pshufw mm5, mm6, 0xc6"], (5, 7) => ["pshufw mm5, mm7, 0xc6"],
            (6, 0) => ["pshufw mm6, mm0, 0xc6"], (6, 1) => ["pshufw mm6, mm1, 0xc6"],
            (6, 2) => ["pshufw mm6, mm2, 0xc6"], (6, 3) => ["pshufw mm6, mm3, 0xc6"],
            (6, 4) => ["pshufw mm6, mm4, 0xc6"], (6, 5) => ["pshufw mm6, mm5, 0xc6"],
            (6, 6) => ["pshufw mm6, mm6, 0xc6"], (6, 7) => ["pshufw mm6, mm7, 0xc6"],
            (7, 0) => ["pshufw mm7, mm0, 0xc6"], (7, 1) => ["pshufw mm7, mm1, 0xc6"],
            (7, 2) => ["pshufw mm7, mm2, 0xc6"], (7, 3) => ["pshufw mm7, mm3, 0xc6"],
            (7, 4) => ["pshufw mm7, mm4, 0xc6"], (7, 5) => ["pshufw mm7, mm5, 0xc6"],
            (7, 6) => ["pshufw mm7, mm6, 0xc6"], (7, 7) => ["pshufw mm7, mm7, 0xc6"],
        }
    }

    /// MOVQ m64, MMn
    pub fn movq_from(&mut self, mm: u8) -> u64 {
        let mut value = 0_u64;
        by_index! { self, mm, "MOVQ m64, MMn", (v = in(reg) &raw mut value);
            0 => ["movq qword ptr [{v}], mm0"], 1 => ["movq qword ptr [{v}], mm1"],
            2 => ["movq qword ptr [{v}], mm2"], 3 => ["movq qword ptr [{v}], mm3"],
            4 => ["movq qword ptr [{v}], mm4"], 5 => ["movq qword ptr [{v}], mm5"],
            6 => ["movq qword ptr [{v}], mm6"], 7 => ["movq qword ptr [{v}], mm7"],
        }
        value
    }

    /// MOVQ MMn, m64
    pub fn movq_to(&mut self, mm: u8, value: u64) {
        by_index! { self, mm, "MOVQ MMn, m64", (v = in(reg) &raw const value);
            0 => ["movq mm0, qword ptr [{v}]"], 1 => ["movq mm1, qword ptr [{v}]"],
            2 => ["movq mm2, qword ptr [{v}]"], 3 => ["movq mm3, qword ptr [{v}]"],
            4 => ["movq mm4, qword ptr [{v}]"], 5 => ["movq mm5, qword ptr [{v}]"],
            6 => ["movq mm6, qword ptr [{v}]"], 7 => ["movq mm7, qword ptr [{v}]"],
        }
    }

    /// EMMS
    pub fn emms(&mut self) {
        x87!(@stack self; "emms";);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set_special_register(stack: &mut X87Stack, index: usize, significand: u64, exponent: u16) {
        stack.st[index][..8].copy_from_slice(&significand.to_le_bytes());
        stack.st[index][8..].copy_from_slice(&exponent.to_le_bytes());
        let physical = (usize::from(top(stack)) + index) & 7;
        let shift = 2 * physical;
        stack.tags = (stack.tags & !(3 << shift)) | (2 << shift);
        stack.status &= !0x003f;
    }

    #[test]
    fn fcom_st2_matches_hardware_with_live_registers() {
        for (left, right, condition) in [
            (0, 0x3f80_0000, 0x0100),
            (0x3f80_0000, 0x8000_0000, 0x0000),
            (0x8000_0000, 0, 0x4000),
            (0x7fc1_2345, 0x3f80_0000, 0x4501),
            (0x3f80_0000, 0x7fc5_4321, 0x4501),
            (0x7f81_2345, 0x3f80_0000, 0x4501),
            (1, 0x3f80_0000, 0x0100),
            (0xff80_0000, 0x7f80_0000, 0x0100),
        ] {
            let mut stack = X87Stack::EMPTY;
            for value in [0x4130_0000, right, 0x40e0_0000, left] {
                stack.fld_m32(value);
            }
            if left == 0x7f81_2345 {
                // FLD m32 quiets a signaling NaN. Restore an extended sNaN
                // to exercise FCOM itself.
                set_special_register(&mut stack, 0, 0x8000_0000_0000_0001, 0x7fff);
            } else if left == 1 {
                set_special_register(&mut stack, 0, 1, 0);
            }
            let before = stack;
            let mut hardware = stack;
            x87!(@stack hardware; "fcom st(2)";);
            assert_eq!(stack.fcom_st2(), hardware.status);
            assert_eq!(stack, hardware);
            assert_eq!(stack.status & 0x4501, condition);
            if left == 1 {
                assert_ne!(stack.status & 0x0002, 0);
            }
            assert_eq!(stack.tags, before.tags);
            assert_eq!(stack.st, before.st);
        }
    }

    #[test]
    fn faddp_st3_matches_hardware_and_pops_once() {
        for (left, right) in [
            (0x4040_0000, 0x4130_0000),
            (0x8000_0000, 0x8000_0000),
            (0x8000_0000, 0),
            (0x7fc1_2345, 0x3f80_0000),
            (0x3f80_0000, 0x7f81_2345),
            (1, 0x8000_0001),
            (0x7f80_0000, 0xff80_0000),
        ] {
            let mut stack = X87Stack::EMPTY;
            for value in [0x4198_0000, right, 0x4000_0000, 0x40e0_0000, left] {
                stack.fld_m32(value);
            }
            if right == 0x7f81_2345 {
                set_special_register(&mut stack, 3, 0x8000_0000_0000_0001, 0x7fff);
            } else if left == 1 {
                set_special_register(&mut stack, 0, 1, 0);
                set_special_register(&mut stack, 3, 1, 0x8000);
            }
            let before = stack;
            let mut hardware = stack;
            x87!(@stack hardware; "faddp st(3), st(0)";);
            stack.faddp_st3();
            assert_eq!(stack, hardware);
            if right == 0x7f81_2345 {
                assert_ne!(stack.status & 0x0001, 0);
            } else if left == 1 {
                assert_ne!(stack.status & 0x0002, 0);
            }
            assert_eq!(top(&stack), (top(&before) + 1) & 7);
            assert_eq!(stack.st[0], before.st[1]);
            assert_eq!(stack.st[1], before.st[2]);
            assert_eq!(stack.st[3], before.st[4]);
        }
    }

    #[test]
    fn fmul_st2_changes_only_the_top_operand() {
        let mut stack = X87Stack::EMPTY;
        for value in [11.0_f32, 3.0, 7.0, 5.0] {
            stack.fld_m32(value.to_bits());
        }
        let mut expected = stack;
        expected.st[0] = crate::fld32(15.0);
        stack.fmul_st0_st2();
        assert_eq!(stack, expected);
    }

    #[test]
    fn faddp_st2_preserves_intervening_and_lower_registers() {
        let mut stack = X87Stack::EMPTY;
        for value in [11.0_f32, 2.0, 7.0, 3.0] {
            stack.fld_m32(value.to_bits());
        }
        stack.faddp_st2();
        assert_eq!(stack.st[0], crate::fld32(7.0));
        assert_eq!(stack.st[1], crate::fld32(5.0));
        assert_eq!(stack.st[2], crate::fld32(11.0));
        assert_eq!((stack.status >> 11) & 7, 5);
        assert_eq!(stack.tags, 0x03ff);
    }

    #[test]
    fn fmul_st5_preserves_the_source_and_reports_rounding_or_an_empty_tag() {
        let mut stack = X87Stack::EMPTY;
        for word in [
            0x3fff_fffe,
            0x4000_0000,
            0x4040_0000,
            0x4080_0000,
            0x40a0_0000,
            0x3f80_0001,
        ] {
            stack.fld_m32(word);
        }
        let before = stack;
        stack.fmul_st0_st5();
        assert_eq!(stack.tags, before.tags);
        assert_eq!(stack.st[1..], before.st[1..]);
        assert_eq!(stack.status & 0x0241, 0x0200, "C1 reports rounding up");
        assert_eq!(stack.status & 0x0020, 0x0020, "inexact product");
        assert_eq!(stack.fstp_m32(), 0x4000_0000);

        let mut stack = X87Stack::EMPTY;
        stack.fld_m32(0x3f80_0000);
        let before = stack;
        stack.fmul_st0_st5();
        assert_eq!(stack.st[1..], before.st[1..]);
        assert_eq!(
            stack.status & 0x0241,
            0x0041,
            "invalid empty operand with C1 clear"
        );
        let top = (stack.status >> 11) & 7;
        assert_eq!(
            (stack.tags >> (2 * top)) & 3,
            2,
            "indefinite result has a special tag"
        );
        assert_eq!(stack.fstp_m32(), 0xffc0_0000);
    }

    const EMPTY: X87Stack = X87Stack {
        status: 0,
        tags: 0xffff,
        st: [[0; 10]; 8],
    };

    fn top(stack: &X87Stack) -> u16 {
        (stack.status >> 11) & 7
    }

    fn bits(value: f32) -> u32 {
        value.to_bits()
    }

    #[test]
    fn load_store_round_trip() {
        let mut s = EMPTY;
        s.fld_m32(bits(1.5));
        assert_eq!((top(&s), s.tags >> 14), (7, 0));
        assert_eq!(s.st[0], crate::fld32(1.5));
        assert_eq!(s.fstp_m32(), bits(1.5));
        assert_eq!((top(&s), s.tags), (0, 0xffff));
        // A signaling NaN is quieted with IE.
        s.fld_m32(0x7f80_0111);
        assert_eq!(s.fstp_m32(), 0x7fc0_0111);
        assert_eq!(s.status & 0x3f, 0x01);
    }

    #[test]
    fn double_pop_compare_preserves_the_remaining_stack() {
        for (left, flags) in [
            (0x0000_0000, 0x0100),
            (0x3f80_0000, 0x4000),
            (0x7fc1_2345, 0x4501),
        ] {
            let mut stack = EMPTY;
            stack.fld_m32(0xc000_0000);
            stack.fld_m32(0x3f80_0000);
            stack.fld_m32(left);
            let mut expected = stack;
            expected.fcomp_st1();
            expected.fstp_st0();

            let status = stack.fcompp();
            assert_eq!(status & 0x473f, flags);
            assert_eq!(stack, expected);
            assert_eq!(stack.st[0], crate::fld32(-2.0));
        }
    }

    #[test]
    fn store_without_pop_and_compare() {
        let mut s = EMPTY;
        s.fld_m32(0x7f80_0001);
        assert_eq!(s.fst_m32(), 0x7fc0_0001);
        assert_eq!((top(&s), s.status & 0x3f), (7, 0x01));
        assert_eq!(s.fstp_m32(), 0x7fc0_0001);
        // 0.0 against -0.0: equal, C3 only; the pop leaves TOP at 0.
        let mut s = EMPTY;
        s.fld_m32(0);
        assert_eq!(s.fcomp_m32(0x8000_0000) & 0x4700, 0x4000);
        assert_eq!((top(&s), s.tags), (0, 0xffff));
        // 0.0 below 1.0 sets C0; a QNaN operand is unordered and raises IE.
        s.fld_m32(0);
        assert_eq!(s.fcomp_m32(bits(1.0)) & 0x4500, 0x0100);
        s.fld_m32(0);
        assert_eq!(s.fcomp_m32(0x7fc0_0000) & 0x4501, 0x4501);
    }

    #[test]
    fn absolute_value_and_double_compare_keep_the_stack() {
        let mut s = EMPTY;
        s.fld_m32(bits(-3.5));
        s.fld_m32(0x8000_0000);
        let mut expected = s;
        expected.st[0][9] &= 0x7f;
        s.fabs();
        assert_eq!(s, expected);

        expected.status = (expected.status & !0x4700) | 0x4000;
        assert_eq!(s.fcom_m64(0x8000_0000_0000_0000), expected.status);
        assert_eq!(s, expected);

        // Compare against a binary64 subnormal that would round to binary32 zero.
        expected.status = (expected.status & !0x4700) | 0x0102;
        assert_eq!(s.fcom_m64(1), expected.status);
        assert_eq!(s, expected);
    }

    #[test]
    fn memory_operands() {
        let mut s = EMPTY;
        s.fld_m32(bits(5.0));
        s.fsub_m32(bits(2.0));
        assert_eq!(s.fstp_m32(), bits(3.0));
        s.fld_m32(bits(5.0));
        s.fsubr_m32(bits(2.0));
        assert_eq!(s.fstp_m32(), bits(-3.0));
        s.fld_m32(bits(1.5));
        s.fmul_m32(bits(4.0));
        assert_eq!(s.fstp_m32(), bits(6.0));
        assert_eq!(s.status & 0x20, 0);
        // Control word 0x007f rounds to 24 bits: 1 + 2^-30 is inexact.
        s.fld_m32(bits(1.0));
        s.fadd_m32(0x3080_0000);
        assert_eq!(s.st[0], crate::fld32(1.0));
        assert_eq!(s.fstp_m32(), bits(1.0));
        assert_eq!(s.status & 0x20, 0x20);
    }

    #[test]
    fn register_operands() {
        let mut s = EMPTY;
        s.fld_m32(bits(2.0));
        s.fld_m32(bits(5.0));
        s.fsub_st0_st(1);
        assert_eq!(s.st[0], crate::fld32(3.0));
        s.fadd_st0_st(0);
        assert_eq!(s.st[0], crate::fld32(6.0));
        s.fld_st(1);
        assert_eq!(s.st[0], crate::fld32(2.0));
        s.fxch(2);
        assert_eq!((s.st[0], s.st[2]), (crate::fld32(2.0), crate::fld32(2.0)));
        assert_eq!(s.st[1], crate::fld32(6.0));
        // ST: 2, 6, 2. FMULP ST(2) stores 2 * 2 and pops: 6, 4.
        s.fmulp_st(2);
        assert_eq!(s.fstp_m32(), bits(6.0));
        assert_eq!(s.fstp_m32(), bits(4.0));
        assert_eq!(s.tags, 0xffff);
    }

    #[test]
    fn mmx_moves_take_over_the_stack() {
        let mut s = EMPTY;
        s.fld_m32(bits(1.0));
        s.movq_to(3, 0x0123_4567_89ab_cdef);
        assert_eq!(top(&s), 0);
        assert_eq!(s.movq_from(3), 0x0123_4567_89ab_cdef);
        assert_eq!(&s.st[3][..8], &0x0123_4567_89ab_cdef_u64.to_le_bytes());
        assert_eq!(&s.st[3][8..], &[0xff, 0xff]);
        // Every register is tagged non-empty; R7 still holds 1.0.
        assert!((0..8).all(|i| (s.tags >> (2 * i)) & 3 != 3));
        assert_eq!(s.st[7], crate::fld32(1.0));
        s.emms();
        assert_eq!((top(&s), s.tags), (0, 0xffff));
    }

    #[test]
    fn convert_and_pack() {
        let mut s = EMPTY;
        let mut csr = 0x1f80;
        s.cvtps2pi(0, [bits(65536.0), bits(-70000.0), 9, 9], &mut csr);
        assert_eq!(csr, 0x1f80);
        s.cvtps2pi(1, [bits(2.5), bits(-5.5), 9, 9], &mut csr);
        // Round to nearest even, inexact.
        assert_eq!(s.movq_from(1), 0xffff_fffa_0000_0002);
        assert_eq!(csr, 0x1fa0);
        s.packssdw(0, 1);
        assert_eq!(s.movq_from(0), 0xfffa_0002_8000_7fff);
        s.pshufw(2, 0, 0xc6);
        assert_eq!(s.movq_from(2), 0xfffa_7fff_8000_0002);
        s.movq_to(4, 0x00ff_0100_0001_0000);
        s.packuswb(2, 4);
        assert_eq!(s.movq_from(2), 0xffff_0100_00ff_0002);
        // Physical registers 1 and 4 are untouched by the packs.
        assert_eq!(s.movq_from(4), 0x00ff_0100_0001_0000);
    }

    #[test]
    #[should_panic(expected = "register index 8 outside 0..=7")]
    fn register_index_checked() {
        let mut s = EMPTY;
        s.fld_st(8);
    }

    #[test]
    #[should_panic(expected = "register index (0, 9) outside 0..=7")]
    fn register_pair_checked() {
        let mut s = EMPTY;
        s.packssdw(0, 9);
    }
}
