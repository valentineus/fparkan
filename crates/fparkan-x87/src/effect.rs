use crate::Real;

pub mod division;
pub mod remainder;

/// Effect.dll RVA 0x16420. ST(0) and status before the caller pops the result.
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

/// Effect.dll RVA 0x2680. Globals start at 0x23688. Returns EAX and ST(0).
pub fn random_offset(globals: &mut [u32; 3], width: f32) -> (u32, Real) {
    let word = globals[0];
    globals[2] = 0;
    let low = (word as u16).wrapping_shl(1) ^ (word >> 16) as u16;
    let high = ((word >> 17) as u16) ^ low;
    globals[0] = u32::from(low) | (u32::from(high) << 16);

    // Width, constants at RVAs 0x1e248 and 0x1e21c, then the FILD operand.
    let args = [width.to_bits(), 0x3780_0000, 0x3f00_0000, u32::from(high)];
    let mut offset = [0; 10];
    // The first product passes through global f32 storage even for subnormals.
    x87!(
        "fld dword ptr [{args}]",
        "fmul dword ptr [{args} + 4]",
        "fstp dword ptr [{scale}]",
        "fild dword ptr [{args} + 12]",
        "fmul dword ptr [{scale}]",
        "fld dword ptr [{args}]",
        "fmul dword ptr [{args} + 8]",
        "fsubp st(1), st(0)",
        "fstp tbyte ptr [{offset}]";
        args = in(reg) args.as_ptr(),
        scale = in(reg) &raw mut globals[1],
        offset = in(reg) &raw mut offset
    );
    (u32::from(high), offset)
}

/// Effect.dll RVA 0x1613e. ST(1) is present when returning to the immediate caller.
pub fn exp_fraction(
    value: crate::Real,
    ch: u8,
    dl: &mut u8,
    frame: &mut [u8; 24],
) -> (crate::Real, Option<crate::Real>, u16) {
    let comparison_limit: crate::Real = [0, 0, 0, 0, 0, 0, 0xff, 0xff, 0x0d, 0x40];
    let infinity: crate::Real = [0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x7f];
    let mut operands = [value, comparison_limit, infinity];
    // DH carries the original CH on entry and the return path on exit.
    let registers = u16::from_le_bytes([*dl, ch]);
    let exit_registers: u16;
    let status: u16;
    x87!(
        "fld tbyte ptr [{operands}]",
        "fld st(0)",
        "fabs",
        "fld tbyte ptr [{operands} + 10]",
        "fcompp",
        "fwait",
        "fnstsw word ptr [{frame}]",
        "fwait",
        "test byte ptr [{frame} + 1], 0x41",
        "jnz 2f",
        "fld st(0)",
        "frndint",
        "ftst",
        "fwait",
        "fnstsw word ptr [{frame}]",
        "fwait",
        "mov dl, byte ptr [{frame} + 1]",
        "fxch st(1)",
        "fsub st(0), st(1)",
        "ftst",
        "fwait",
        "fnstsw word ptr [{frame}]",
        "fabs",
        "f2xm1",
        "fnstsw ax",
        "fstp tbyte ptr [{operands}]",
        "fstp tbyte ptr [{operands} + 10]",
        "mov dh, 0",
        "jmp 5f",
        "2:",
        // POP EAX discards the internal return address in the original.
        "ftst",
        "fwait",
        "fnstsw word ptr [{frame}]",
        "fwait",
        "test byte ptr [{frame} + 1], 1",
        "jnz 3f",
        "fstp st(0)",
        "fld tbyte ptr [{operands} + 20]",
        "test dh, dh",
        "jz 4f",
        "fchs",
        "jmp 4f",
        "3:",
        "mov byte ptr [{frame} + 16], 4",
        // JMP at RVA 0x1611a executes exp_zero at RVA 0x162f6.
        "fstp st(0)",
        "fldz",
        "4:",
        "fnstsw ax",
        "fstp tbyte ptr [{operands}]",
        "mov dh, 1",
        "5:";
        operands = in(reg) operands.as_mut_ptr(),
        frame = in(reg) frame.as_mut_ptr(),
        inout("dx") registers => exit_registers,
        out("ax") status
    );
    let [exit_dl, outer_return] = exit_registers.to_le_bytes();
    *dl = exit_dl;
    (
        operands[0],
        (outer_return == 0).then_some(operands[1]),
        status,
    )
}

/// Effect.dll RVA 0x162f6. Replace ST(0) with positive zero.
pub fn exp_zero(value: crate::Real) -> (crate::Real, u16) {
    let mut result = value;
    let status: u16;
    x87!(
        "fld tbyte ptr [{result}]",
        "fstp st(0)",
        "fldz",
        "fnstsw ax",
        "fstp tbyte ptr [{result}]";
        result = in(reg) result.as_mut_ptr(), out("ax") status
    );
    (result, status)
}
