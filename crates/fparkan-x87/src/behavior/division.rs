use crate::X87Stack;

/// Behavior.dll RVA 0x55340. Leaves the quotient on the x87 stack and returns EAX.
pub fn fdiv_core(frame: &mut [u8; 44], stack: &mut X87Stack) -> u32 {
    let constants = [
        u32::from_le_bytes([0, 1, 0, 0]),
        u32::from_le_bytes([4, 0, 0, 7]),
        u32::from_le_bytes([0, 0, 10, 0]),
        u32::from_le_bytes([0, 13, 0, 0]),
        0x3f880000,
        0x3f700000,
        0x5f000000,
    ];
    let eax: u32;
    x87!(@stack stack;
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
        "22:";
        frame = in(reg) frame.as_mut_ptr(),
        constants = in(reg) constants.as_ptr(),
        index = out(reg) _,
        out("eax") eax
    );
    eax
}

/// Behavior.dll RVA 0x558f6.
pub fn fdiv_pair(frame: &mut [u8; 44], stack: &mut X87Stack, _eax: u32) -> u32 {
    x87!(@stack stack;
        "fstp tbyte ptr [{frame}]",
        "fstp tbyte ptr [{frame} + 12]";
        frame = in(reg) frame.as_mut_ptr()
    );
    fdiv_core(frame, stack)
}

/// Behavior.dll RVA 0x55909.
pub fn fdiv_reverse(frame: &mut [u8; 44], stack: &mut X87Stack, _eax: u32) -> u32 {
    x87!(@stack stack;
        "fstp tbyte ptr [{frame} + 12]",
        "fstp tbyte ptr [{frame}]";
        frame = in(reg) frame.as_mut_ptr()
    );
    fdiv_core(frame, stack)
}

/// Behavior.dll RVA 0x55b1c.
pub fn fdiv_save(frame: &mut [u8; 44], stack: &mut X87Stack, eax: u32) -> u32 {
    x87!(@stack stack;
        "fstp tbyte ptr [{frame}]",
        "fstp tbyte ptr [{frame} + 12]";
        frame = in(reg) frame.as_mut_ptr()
    );
    fdiv_core(frame, stack);
    eax
}

/// Behavior.dll RVA 0x55b31.
pub fn fdiv_reverse_save(frame: &mut [u8; 44], stack: &mut X87Stack, eax: u32) -> u32 {
    x87!(@stack stack;
        "fstp tbyte ptr [{frame} + 12]",
        "fstp tbyte ptr [{frame}]";
        frame = in(reg) frame.as_mut_ptr()
    );
    fdiv_core(frame, stack);
    eax
}

