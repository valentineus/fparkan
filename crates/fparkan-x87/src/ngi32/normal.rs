// Ngi32.dll RVA 0x24660
pub fn rsqrt_24660(
    value: u32,
    scratch: &mut u32,
    table: &[u32; 128],
    _mxcsr: &mut u32,
) -> (crate::Real, u16) {
    let mut locals = [value, 0.5_f32.to_bits(), 3.0_f32.to_bits(), *scratch];
    let mut result = [0; 10];
    let status: u16;
    x87!(
        "fld dword ptr [{locals}]",
        "mov eax, dword ptr [{locals}]",
        "mov {index:e}, eax",
        "shr {index:e}, 17",
        "and {index:e}, 0x7f",
        "and eax, 0x7f800000",
        "shr eax, 1",
        "neg eax",
        "add eax, 0x5f000000",
        "and eax, 0x7f800000",
        "mov {index:e}, dword ptr [{table} + {index} * 4]",
        "shl {index:e}, 15",
        "or eax, {index:e}",
        "fld dword ptr [{locals} + 4]",
        "mov dword ptr [{locals} + 12], eax",
        "fld dword ptr [{locals} + 12]",
        "fmul st(2), st(0)",
        "fmul st(2), st(0)",
        "fmulp st(1), st(0)",
        "fxch st(1)",
        "fsubr dword ptr [{locals} + 8]",
        "fmulp st(1), st(0)",
        "fnstsw ax",
        "fstp tbyte ptr [{result}]";
        locals = in(reg) locals.as_mut_ptr(),
        table = in(reg) table.as_ptr(),
        result = in(reg) result.as_mut_ptr(),
        index = out(reg) _,
        out("ax") status
    );
    *scratch = locals[3];
    (result, status)
}

/// Ngi32.dll RVA 0x24660. Push the result on the caller's x87 stack.
pub fn rsqrt_24660_stack(
    stack: &mut crate::X87Stack,
    value: u32,
    scratch: &mut u32,
    table: &[u32; 128],
) {
    stack.fld_m32(value);
    let index = ((value >> 17) & 0x7f) as usize;
    let exponent = 0x5f00_0000u32.wrapping_sub((value & 0x7f80_0000) >> 1) & 0x7f80_0000;
    let estimate = exponent | table[index].wrapping_shl(15);
    stack.fld_m32(0x3f00_0000);
    *scratch = estimate;
    stack.fld_m32(estimate);
    let three = 0x4040_0000u32;
    x87!(@stack stack;
        "fmul st(2), st(0)", "fmul st(2), st(0)",
        "fmulp st(1), st(0)", "fxch st(1)",
        "fsubr dword ptr [{three}]", "fmulp st(1), st(0)";
        three = in(reg) &raw const three
    );
}

// Ngi32.dll RVA 0x1d6d0
pub fn rsqrt_1d6d0(
    value: u32,
    scratch: &mut u32,
    _table: &[u32; 128],
    mxcsr: &mut u32,
) -> (crate::Real, u16) {
    let mut stack = crate::X87Stack::EMPTY;
    rsqrt_1d6d0_stack(&mut stack, value, scratch, mxcsr);
    (stack.st[0], stack.status)
}

// Ngi32.dll RVA 0x1d6d0..0x1d6e2, pushes the result on the caller's stack.
pub fn rsqrt_1d6d0_stack(
    stack: &mut crate::X87Stack,
    value: u32,
    scratch: &mut u32,
    mxcsr: &mut u32,
) {
    assert!(matches!(*mxcsr & !0x3f, 0x1f80 | 0x9f80));
    x87!(@stack stack;
        "ldmxcsr dword ptr [{mxcsr}]",
        "rsqrtss xmm1, dword ptr [{value}]",
        "movss dword ptr [{scratch}], xmm1",
        "fld dword ptr [{scratch}]",
        "stmxcsr dword ptr [{mxcsr}]";
        value = in(reg) &raw const value,
        scratch = in(reg) scratch,
        mxcsr = in(reg) mxcsr,
        out("xmm1") _
    );
}

/// Ngi32.dll RVA 0x1d690, with an initially empty x87 stack.
pub fn rsqrt_1d690(value: u32, scratch: &mut u32, mxcsr: &mut u32) -> (crate::Real, u16) {
    let mut stack = crate::X87Stack::EMPTY;
    rsqrt_1d690_stack(&mut stack, value, scratch, mxcsr);
    (stack.st[0], stack.status)
}

