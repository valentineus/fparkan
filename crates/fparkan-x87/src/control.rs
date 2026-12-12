use crate::Real;

/// Control.dll RVA 0x344e0. ST(0) and status before the caller pops the result.
pub fn exp2stack(value: crate::Real) -> (crate::Real, u16) {
    let mut result = [0; 10];
    let mut status = 0_u16;
    x87!(
        "fld tbyte ptr [{value}]",
        "fld st(0)",
        "frndint",
        "fsubr st(1), st(0)",
        "fxch st(1)",
        "fchs",
        "f2xm1",
        "fld1",
        "faddp st(1), st(0)",
        "fscale",
        "fstp st(1)",
        "fnstsw word ptr [{status}]",
        "fstp tbyte ptr [{result}]";
        value = in(reg) value.as_ptr(), result = in(reg) result.as_mut_ptr(),
        status = in(reg) &raw mut status
    );
    (result, status)
}

/// Control.dll RVA 0x34d21 (__frnd). Returns ST(0), CW and SW before the caller pops ST(0).
pub fn frnd(start: u16, value: f64) -> (Real, u16, u16) {
    // A pending unmasked exception could trap before FXRSTOR.
    assert_eq!(
        start & 0x3f,
        0x3f,
        "Control.dll RVA 0x34d21: unmasked x87 exception"
    );
    let mut result = [0; 10];
    let mut scratch = 0_u64;
    let mut control = start;
    let mut status = 0_u16;
    x87!(
        "fldcw word ptr [{control}]",
        "fld qword ptr [{value}]",
        "frndint",
        "fstp qword ptr [{scratch}]",
        "fld qword ptr [{scratch}]",
        "fnstcw word ptr [{control}]",
        "fnstsw word ptr [{status}]",
        "fstp tbyte ptr [{result}]";
        control = in(reg) &raw mut control, value = in(reg) &raw const value,
        scratch = in(reg) &raw mut scratch, status = in(reg) &raw mut status,
        result = in(reg) &raw mut result);
    (result, control, status)
}

/// Control.dll RVA 0x34e94. Returns EAX, CW and SW, replacing the stack copy of the mask.
pub fn set_control_word(
    start: u16,
    seed_ecx: u32,
    desired: u32,
    mask: &mut u32,
) -> (u32, u16, u16) {
    // PUSH ECX reserves the local. FNSTCW overwrites only its low half.
    let mut local = seed_ecx;
    x87!("fldcw word ptr [{start}]", "fstcw word ptr [{local}]";
        start = in(reg) &raw const start, local = in(reg) &raw mut local);
    *mask = (*mask & desired) | (!*mask & local);
    let mut control = 0_u16;
    let mut status = 0_u16;
    x87!("fldcw word ptr [{mask}]", "fnstcw word ptr [{control}]", "fnstsw word ptr [{status}]";
        mask = in(reg) &*mask, control = in(reg) &raw mut control, status = in(reg) &raw mut status);
    (local as i16 as u32, control, status)
}

/// Control.dll RVA 0x21820. The provider can overwrite the local seeded by PUSH ECX.
pub fn resource_gate(
    key: u32,
    receiver: u32,
    query: impl FnOnce(u32, u32, &mut u32),
) -> (u32, u16) {
    let mut local = receiver;
    query(key, 1, &mut local);

    let zero = 0_u32; // RVA 0x3b18c.
    let status: u16;
    x87!("fld dword ptr [{local}]", "fcomp dword ptr [{zero}]", "fnstsw ax";
        local = in(reg) &raw const local, zero = in(reg) &raw const zero, out("ax") status);
    (u32::from(status & 0x4000 != 0), status)
}

/// Control.dll RVA 0x21860. Returns ST(0) and the status before the caller pops it.
pub fn default_rate(
    state: u32,
    descriptor: u32,
    interval: u32,
    gate: impl FnOnce() -> u32,
) -> (Real, u16) {
    let mut result = [0; 10];
    let status: u16;
    if state == 0 || gate() == 1 {
        let zero = 0_u32; // RVA 0x3b18c.
        x87!("fld dword ptr [{zero}]", "fnstsw ax", "fstp tbyte ptr [{result}]";
            zero = in(reg) &raw const zero, result = in(reg) &raw mut result, out("ax") status);
    } else {
        x87!(
            "fld dword ptr [{interval}]",
            "fmul dword ptr [{descriptor}]",
            "fchs",
            "fnstsw ax",
            "fstp tbyte ptr [{result}]";
            interval = in(reg) &raw const interval, descriptor = in(reg) &raw const descriptor,
            result = in(reg) &raw mut result, out("ax") status);
    }
    (result, status)
}