/// Behavior.dll RVA 0x55457. Returns EAX and, for INT 6, the exception code and its offset from entry.
pub fn fdiv_dispatch(
    frame: &mut [u8; 44],
    stack: &mut X87Stack,
    eax: u32,
) -> (u32, Option<(u32, u32)>) {
    let index = eax & 63;
    let operation = index & 7;
    let register = index >> 3;

    if matches!(operation, 1 | 3) {
        let offsets = [
            [0x16, 0x21],
            [0x5a, 0x75],
            [0xea, 0x109],
            [0x18e, 0x1ad],
            [0x232, 0x251],
            [0x2d6, 0x2f5],
            [0x37a, 0x399],
            [0x41e, 0x43d],
        ];
        // The oracle's restore and save also expand tags on the fault path.
        x87!(@stack stack; ;);
        return (
            index,
            Some((
                0xc0000005,
                offsets[register as usize][(operation >> 1) as usize],
            )),
        );
    }

    if register == 0 {
        match operation {
            0 | 4 => x87!(@stack stack; ".byte 0xd8, 0xf0";), // FDIV ST(0), ST(0)
            2 | 6 => x87!(@stack stack; ".byte 0xd8, 0xf8";), // FDIVR ST(0), ST(0)
            5 => x87!(@stack stack; ".byte 0xde, 0xf8";),     // FDIVP ST(0), ST(0)
            7 => x87!(@stack stack; ".byte 0xde, 0xf0";),     // FDIVRP ST(0), ST(0)
            _ => unreachable!(),
        }
        return (index, None);
    }

    macro_rules! indexed_ops {
        (@emit $n:literal; $($instruction:literal),+; $($first:tt $($rest:tt)*)?) => {
            x87!(@stack stack; $($instruction),+; n = const $n $(, $first $($rest)*)?)
        };
        ($($instruction:literal),+; $($operand:tt)*) => {
            match register {
                1 => indexed_ops!(@emit 1; $($instruction),+; $($operand)*),
                2 => indexed_ops!(@emit 2; $($instruction),+; $($operand)*),
                3 => indexed_ops!(@emit 3; $($instruction),+; $($operand)*),
                4 => indexed_ops!(@emit 4; $($instruction),+; $($operand)*),
                5 => indexed_ops!(@emit 5; $($instruction),+; $($operand)*),
                6 => indexed_ops!(@emit 6; $($instruction),+; $($operand)*),
                7 => indexed_ops!(@emit 7; $($instruction),+; $($operand)*),
                _ => unreachable!(),
            }
        };
    }

    // D9 C8+i is FXCH ST(i). The n=1 entries omit each FXCH ST(n-1).
    let eax = match operation {
        0 => {
            indexed_ops!(
                "fstp tbyte ptr [{frame} + 12]",
                ".if {n} > 1", ".byte 0xd9, 0xc7 + {n}", ".endif",
                "fld st(0)",
                "fstp tbyte ptr [{frame}]",
                "fstp tbyte ptr [{frame} + 32]";
                frame = in(reg) frame.as_mut_ptr()
            );
            let eax = fdiv_core(frame, stack);
            indexed_ops!(
                ".if {n} > 1", ".byte 0xd9, 0xc7 + {n}", ".endif",
                "fld tbyte ptr [{frame} + 32]",
                "fxch st({n})";
                frame = in(reg) frame.as_mut_ptr()
            );
            eax
        }
        2 => {
            indexed_ops!(
                "fstp tbyte ptr [{frame}]",
                ".if {n} > 1", ".byte 0xd9, 0xc7 + {n}", ".endif",
                "fstp tbyte ptr [{frame} + 12]";
                frame = in(reg) frame.as_mut_ptr()
            );
            let eax = fdiv_core(frame, stack);
            indexed_ops!(
                ".if {n} > 1", ".byte 0xd9, 0xc7 + {n}", ".endif",
                "fld tbyte ptr [{frame} + 12]",
                "fxch st({n})";
                frame = in(reg) frame.as_mut_ptr()
            );
            eax
        }
        4 => {
            indexed_ops!(
                "fxch st({n})",
                "fstp tbyte ptr [{frame} + 12]",
                ".if {n} > 1", ".byte 0xd9, 0xc7 + {n}", ".endif",
                "fld st(0)",
                "fstp tbyte ptr [{frame}]",
                "fstp tbyte ptr [{frame} + 32]";
                frame = in(reg) frame.as_mut_ptr()
            );
            let eax = fdiv_core(frame, stack);
            indexed_ops!(
                ".if {n} > 1", ".byte 0xd9, 0xc7 + {n}", ".endif",
                "fld tbyte ptr [{frame} + 32]";
                frame = in(reg) frame.as_mut_ptr()
            );
            eax
        }
        5 => {
            indexed_ops!(
                "fstp tbyte ptr [{frame}]",
                ".if {n} > 1", ".byte 0xd9, 0xc7 + {n}", ".endif",
                "fstp tbyte ptr [{frame} + 12]";
                frame = in(reg) frame.as_mut_ptr()
            );
            let eax = fdiv_core(frame, stack);
            if register > 1 {
                indexed_ops!(".byte 0xd9, 0xc7 + {n}";);
            }
            eax
        }
        6 => {
            indexed_ops!(
                "fstp tbyte ptr [{frame} + 12]",
                ".if {n} > 1", ".byte 0xd9, 0xc7 + {n}", ".endif",
                "fstp tbyte ptr [{frame}]";
                frame = in(reg) frame.as_mut_ptr()
            );
            let eax = fdiv_core(frame, stack);
            indexed_ops!(
                ".if {n} > 1", ".byte 0xd9, 0xc7 + {n}", ".endif",
                "fld tbyte ptr [{frame} + 12]";
                frame = in(reg) frame.as_mut_ptr()
            );
            eax
        }
        7 => {
            indexed_ops!(
                "fstp tbyte ptr [{frame} + 12]",
                ".if {n} > 1", ".byte 0xd9, 0xc7 + {n}", ".endif",
                "fstp tbyte ptr [{frame}]";
                frame = in(reg) frame.as_mut_ptr()
            );
            let eax = fdiv_core(frame, stack);
            if register > 1 {
                indexed_ops!(".byte 0xd9, 0xc7 + {n}";);
            }
            eax
        }
        _ => unreachable!(),
    };
    (eax, None)
}

