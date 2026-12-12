use crate::Real;

/// Behavior.dll RVA 0x483a0.
pub fn normalize(value: u32) -> (Real, u16) {
    let constants = [1.0_f32, -1.0, 0.0, 0.5];
    let mut result = [0; 10];
    let status: u16;
    x87!(
        "fld dword ptr [{value}]",
        "fcomp dword ptr [{constants} + {one}]",
        "fnstsw ax",
        "test ah, 0x41",
        "jp 2f",
        "fld dword ptr [{value}]",
        "fcomp dword ptr [{constants} + {negative_one}]",
        "fnstsw ax",
        "test ah, 1",
        "jne 2f",
        "fld dword ptr [{value}]",
        "fadd dword ptr [{constants} + {one}]",
        "fmul dword ptr [{constants} + {half}]",
        "jmp 4f",
        "2:",
        "fld dword ptr [{value}]",
        "fcomp dword ptr [{constants} + {negative_one}]",
        "fnstsw ax",
        "test ah, 0x41",
        "jp 3f",
        "fld dword ptr [{constants} + {zero}]",
        "jmp 4f",
        "3:",
        "fld dword ptr [{constants} + {one}]",
        "4:",
        "fnstsw ax",
        "fstp tbyte ptr [{result}]";
        value = in(reg) &raw const value,
        constants = in(reg) constants.as_ptr(),
        one = const 0,
        negative_one = const 4,
        zero = const 8,
        half = const 12,
        result = in(reg) &raw mut result,
        out("ax") status
    );
    (result, status)
}

/// Behavior.dll RVA 0x48400.
pub fn positive_part(value: u32) -> (Real, u16) {
    let zero = 0.0_f32;
    let mut result = [0; 10];
    let status: u16;
    x87!(
        "fld dword ptr [{value}]",
        "fcomp dword ptr [{zero}]",
        "fnstsw ax",
        "test ah, 0x41",
        "jp 2f",
        "fld dword ptr [{zero}]",
        "jmp 3f",
        "2:",
        "fld dword ptr [{value}]",
        "3:",
        "fnstsw ax",
        "fstp tbyte ptr [{result}]";
        value = in(reg) &raw const value,
        zero = in(reg) &raw const zero,
        result = in(reg) &raw mut result,
        out("ax") status
    );
    (result, status)
}

/// Behavior.dll RVA 0x48430.
pub fn positive(value: u32) -> (Real, u16) {
    let zero = 0.0_f32;
    let one = 1.0_f32;
    let mut result = [0; 10];
    let status: u16;
    x87!(
        "fld dword ptr [{value}]",
        "fcomp dword ptr [{zero}]",
        "fnstsw ax",
        "test ah, 0x41",
        "jne 2f",
        "fld dword ptr [{one}]",
        "jmp 3f",
        "2:",
        "fld dword ptr [{zero}]",
        "3:",
        "fnstsw ax",
        "fstp tbyte ptr [{result}]";
        value = in(reg) &raw const value,
        zero = in(reg) &raw const zero,
        one = in(reg) &raw const one,
        result = in(reg) &raw mut result,
        out("ax") status
    );
    (result, status)
}

/// Behavior.dll RVA 0x48460.
pub fn absolute(value: u32) -> (Real, u16) {
    let zero = 0.0_f32;
    let mut result = [0; 10];
    let status: u16;
    x87!(
        "fld dword ptr [{value}]",
        "fcomp dword ptr [{zero}]",
        "fnstsw ax",
        "test ah, 0x41",
        "jne 2f",
        "fld dword ptr [{value}]",
        "jmp 3f",
        "2:",
        "fld dword ptr [{value}]",
        "fchs",
        "3:",
        "fnstsw ax",
        "fstp tbyte ptr [{result}]";
        value = in(reg) &raw const value,
        zero = in(reg) &raw const zero,
        result = in(reg) &raw mut result,
        out("ax") status
    );
    (result, status)
}

/// Behavior.dll RVA 0x48490.
pub fn in_range(value: u32) -> (Real, u16) {
    let zero = 0.0_f32;
    let one = 1.0_f32;
    let mut result = [0; 10];
    let status: u16;
    x87!(
        "fld dword ptr [{value}]",
        "fcomp dword ptr [{zero}]",
        "fnstsw ax",
        "test ah, 1",
        "jne 2f",
        "fld dword ptr [{value}]",
        "fcomp dword ptr [{one}]",
        "fnstsw ax",
        "test ah, 0x41",
        "jp 2f",
        "fld dword ptr [{one}]",
        "jmp 3f",
        "2:",
        "fld dword ptr [{zero}]",
        "3:",
        "fnstsw ax",
        "fstp tbyte ptr [{result}]";
        value = in(reg) &raw const value,
        zero = in(reg) &raw const zero,
        one = in(reg) &raw const one,
        result = in(reg) &raw mut result,
        out("ax") status
    );
    (result, status)
}

/// Behavior.dll RVA 0x484d0.
pub fn exponential(value: u32) -> (Real, u16) {
    let mut result = [0; 10];
    let status: u16;
    x87!(
        "fld dword ptr [{value}]",
        "fldl2e",
        "fmulp st(1), st(0)",
        "fld st(0)",
        "frndint",
        "fxch st(1)",
        "fsub st(0), st(1)",
        "f2xm1",
        "fld1",
        "faddp st(1), st(0)",
        "fscale",
        "fstp st(1)",
        "fnstsw ax",
        "fstp tbyte ptr [{result}]";
        value = in(reg) &raw const value,
        result = in(reg) &raw mut result,
        out("ax") status
    );
    (result, status)
}

/// Behavior.dll RVA 0x484f0.
pub fn logarithm(value: u32) -> (Real, u16) {
    let zero = 0.0_f32;
    let mut result = [0; 10];
    let status: u16;
    x87!(
        "fld dword ptr [{value}]",
        "fcomp dword ptr [{zero}]",
        "fnstsw ax",
        "test ah, 0x41",
        "jne 2f",
        "fldln2",
        "fld dword ptr [{value}]",
        "fyl2x",
        "jmp 3f",
        "2:",
        "fld dword ptr [{zero}]",
        "3:",
        "fnstsw ax",
        "fstp tbyte ptr [{result}]";
        value = in(reg) &raw const value,
        zero = in(reg) &raw const zero,
        result = in(reg) &raw mut result,
        out("ax") status
    );
    (result, status)
}
