use crate::{fild64, fst32};

pub mod division;
pub mod math;
pub mod remainder;

/// ai.dll RVA 0x23c95. EDX, the caller's modified stack DWORD and x87 CW.
pub fn prepare_control_word(saved: u32) -> (u32, u32, u16) {
    let edx = (saved & 0x0300) | 0x007f;
    let stack = (saved & 0xffff) | (edx << 16);
    let mut control = 0_u16;
    x87!(
        "fldcw word ptr [{stack} + 2]",
        "fnstcw word ptr [{control}]";
        stack = in(reg) &raw const stack, control = in(reg) &raw mut control
    );
    (edx, stack, control)
}

/// ai.dll RVA 0x23d1e. Shared exit. POP EDX consumes the whole saved DWORD.
pub fn restore_control_word(saved: u32, active: u16) -> (u32, u16) {
    let mut control = 0_u16;
    x87!(
        "fldcw word ptr [{active}]",
        "cmp word ptr [{saved}], 0x027f",
        "je 2f",
        "fldcw word ptr [{saved}]",
        "2:",
        "fnstcw word ptr [{control}]";
        active = in(reg) &raw const active, saved = in(reg) &raw const saved,
        control = in(reg) &raw mut control
    );
    (saved, control)
}

/// ai.dll RVA 0x23c80. ST(0) and status before the caller pops the result.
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

/// ai.dll RVA 0x2b370. __allmul, EDX:EAX.
pub fn allmul(left: u64, right: u64) -> u64 {
    let a = left as u32;
    let b = right as u32;
    let ah = (left >> 32) as u32;
    let bh = (right >> 32) as u32;
    if ah | bh == 0 {
        return u64::from(a) * u64::from(b);
    }
    let cross = ah.wrapping_mul(b).wrapping_add(a.wrapping_mul(bh));
    let product = u64::from(a) * u64::from(b);
    let high = ((product >> 32) as u32).wrapping_add(cross);
    (u64::from(high) << 32) | u64::from(product as u32)
}

/// ai.dll RVA 0x32c20. __allshl, EDX:EAX and the final ECX.
pub fn allshl(value: u64, ecx: u32) -> (u64, u32) {
    let count = ecx as u8;
    if count >= 64 {
        return (0, ecx);
    }
    if count >= 32 {
        let high = value as u32;
        let ecx = ecx & !0xe0;
        return (u64::from(high << (ecx as u8)) << 32, ecx);
    }
    // SHLD EDX,EAX,CL followed by SHL EAX,CL.
    (value << count, ecx)
}

/// ai.dll RVA 0x5c70. Zero-extend each DWORD before signed FILD m64.
pub fn store_coordinates(record: &mut [u32; 3], x: u32, y: u32) {
    let x = fild64(i64::from(x));
    record[1] = fst32(x).to_bits();
    record[2] = fst32(fild64(i64::from(y))).to_bits();
}

/// ai.dll RVA 0x2b63e. ST(1) is present when returning to the immediate caller.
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
        // JMP at RVA 0x2b61a executes exp_zero at RVA 0x23b56.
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

/// ai.dll RVA 0x23b56. Replace ST(0) with positive zero.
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