/// Behavior.dll RVA 0x5591c. Returns the saved EAX and operand cleanup in bytes.
pub fn fdiv_m32(
    frame: &mut [u8; 44],
    spill: &mut [u8; 12],
    stack: &mut X87Stack,
    eax: u32,
    operand: &[u8; 8],
) -> (u32, u32) {
    let exponent = u32::from_le_bytes(operand[..4].try_into().unwrap()) & 0x7f80_0000;
    if exponent == 0x7f80_0000 {
        x87!(@stack stack;
            "fdiv dword ptr [{arg}]";
            arg = in(reg) operand.as_ptr()
        );
        return (eax, 4);
    }

    let top = u32::from(stack.status & 0x3800);
    if top != 0 {
        x87!(@stack stack;
            "fld dword ptr [{arg}]";
            arg = in(reg) operand.as_ptr()
        );
        fdiv_pair(frame, stack, top);
    } else {
        x87!(@stack stack;
            "fxch st(1)",
            "fstp tbyte ptr [{saved}]",
            "fld dword ptr [{arg}]";
            arg = in(reg) operand.as_ptr(),
            saved = in(reg) spill.as_mut_ptr()
        );
        fdiv_pair(frame, stack, top);
        x87!(@stack stack;
            "fld tbyte ptr [{saved}]",
            "fxch st(1)";
            saved = in(reg) spill.as_ptr()
        );
    }
    (eax, 4)
}

/// Behavior.dll RVA 0x55968. Returns the saved EAX and operand cleanup in bytes.
pub fn fdiv_m64(
    frame: &mut [u8; 44],
    spill: &mut [u8; 12],
    stack: &mut X87Stack,
    eax: u32,
    operand: &[u8; 8],
) -> (u32, u32) {
    let exponent = u32::from_le_bytes(operand[4..].try_into().unwrap()) & 0x7ff0_0000;
    if exponent == 0x7ff0_0000 {
        x87!(@stack stack;
            "fdiv qword ptr [{arg}]";
            arg = in(reg) operand.as_ptr()
        );
        return (eax, 8);
    }

    let top = u32::from(stack.status & 0x3800);
    if top != 0 {
        x87!(@stack stack;
            "fld qword ptr [{arg}]";
            arg = in(reg) operand.as_ptr()
        );
        fdiv_pair(frame, stack, top);
    } else {
        x87!(@stack stack;
            "fxch st(1)",
            "fstp tbyte ptr [{saved}]",
            "fld qword ptr [{arg}]";
            arg = in(reg) operand.as_ptr(),
            saved = in(reg) spill.as_mut_ptr()
        );
        fdiv_pair(frame, stack, top);
        x87!(@stack stack;
            "fld tbyte ptr [{saved}]",
            "fxch st(1)";
            saved = in(reg) spill.as_ptr()
        );
    }
    (eax, 8)
}

/// Behavior.dll RVA 0x559b4. Returns the saved EAX and operand cleanup in bytes.
pub fn fidiv_m16(
    frame: &mut [u8; 44],
    spill: &mut [u8; 12],
    stack: &mut X87Stack,
    eax: u32,
    operand: &[u8; 8],
) -> (u32, u32) {
    let top = u32::from(stack.status & 0x3800);
    if top != 0 {
        x87!(@stack stack;
            "fild word ptr [{arg}]";
            arg = in(reg) operand.as_ptr()
        );
        fdiv_pair(frame, stack, top);
    } else {
        x87!(@stack stack;
            "fxch st(1)",
            "fstp tbyte ptr [{saved}]",
            "fild word ptr [{arg}]";
            arg = in(reg) operand.as_ptr(),
            saved = in(reg) spill.as_mut_ptr()
        );
        fdiv_pair(frame, stack, top);
        x87!(@stack stack;
            "fld tbyte ptr [{saved}]",
            "fxch st(1)";
            saved = in(reg) spill.as_ptr()
        );
    }
    (eax, 4)
}

/// Behavior.dll RVA 0x559e8. Returns the saved EAX and operand cleanup in bytes.
pub fn fidiv_m32(
    frame: &mut [u8; 44],
    spill: &mut [u8; 12],
    stack: &mut X87Stack,
    eax: u32,
    operand: &[u8; 8],
) -> (u32, u32) {
    let top = u32::from(stack.status & 0x3800);
    if top != 0 {
        x87!(@stack stack;
            "fild dword ptr [{arg}]";
            arg = in(reg) operand.as_ptr()
        );
        fdiv_pair(frame, stack, top);
    } else {
        x87!(@stack stack;
            "fxch st(1)",
            "fstp tbyte ptr [{saved}]",
            "fild dword ptr [{arg}]";
            arg = in(reg) operand.as_ptr(),
            saved = in(reg) spill.as_mut_ptr()
        );
        fdiv_pair(frame, stack, top);
        x87!(@stack stack;
            "fld tbyte ptr [{saved}]",
            "fxch st(1)";
            saved = in(reg) spill.as_ptr()
        );
    }
    (eax, 4)
}

