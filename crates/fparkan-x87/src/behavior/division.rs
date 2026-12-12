use crate::Real;

/// Behavior.dll RVA 0x55340. Returns ST(0), status before the pop and EAX.
pub fn fdiv_core(frame: &mut [u8; 44]) -> (Real, u16, u32) {
    let constants = [
        u32::from_le_bytes([0, 1, 0, 0]),
        u32::from_le_bytes([4, 0, 0, 7]),
        u32::from_le_bytes([0, 0, 10, 0]),
        u32::from_le_bytes([0, 13, 0, 0]),
        0x3f880000,
        0x3f700000,
        0x5f000000,
    ];
    let mut output = [0_u8; 12];
    let eax: u32;
    x87!(
        "fld tbyte ptr [{frame} + 12]",
        "fld tbyte ptr [{frame}]",
        // Retry here after scaling a denormal divisor.
        "2:",
        "mov eax, dword ptr [{frame} + 4]",
        "add eax, eax",
        "jnc 6f",
        "xor eax, 0x0e000000",
        "test eax, 0x0e000000",
        "jz 3f",
        "fdivp st(1), st(0)",
        "jmp 22f",
        "3:",
        "shr eax, 28",
        "mov {index:e}, eax",
        "cmp byte ptr [{constants} + {index}], 0",
        "jnz 4f",
        "fdivp st(1), st(0)",
        "jmp 22f",
        "4:",
        "mov eax, dword ptr [{frame} + 8]",
        "and eax, 0x7fff",
        "jz 7f",
        "cmp eax, 0x7fff",
        "je 7f",
        "fnstcw word ptr [{frame} + 24]",
        "mov eax, dword ptr [{frame} + 24]",
        "or eax, 0x33f",
        "and eax, 0xf3ff",
        "mov dword ptr [{frame} + 28], eax",
        "fldcw word ptr [{frame} + 28]",
        "mov eax, dword ptr [{frame} + 20]",
        "and eax, 0x7fff",
        "cmp eax, 1",
        "je 5f",
        "fmul dword ptr [{constants} + 20]",
        "fxch st(1)",
        "fmul dword ptr [{constants} + 20]",
        "fxch st(1)",
        "fldcw word ptr [{frame} + 24]",
        "fdivp st(1), st(0)",
        "jmp 22f",
        "5:",
        "fmul dword ptr [{constants} + 16]",
        "fxch st(1)",
        "fmul dword ptr [{constants} + 16]",
        "fxch st(1)",
        "fldcw word ptr [{frame} + 24]",
        "fdivp st(1), st(0)",
        "jmp 22f",
        // A clear integer bit can denote a denormal divisor.
        "6:",
        "mov eax, dword ptr [{frame}]",
        "or eax, dword ptr [{frame} + 4]",
        "jnz 8f",
        "7:",
        "fdivp st(1), st(0)",
        "jmp 22f",
        "8:",
        "mov eax, dword ptr [{frame} + 8]",
        "and eax, 0x7fff",
        "jnz 7b",
        "fnstcw word ptr [{frame} + 24]",
        "mov eax, dword ptr [{frame} + 24]",
        "or eax, 0x33f",
        "and eax, 0xf3ff",
        "mov dword ptr [{frame} + 28], eax",
        "fldcw word ptr [{frame} + 28]",
        "mov eax, dword ptr [{frame} + 20]",
        "and eax, 0x7fff",
        "jz 9f",
        "cmp eax, 0x7fff",
        "je 21f",
        "mov eax, dword ptr [{frame} + 16]",
        "add eax, eax",
        "jnc 21f",
        "jmp 20f",
        // Numerator with a zero exponent.
        "9:",
        "mov eax, dword ptr [{frame} + 16]",
        "add eax, eax",
        "jc 21f",
        "20:",
        "fxch st(1)",
        "fstp st(0)",
        "fld st(0)",
        "fmul dword ptr [{constants} + 24]",
        "fstp tbyte ptr [{frame}]",
        "fld tbyte ptr [{frame} + 12]",
        "fxch st(1)",
        "fwait",
        "fldcw word ptr [{frame} + 24]",
        "jmp 2b",
        "21:",
        "fldcw word ptr [{frame} + 24]",
        "fdivp st(1), st(0)",
        "22:",
        "fnstsw word ptr [{output} + 10]",
        "fstp tbyte ptr [{output}]";
        frame = in(reg) frame.as_mut_ptr(),
        constants = in(reg) constants.as_ptr(),
        output = in(reg) output.as_mut_ptr(),
        index = out(reg) _,
        out("eax") eax
    );
    let result = output[..10].try_into().unwrap();
    let status = u16::from_le_bytes([output[10], output[11]]);
    (result, status, eax)
}

/// Behavior.dll RVA 0x558f6.
pub fn fdiv_pair(frame: &mut [u8; 44], st0: Real, st1: Real, _eax: u32) -> (Real, u16, u32) {
    frame[..10].copy_from_slice(&st0);
    frame[12..22].copy_from_slice(&st1);
    fdiv_core(frame)
}

/// Behavior.dll RVA 0x55909.
pub fn fdiv_reverse(frame: &mut [u8; 44], st0: Real, st1: Real, _eax: u32) -> (Real, u16, u32) {
    frame[12..22].copy_from_slice(&st0);
    frame[..10].copy_from_slice(&st1);
    fdiv_core(frame)
}

/// Behavior.dll RVA 0x55b1c.
pub fn fdiv_save(frame: &mut [u8; 44], st0: Real, st1: Real, eax: u32) -> (Real, u16, u32) {
    frame[..10].copy_from_slice(&st0);
    frame[12..22].copy_from_slice(&st1);
    let (result, status, _) = fdiv_core(frame);
    (result, status, eax)
}

/// Behavior.dll RVA 0x55b31.
pub fn fdiv_reverse_save(frame: &mut [u8; 44], st0: Real, st1: Real, eax: u32) -> (Real, u16, u32) {
    frame[12..22].copy_from_slice(&st0);
    frame[..10].copy_from_slice(&st1);
    let (result, status, _) = fdiv_core(frame);
    (result, status, eax)
}
