/// Behavior.dll RVA 0x1f150.
pub fn signed_curve(fields: &[u32; 5], arg: u32) -> (crate::Real, u16) {
    let mut stack = crate::X87Stack::EMPTY;
    signed_curve_on_stack(&mut stack, fields, arg);
    let status = stack.status;
    (stack.st[0], status)
}

/// The same entry with its result left in ST(0) for the movement caller.
pub(crate) fn signed_curve_on_stack(stack: &mut crate::X87Stack, fields: &[u32; 5], arg: u32) {
    let input = [arg, 0];
    let mut negated_limits = [0_u32; 2];
    x87!(@stack stack;
        "fld dword ptr [{fields} + 4]",
        "fchs",
        "fstp dword ptr [{negated_limits}]",
        "fld dword ptr [{input}]",
        "fcomp dword ptr [{negated_limits}]",
        "fnstsw ax",
        "test ax, 0x100",
        "jnz 2f",
        "fld dword ptr [{input}]",
        "fcomp dword ptr [{fields} + 4]",
        "fnstsw ax",
        "test ah, 0x41",
        "jnp 5f",
        "2:",
        "fld dword ptr [{input}]",
        "fcomp dword ptr [{fields} + 8]",
        "fnstsw ax",
        "test ax, 0x100",
        "jnz 3f",
        "fld dword ptr [{fields} + 16]",
        "jmp 6f",
        "3:",
        "fld dword ptr [{fields} + 8]",
        "fchs",
        "fstp dword ptr [{negated_limits} + 4]",
        "fld dword ptr [{input}]",
        "fcomp dword ptr [{negated_limits} + 4]",
        "fnstsw ax",
        "test ah, 0x41",
        "jp 4f",
        "fld dword ptr [{fields} + 16]",
        "fchs",
        "jmp 6f",
        "4:",
        "fld dword ptr [{input}]",
        "fcomp dword ptr [{fields} + 4]",
        "fnstsw ax",
        "test ax, 0x100",
        "jz 7f",
        "fld dword ptr [{input}]",
        "fcomp dword ptr [{negated_limits}]",
        "fnstsw ax",
        "test ah, 0x41",
        "jp 5f",
        "fld dword ptr [{fields} + 12]",
        "fchs",
        "fld dword ptr [{fields} + 16]",
        "fchs",
        "fsub st(0), st(1)",
        "fld dword ptr [{input}]",
        "fsub dword ptr [{negated_limits}]",
        "fmulp st(1), st(0)",
        "fld dword ptr [{negated_limits} + 4]",
        "fsub dword ptr [{negated_limits}]",
        "fdivp st(1), st(0)",
        "faddp st(1), st(0)",
        "jmp 6f",
        "7:",
        "fld dword ptr [{fields} + 16]",
        "fsub dword ptr [{fields} + 12]",
        "fld dword ptr [{input}]",
        "fsub dword ptr [{fields} + 4]",
        "fmulp st(1), st(0)",
        "fld dword ptr [{fields} + 8]",
        "fsub dword ptr [{fields} + 4]",
        "fdivp st(1), st(0)",
        "fadd dword ptr [{fields} + 12]",
        "jmp 6f",
        "5:",
        "fld dword ptr [{input} + 4]",
        "6:",
        "nop";
        fields = in(reg) fields.as_ptr(), input = in(reg) input.as_ptr(),
        negated_limits = in(reg) negated_limits.as_mut_ptr(), out("eax") _
    );
}

/// Behavior.dll RVA 0x1f680.
pub fn magnitude_ac(object: &[u32; 57], arg: u32) -> (crate::Real, u16) {
    let input = [arg, 0];
    let mut value = [0; 10];
    let status: u16;
    x87!(
        "fld dword ptr [{input}]",
        "fcomp dword ptr [{input} + 4]",
        "fld dword ptr [{input}]",
        "fnstsw ax",
        "test ax, 0x4100",
        "jz 2f",
        "fchs",
        "2:",
        "fcom dword ptr [{object} + 0xac]",
        "fnstsw ax",
        "test ah, 0x41",
        "jp 3f",
        "fstp st(0)",
        "fld dword ptr [{object} + 0xb8]",
        "jmp 5f",
        "3:",
        "fcom dword ptr [{object} + 0xb0]",
        "fnstsw ax",
        "test ax, 0x100",
        "jnz 4f",
        "fstp st(0)",
        "fld dword ptr [{object} + 0xb4]",
        "jmp 5f",
        "4:",
        "fld dword ptr [{object} + 0xb4]",
        "fsub dword ptr [{object} + 0xb8]",
        "fxch st(1)",
        "fsub dword ptr [{object} + 0xac]",
        "fmulp st(1), st(0)",
        "fld dword ptr [{object} + 0xb0]",
        "fsub dword ptr [{object} + 0xac]",
        "fdivp st(1), st(0)",
        "fadd dword ptr [{object} + 0xb8]",
        "5:",
        "fnstsw ax",
        "fstp tbyte ptr [{value}]";
        object = in(reg) object.as_ptr(), input = in(reg) input.as_ptr(),
        value = in(reg) &raw mut value, out("ax") status
    );
    (value, status)
}

/// Behavior.dll RVA 0x1f700.
pub fn magnitude_c0(object: &[u32; 57], arg: u32) -> (crate::Real, u16) {
    let input = [arg, 0];
    let mut value = [0; 10];
    let status: u16;
    x87!(
        "fld dword ptr [{input}]",
        "fcomp dword ptr [{input} + 4]",
        "fld dword ptr [{input}]",
        "fnstsw ax",
        "test ax, 0x4100",
        "jz 2f",
        "fchs",
        "2:",
        "fcom dword ptr [{object} + 0xc0]",
        "fnstsw ax",
        "test ah, 0x41",
        "jp 3f",
        "fstp st(0)",
        "fld dword ptr [{object} + 0xcc]",
        "jmp 5f",
        "3:",
        "fcom dword ptr [{object} + 0xc4]",
        "fnstsw ax",
        "test ax, 0x100",
        "jnz 4f",
        "fstp st(0)",
        "fld dword ptr [{object} + 0xc8]",
        "jmp 5f",
        "4:",
        "fld dword ptr [{object} + 0xc8]",
        "fsub dword ptr [{object} + 0xcc]",
        "fxch st(1)",
        "fsub dword ptr [{object} + 0xc0]",
        "fmulp st(1), st(0)",
        "fld dword ptr [{object} + 0xc4]",
        "fsub dword ptr [{object} + 0xc0]",
        "fdivp st(1), st(0)",
        "fadd dword ptr [{object} + 0xcc]",
        "5:",
        "fnstsw ax",
        "fstp tbyte ptr [{value}]";
        object = in(reg) object.as_ptr(), input = in(reg) input.as_ptr(),
        value = in(reg) &raw mut value, out("ax") status
    );
    (value, status)
}