/// Behavior.dll RVA 0x55a1c. Returns the saved EAX and operand cleanup in bytes.
pub fn fdivr_m32(
    frame: &mut [u8; 44],
    spill: &mut [u8; 12],
    stack: &mut X87Stack,
    eax: u32,
    operand: &[u8; 8],
) -> (u32, u32) {
    let exponent = u32::from_le_bytes(operand[..4].try_into().unwrap()) & 0x7f80_0000;
    if exponent == 0x7f80_0000 {
        x87!(@stack stack;
            "fdivr dword ptr [{arg}]";
            arg = in(reg) operand.as_ptr()
        );
        return (eax, 4);
    }

    let top = u32::from(stack.status & 0x3800);
    if top != 0 {
        x87!(@stack stack;
            "fld dword ptr [{arg}]";
            arg = in(reg) operand.as_ptr()
        );
        fdiv_reverse(frame, stack, top);
    } else {
        x87!(@stack stack;
            "fxch st(1)",
            "fstp tbyte ptr [{saved}]",
            "fld dword ptr [{arg}]";
            arg = in(reg) operand.as_ptr(),
            saved = in(reg) spill.as_mut_ptr()
        );
        fdiv_reverse(frame, stack, top);
        x87!(@stack stack;
            "fld tbyte ptr [{saved}]",
            "fxch st(1)";
            saved = in(reg) spill.as_ptr()
        );
    }
    (eax, 4)
}

/// Behavior.dll RVA 0x55a68. Returns the saved EAX and operand cleanup in bytes.
pub fn fdivr_m64(
    frame: &mut [u8; 44],
    spill: &mut [u8; 12],
    stack: &mut X87Stack,
    eax: u32,
    operand: &[u8; 8],
) -> (u32, u32) {
    let exponent = u32::from_le_bytes(operand[4..].try_into().unwrap()) & 0x7ff0_0000;
    if exponent == 0x7ff0_0000 {
        x87!(@stack stack;
            "fdivr qword ptr [{arg}]";
            arg = in(reg) operand.as_ptr()
        );
        return (eax, 8);
    }

    let top = u32::from(stack.status & 0x3800);
    if top != 0 {
        x87!(@stack stack;
            "fld qword ptr [{arg}]";
            arg = in(reg) operand.as_ptr()
        );
        fdiv_reverse(frame, stack, top);
    } else {
        x87!(@stack stack;
            "fxch st(1)",
            "fstp tbyte ptr [{saved}]",
            "fld qword ptr [{arg}]";
            arg = in(reg) operand.as_ptr(),
            saved = in(reg) spill.as_mut_ptr()
        );
        fdiv_reverse(frame, stack, top);
        x87!(@stack stack;
            "fld tbyte ptr [{saved}]",
            "fxch st(1)";
            saved = in(reg) spill.as_ptr()
        );
    }
    (eax, 8)
}

/// Behavior.dll RVA 0x55ab4. Returns the saved EAX and operand cleanup in bytes.
pub fn fidivr_m16(
    frame: &mut [u8; 44],
    spill: &mut [u8; 12],
    stack: &mut X87Stack,
    eax: u32,
    operand: &[u8; 8],
) -> (u32, u32) {
    let top = u32::from(stack.status & 0x3800);
    if top != 0 {
        x87!(@stack stack;
            "fild word ptr [{arg}]";
            arg = in(reg) operand.as_ptr()
        );
        fdiv_reverse(frame, stack, top);
    } else {
        x87!(@stack stack;
            "fxch st(1)",
            "fstp tbyte ptr [{saved}]",
            "fild word ptr [{arg}]";
            arg = in(reg) operand.as_ptr(),
            saved = in(reg) spill.as_mut_ptr()
        );
        fdiv_reverse(frame, stack, top);
        x87!(@stack stack;
            "fld tbyte ptr [{saved}]",
            "fxch st(1)";
            saved = in(reg) spill.as_ptr()
        );
    }
    (eax, 4)
}

/// Behavior.dll RVA 0x55ae8. Returns the saved EAX and operand cleanup in bytes.
pub fn fidivr_m32(
    frame: &mut [u8; 44],
    spill: &mut [u8; 12],
    stack: &mut X87Stack,
    eax: u32,
    operand: &[u8; 8],
) -> (u32, u32) {
    let top = u32::from(stack.status & 0x3800);
    if top != 0 {
        x87!(@stack stack;
            "fild dword ptr [{arg}]";
            arg = in(reg) operand.as_ptr()
        );
        fdiv_reverse(frame, stack, top);
    } else {
        x87!(@stack stack;
            "fxch st(1)",
            "fstp tbyte ptr [{saved}]",
            "fild dword ptr [{arg}]";
            arg = in(reg) operand.as_ptr(),
            saved = in(reg) spill.as_mut_ptr()
        );
        fdiv_reverse(frame, stack, top);
        x87!(@stack stack;
            "fld tbyte ptr [{saved}]",
            "fxch st(1)";
            saved = in(reg) spill.as_ptr()
        );
    }
    (eax, 4)
}