/// Ngi32.dll RVA 0x1d690..0x1d6c7. Refine the SSE estimate once, store the
/// binary32 result in the shared scratch word, and push it onto the x87 stack.
pub fn rsqrt_1d690_stack(
    stack: &mut crate::X87Stack,
    value: u32,
    scratch: &mut u32,
    mxcsr: &mut u32,
) {
    assert!(matches!(*mxcsr & !0x3f, 0x1f80 | 0x9f80));
    let half = 0x3f00_0000_u32;
    let three = 0x4040_0000_u32;
    x87!(@stack stack;
        "ldmxcsr dword ptr [{mxcsr}]",
        "movss xmm1, dword ptr [{value}]",
        "rsqrtss xmm0, xmm1",
        "mulss xmm1, xmm0",
        "movss xmm2, dword ptr [{three}]",
        "mulss xmm1, xmm0",
        "mulss xmm0, dword ptr [{half}]",
        "subss xmm2, xmm1",
        "mulss xmm0, xmm2",
        "movss dword ptr [{scratch}], xmm0",
        "fld dword ptr [{scratch}]",
        "stmxcsr dword ptr [{mxcsr}]";
        value = in(reg) &raw const value,
        scratch = in(reg) scratch,
        mxcsr = in(reg) mxcsr,
        half = in(reg) &raw const half,
        three = in(reg) &raw const three,
        out("xmm0") _, out("xmm1") _, out("xmm2") _
    );
}

// Ngi32.dll RVA 0x246b0
pub fn normalize_246b0(
    v: &mut [u32; 3],
    scratch: &mut u32,
    table: &[u32; 128],
    _mxcsr: &mut u32,
) -> u16 {
    let mut locals = [*scratch, 0.5_f32.to_bits(), 3.0_f32.to_bits()];
    let status: u16;
    x87!(
        "fld dword ptr [{v}]",
        "fmul dword ptr [{v}]",
        "fld dword ptr [{v} + 4]",
        "fmul dword ptr [{v} + 4]",
        "fld dword ptr [{v} + 8]",
        "fmul dword ptr [{v} + 8]",
        "fxch st(2)",
        "faddp st(1), st(0)",
        "faddp st(1), st(0)",
        "fst dword ptr [{locals}]",
        "mov eax, dword ptr [{locals}]",
        "mov {index:e}, eax",
        "shr {index:e}, 17",
        "and {index:e}, 0x7f",
        "and eax, 0x7f800000",
        "shr eax, 1",
        "neg eax",
        "add eax, 0x5f000000",
        "and eax, 0x7f800000",
        "mov {index:e}, dword ptr [{table} + {index} * 4]",
        "shl {index:e}, 15",
        "or eax, {index:e}",
        "fld dword ptr [{locals} + 4]",
        "mov dword ptr [{locals}], eax",
        "fld dword ptr [{locals}]",
        "fmul st(2), st(0)",
        "fmul st(2), st(0)",
        "fmulp st(1), st(0)",
        "fld dword ptr [{v} + 8]",
        "fxch st(2)",
        "fsubr dword ptr [{locals} + 8]",
        "fld dword ptr [{v} + 4]",
        "fxch st(1)",
        "fmulp st(2), st(0)",
        "fld dword ptr [{v}]",
        "fmul st(0), st(2)",
        "fxch st(1)",
        "fmul st(0), st(2)",
        "fxch st(2)",
        "fmulp st(3), st(0)",
        "fstp dword ptr [{v}]",
        "fstp dword ptr [{v} + 4]",
        "fstp dword ptr [{v} + 8]",
        "fnstsw ax";
        v = in(reg) v.as_mut_ptr(),
        locals = in(reg) locals.as_mut_ptr(),
        table = in(reg) table.as_ptr(),
        index = out(reg) _,
        out("ax") status
    );
    *scratch = locals[0];
    status
}

