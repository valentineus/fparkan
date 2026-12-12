use crate::Real;

/// ai.dll RVA 0x23cc5. EAX, ECX, ST(0), x87 status and masked CPU flags.
pub fn load_with_flags(bits: u64, ecx: u32) -> (u32, u32, Real, u16, u16) {
    let high = (bits >> 32) as u32;
    let exponent = high & 0x7ff0_0000;
    let mut result = [0; 10];
    let mut status = 0_u16;
    if exponent != 0x7ff0_0000 {
        x87!(
            "fld qword ptr [{bits}]",
            "fnstsw word ptr [{status}]",
            "fstp tbyte ptr [{result}]";
            bits = in(reg) &raw const bits, status = in(reg) &raw mut status,
            result = in(reg) &raw mut result
        );
        // Under mask 0x08c5, CMP sets CF and SF for the negative difference,
        // with PF for its zero low byte and no signed overflow.
        return (exponent, ecx, result, status, 0x0085);
    }

    let low = bits as u32;
    let ecx = low << 11;
    // The tbyte load preserves signaling NaNs. The overlapping stores form
    // the sign, exponent and significand as in the DLL.
    result[6..10].copy_from_slice(&(high | 0x7fff_0000).to_le_bytes());
    result[4..8].copy_from_slice(&((high << 11) | (low >> 21)).to_le_bytes());
    result[0..4].copy_from_slice(&ecx.to_le_bytes());
    x87!(
        "fld tbyte ptr [{result}]",
        "fnstsw word ptr [{status}]",
        "fstp tbyte ptr [{result}]";
        status = in(reg) &raw mut status, result = in(reg) &raw mut result
    );
    // TEST EAX,0 sets ZF and PF under the same mask.
    (high, ecx, result, status, 0x0044)
}

/// ai.dll RVA 0x23d08. EAX and CPU flags masked with 0x08c5.
pub fn classify_double(bits: u64) -> (u32, u16) {
    let high = (bits >> 32) as u32;
    let exponent = high & 0x7ff0_0000;
    // A zero CMP difference sets ZF and PF. A negative difference sets CF
    // and SF, with PF for its zero low byte and no signed overflow.
    if exponent == 0x7ff0_0000 {
        (high, 0x0044)
    } else {
        (exponent, 0x0085)
    }
}

/// ai.dll RVA 0x23cac. EAX, ST(0) and x87 status.
pub fn nan_code(input: Real, high: u32) -> (u32, Real, u16) {
    const ONE: usize = 10;
    const STATUS: usize = 18;
    let mut operands = [0; 20];
    operands[..ONE].copy_from_slice(&input);
    operands[ONE..STATUS].copy_from_slice(&1.0_f64.to_le_bytes());
    let code: u32;
    x87!(
        "fld tbyte ptr [{operands}]",
        "test {high:e}, 0x80000",
        "jnz 2f",
        "fadd qword ptr [{operands} + {one}]",
        "mov eax, 1",
        "jmp 3f",
        "2:",
        "mov eax, 7",
        "3:",
        "fnstsw word ptr [{operands} + {status}]",
        "fstp tbyte ptr [{operands}]";
        operands = in(reg) &raw mut operands, high = in(reg) high, out("eax") code,
        one = const ONE, status = const STATUS
    );
    let result = operands[..ONE].try_into().unwrap();
    let status = u16::from_le_bytes(operands[STATUS..].try_into().unwrap());
    (code, result, status)
}

/// ai.dll RVA 0x21225. AX, ECX, remaining ST(0) and final x87 status.
pub fn exponent_parity(exponent: Real, base: Real, ecx: u32) -> (u16, u32, Real, u16) {
    const EXPONENT: usize = 10;
    const HALF: usize = 20;
    const STATUS: usize = 28;
    let mut operands = [0; 30];
    operands[..EXPONENT].copy_from_slice(&base);
    operands[EXPONENT..HALF].copy_from_slice(&exponent);
    operands[HALF..STATUS].copy_from_slice(&0.5_f64.to_le_bytes());
    let ax: u16;
    let ecx_after: u32;
    // SAHF copies C3 to ZF, so unordered follows the same path as equal.
    x87!(
        "fld tbyte ptr [{operands}]",
        "fld tbyte ptr [{operands} + {exponent}]",
        "fld st(0)",
        "frndint",
        "fcomp st(1)",
        "mov cl, 0",
        "fwait",
        "fnstsw ax",
        "sahf",
        "jne 2f",
        "fmul qword ptr [{operands} + {half}]",
        "inc cl",
        "fld st(0)",
        "frndint",
        "fcompp",
        "fwait",
        "fnstsw ax",
        "sahf",
        "jne 3f",
        "inc cl",
        "jmp 3f",
        "2:",
        "fstp st(0)",
        "3:",
        "fnstsw word ptr [{operands} + {status}]",
        "fstp tbyte ptr [{operands}]";
        operands = in(reg) &raw mut operands, inout("ecx") ecx => ecx_after, out("ax") ax,
        exponent = const EXPONENT, half = const HALF, status = const STATUS
    );
    let result = operands[..EXPONENT].try_into().unwrap();
    let status = u16::from_le_bytes(operands[STATUS..].try_into().unwrap());
    (ax, ecx_after, result, status)
}
