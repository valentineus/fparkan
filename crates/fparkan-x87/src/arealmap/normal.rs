pub type Inverse = fn(u32, &mut u32, &[u32; 128], &mut u32) -> (crate::Real, u16);
pub type Normalize = fn(&mut [u32; 3], &mut u32, &[u32; 128], &mut u32) -> u16;

static EPSILON: u32 = 0x3586_37bd;

/// ArealMap.dll RVA 0x177d0. The caller supplies the returned output vector.
pub fn xy_copy<'a>(
    out: &'a mut [u32; 3],
    v: &[u32; 3],
    inverse: Inverse,
    scratch: &mut u32,
    table: &[u32; 128],
    mxcsr: &mut u32,
) -> (&'a mut [u32; 3], u16) {
    let mut sum = 0_u32;
    let comparison: u16;
    let sum_status: u16;
    x87!(
        "fld dword ptr [{v} + 4]",
        "fld dword ptr [{v}]",
        "fld st(0)",
        "fmul st(0), st(1)",
        "fld st(2)",
        "fmul st(0), st(3)",
        "faddp st(1), st(0)",
        "fstp st(2)",
        "fstp st(0)",
        "fcom dword ptr [{epsilon}]",
        "fnstsw ax",
        "mov dx, ax",
        "test ah, 0x41",
        "jnz 2f",
        "fstp dword ptr [{sum}]",
        "jmp 3f",
        "2:",
        "fstp st(0)",
        "3:",
        "fnstsw ax";
        v = in(reg) v.as_ptr(), epsilon = in(reg) &raw const EPSILON,
        sum = in(reg) &raw mut sum, out("dx") comparison, out("ax") sum_status
    );
    if comparison & 0x4100 != 0 {
        *out = [1.0_f32.to_bits(), 0, 0];
        return (out, sum_status);
    }

    let (factor, inverse_status) = inverse(sum, scratch, table, mxcsr);
    let status: u16;
    x87!(
        "fld tbyte ptr [{factor}]",
        "fld st(0)",
        "fmul dword ptr [{v}]",
        "mov dword ptr [{out} + 8], 0",
        "fstp dword ptr [{out}]",
        "fmul dword ptr [{v} + 4]",
        "fstp dword ptr [{out} + 4]",
        "fnstsw ax";
        factor = in(reg) factor.as_ptr(), v = in(reg) v.as_ptr(),
        out = in(reg) out.as_mut_ptr(), out("ax") status
    );
    // The exception flags remain set across the original call.
    (out, status | ((sum_status | inverse_status) & 0x003f))
}

/// ArealMap.dll RVA 0x17840.
pub fn xy(
    v: &mut [u32; 3],
    inverse: Inverse,
    scratch: &mut u32,
    table: &[u32; 128],
    mxcsr: &mut u32,
) -> u16 {
    let mut sum = 0_u32;
    let comparison: u16;
    let sum_status: u16;
    x87!(
        "fld dword ptr [{v} + 4]",
        "fld dword ptr [{v}]",
        "fld st(0)",
        "fmul st(0), st(1)",
        "fld st(2)",
        "fmul st(0), st(3)",
        "faddp st(1), st(0)",
        "fstp st(2)",
        "fstp st(0)",
        "fcom dword ptr [{epsilon}]",
        "fnstsw ax",
        "mov dx, ax",
        "test ah, 0x41",
        "jnz 2f",
        "fstp dword ptr [{sum}]",
        "jmp 3f",
        "2:",
        "fstp st(0)",
        "3:",
        "fnstsw ax";
        v = in(reg) v.as_ptr(), epsilon = in(reg) &raw const EPSILON,
        sum = in(reg) &raw mut sum, out("dx") comparison, out("ax") sum_status
    );
    if comparison & 0x4100 != 0 {
        *v = [0, 0, 0];
        return sum_status;
    }

    let (factor, inverse_status) = inverse(sum, scratch, table, mxcsr);
    let status: u16;
    x87!(
        "fld tbyte ptr [{factor}]",
        "fld st(0)",
        "fmul dword ptr [{v}]",
        "mov dword ptr [{v} + 8], 0",
        "fstp dword ptr [{v}]",
        "fmul dword ptr [{v} + 4]",
        "fstp dword ptr [{v} + 4]",
        "fnstsw ax";
        factor = in(reg) factor.as_ptr(), v = in(reg) v.as_mut_ptr(), out("ax") status
    );
    // The exception flags remain set across the original call.
    status | ((sum_status | inverse_status) & 0x003f)
}

/// ArealMap.dll RVA 0x178a0.
pub fn xyz(
    v: &mut [u32; 3],
    normalize: Normalize,
    scratch: &mut u32,
    table: &[u32; 128],
    mxcsr: &mut u32,
) -> u16 {
    let comparison: u16;
    x87!(
        "fld dword ptr [{v}]",
        "fcomp dword ptr [{epsilon}]",
        "fnstsw ax",
        "test ah, 5",
        "jp 2f",
        "fld dword ptr [{v} + 4]",
        "fcomp dword ptr [{epsilon}]",
        "fnstsw ax",
        "test ah, 5",
        "jp 2f",
        "fld dword ptr [{v} + 8]",
        "fcomp dword ptr [{epsilon}]",
        "fnstsw ax",
        "2:";
        v = in(reg) v.as_ptr(), epsilon = in(reg) &raw const EPSILON,
        out("ax") comparison
    );
    // TEST AH, 5 sets even parity when C0 and C2 are equal.
    if matches!(comparison & 0x0500, 0 | 0x0500) {
        normalize(v, scratch, table, mxcsr) | (comparison & 0x453f)
    } else {
        *v = [1.0_f32.to_bits(), 0, 0];
        comparison
    }
}