// Ngi32.dll RVA 0x1fdd0
pub fn normalize_1fdd0(
    v: &mut [u32; 3],
    scratch: &mut u32,
    table: &[u32; 128],
    _mxcsr: &mut u32,
) -> u16 {
    let mut locals = [
        *scratch,
        0.5_f32.to_bits(),
        3.0_f32.to_bits(),
        1.0_f32.to_bits(),
    ];
    let status: u16;
    x87!(
        "fld dword ptr [{v}]",
        "fmul dword ptr [{v}]",
        "fld dword ptr [{v} + 4]",
        "fmul dword ptr [{v} + 4]",
        "faddp st(1), st(0)",
        "fld dword ptr [{v} + 8]",
        "fmul dword ptr [{v} + 8]",
        "faddp st(1), st(0)",
        "fldz",
        "fcomip st(0), st(1)",
        "fld dword ptr [{locals} + 12]",
        "fcmovne st(0), st(1)",
        "fst dword ptr [{locals}]",
        "mov eax, dword ptr [{locals}]",
        "mov {index:e}, eax",
        "shr {index:e}, 17",
        "and {index:e}, 0x7f",
        "and eax, 0x7f800000",
        "shr eax, 1",
        "neg eax",
        "add eax, 0x5f000000",
        "and eax, 0x7f800000",
        "mov {index:e}, dword ptr [{table} + {index} * 4]",
        "shl {index:e}, 15",
        "or eax, {index:e}",
        "mov dword ptr [{locals}], eax",
        "fld dword ptr [{locals}]",
        "fmul st(1), st(0)",
        "fmul st(1), st(0)",
        "fmul dword ptr [{locals} + 4]",
        "fxch st(1)",
        "fsubr dword ptr [{locals} + 8]",
        "fmulp st(1), st(0)",
        "fld dword ptr [{v}]",
        "fmul st(0), st(1)",
        "fstp dword ptr [{v}]",
        "fld dword ptr [{v} + 4]",
        "fmul st(0), st(1)",
        "fstp dword ptr [{v} + 4]",
        "fmul dword ptr [{v} + 8]",
        "fstp dword ptr [{v} + 8]",
        "fstp st(0)",
        "fnstsw ax";
        v = in(reg) v.as_mut_ptr(),
        locals = in(reg) locals.as_mut_ptr(),
        table = in(reg) table.as_ptr(),
        index = out(reg) _,
        out("ax") status
    );
    *scratch = locals[0];
    status
}

// Ngi32.dll RVA 0x1d7b0
pub fn normalize_1d7b0(
    v: &mut [u32; 3],
    _scratch: &mut u32,
    _table: &[u32; 128],
    mxcsr: &mut u32,
) -> u16 {
    assert!(matches!(*mxcsr & !0x3f, 0x1f80 | 0x9f80));
    let threshold = 0x0220_0000_u32;
    let status: u16;
    x87!(
        "ldmxcsr dword ptr [{mxcsr}]",
        "movss xmm0, dword ptr [{v} + 8]",
        "movhps xmm0, qword ptr [{v}]",
        "movaps xmm7, xmm0",
        "mulps xmm0, xmm0",
        "movaps xmm3, xmm0",
        "shufps xmm0, xmm0, 0x56",
        "addss xmm0, xmm3",
        "shufps xmm3, xmm3, 0x57",
        "addss xmm3, xmm0",
        "maxss xmm3, dword ptr [{threshold}]",
        "rsqrtss xmm1, xmm3",
        "shufps xmm1, xmm1, 0",
        "mulps xmm7, xmm1",
        "movhps qword ptr [{v}], xmm7",
        "movss dword ptr [{v} + 8], xmm7",
        "fnstsw ax",
        "stmxcsr dword ptr [{mxcsr}]";
        v = in(reg) v.as_mut_ptr(),
        mxcsr = in(reg) mxcsr,
        threshold = in(reg) &raw const threshold,
        out("ax") status,
        out("xmm0") _,
        out("xmm1") _,
        out("xmm3") _,
        out("xmm7") _
    );
    status
}

// Ngi32.dll RVA 0x1d7f0
pub fn normalize_1d7f0(
    v: &mut [u32; 3],
    _scratch: &mut u32,
    _table: &[u32; 128],
    mxcsr: &mut u32,
) -> u16 {
    assert!(matches!(*mxcsr & !0x3f, 0x1f80 | 0x9f80));
    let threshold = 0x0220_0000_u32;
    let status: u16;
    x87!(
        "ldmxcsr dword ptr [{mxcsr}]",
        "movss xmm0, dword ptr [{v} + 8]",
        "movhps xmm0, qword ptr [{v}]",
        "movaps xmm7, xmm0",
        "xorps xmm3, xmm3",
        "mulps xmm0, xmm0",
        "movhlps xmm3, xmm0",
        "addss xmm0, xmm3",
        "shufps xmm3, xmm3, 0xfd",
        "addss xmm3, xmm0",
        "maxss xmm3, dword ptr [{threshold}]",
        "rsqrtss xmm1, xmm3",
        "shufps xmm1, xmm1, 0",
        "mulps xmm7, xmm1",
        "movhps qword ptr [{v}], xmm7",
        "movss dword ptr [{v} + 8], xmm7",
        "fnstsw ax",
        "stmxcsr dword ptr [{mxcsr}]";
        v = in(reg) v.as_mut_ptr(),
        mxcsr = in(reg) mxcsr,
        threshold = in(reg) &raw const threshold,
        out("ax") status,
        out("xmm0") _,
        out("xmm1") _,
        out("xmm3") _,
        out("xmm7") _
    );
    status
}