/// Control.dll RVA 0x2e540. Returns ST(0) and the status before the caller pops it.
pub fn tag26_rate(
    state: u32,
    descriptor: u32,
    extra: u32,
    interval: u32,
    gate: impl FnOnce() -> u32,
) -> (Real, u16) {
    let mut result = [0; 10];
    let status: u16;
    if state == 0 || gate() == 1 {
        let zero = 0_u32; // RVA 0x3b18c.
        x87!("fld dword ptr [{zero}]", "fnstsw ax", "fstp tbyte ptr [{result}]";
            zero = in(reg) &raw const zero, result = in(reg) &raw mut result, out("ax") status);
    } else {
        let operands = [descriptor, extra, interval];
        x87!(
            "fld dword ptr [{operands}]",
            "fadd dword ptr [{operands} + 4]",
            "fmul dword ptr [{operands} + 8]",
            "fchs",
            "fnstsw ax",
            "fstp tbyte ptr [{result}]";
            operands = in(reg) operands.as_ptr(), result = in(reg) &raw mut result, out("ax") status);
    }
    (result, status)
}

/// Control.dll RVA 0x21890. Returns EAX and can replace the word at device +0x4c.
pub fn update_multiplier(
    state: u32,
    multiplier: &mut u32,
    _interval: u32,
    allocation: u32,
    gate: impl FnOnce() -> u32,
) -> u32 {
    if state == 0 {
        return 0;
    }
    let eax = gate();
    if eax != 1 {
        *multiplier = allocation;
    }
    eax
}

/// Control.dll RVA 0x21d00. The low selector byte indexes the coefficients at device +0x54.
pub fn resource_value(
    key: u32,
    selector: u32,
    coefficients: &[u32],
    multiplier: u32,
    query: impl FnOnce(u32, u32, &mut u32),
) -> (Real, u16) {
    #[repr(C)]
    struct Operands {
        selector: u32,
        coefficient: u32,
        multiplier: u32,
        local: u32,
        argument: u32,
    }

    let mut operands = Operands {
        selector,
        coefficient: *coefficients
            .get((selector & 0xff) as usize)
            .expect("Control.dll RVA 0x21d00: missing resource coefficient"),
        multiplier,
        local: 0,
        argument: selector,
    };
    let mut result = [0; 10];
    let mut status: u16;
    x87!(
        "fld dword ptr [{operands} + {coefficient}]",
        "fst dword ptr [{operands} + {local}]",
        "test dword ptr [{operands} + {selector}], 0x100",
        "jnz 3f",
        "test dword ptr [{operands} + {selector}], 0x200",
        "jz 2f",
        "fmul dword ptr [{operands} + {multiplier}]",
        "2:",
        "fnstsw ax",
        "fstp tbyte ptr [{result}]",
        "jmp 4f",
        "3:",
        "fnstsw ax",
        "fstp st(0)",
        "4:";
        operands = in(reg) &raw mut operands, result = in(reg) &raw mut result, out("ax") status,
        selector = const core::mem::offset_of!(Operands, selector),
        coefficient = const core::mem::offset_of!(Operands, coefficient),
        multiplier = const core::mem::offset_of!(Operands, multiplier),
        local = const core::mem::offset_of!(Operands, local));

    if selector & 0x100 != 0 {
        query(key, 1, &mut operands.argument);
        let after_query: u16;
        x87!(
            "fld dword ptr [{operands} + {argument}]",
            "fmul dword ptr [{operands} + {local}]",
            "test dword ptr [{operands} + {selector}], 0x200",
            "jz 2f",
            "fmul dword ptr [{operands} + {multiplier}]",
            "2:",
            "fnstsw ax",
            "fstp tbyte ptr [{result}]";
            operands = in(reg) &raw const operands, result = in(reg) &raw mut result,
            out("ax") after_query,
            argument = const core::mem::offset_of!(Operands, argument),
            selector = const core::mem::offset_of!(Operands, selector),
            multiplier = const core::mem::offset_of!(Operands, multiplier),
            local = const core::mem::offset_of!(Operands, local));

        // FNINIT starts each block with clear exception flags. The DLL retains these six bits.
        status = (status & 0x003f) | after_query;
    }
    (result, status)
}
