use core::mem::{offset_of, MaybeUninit};

use crate::{Real, X87Stack};

/// Behavior.dll RVA 0x55b46.
pub fn fprem_core(
    frame: &mut [u8; 48],
    stack: &mut X87Stack,
    control: &mut u16,
    eax: u32,
    edx: u32,
) -> u32 {
    // A single base register addresses the original constants and the saved environment.
    #[repr(C)]
    struct Scratch {
        lookup: [u8; 16],
        half: u64,
        large: Real,
        unscale: u64,
        edx: u32,
        environment: MaybeUninit<[u8; 28]>,
    }
    let mut scratch = Scratch {
        lookup: [0, 1, 0, 0, 4, 0, 0, 7, 0, 0, 10, 0, 0, 13, 0, 0],
        half: 0x3fe0000000000000,
        large: [0, 0, 0, 0, 0, 0, 0xff, 0xff, 0xfe, 0x7f],
        unscale: 0x3bf0000000000000,
        edx,
        environment: MaybeUninit::uninit(),
    };
    x87!(@stack stack, control;
        "mov eax, dword ptr [{frame} + 6]",
        "xor eax, 0x700",
        "test eax, 0x700",
        "jnz 8f",
        "shr eax, 11",
        "and eax, 15",
        "mov {temporary:e}, eax",
        "cmp byte ptr [{scratch} + {lookup} + {temporary}], 0",
        "je 8f",
        "mov eax, dword ptr [{frame} + 6]",
        "and eax, 0x7fff0000",
        "cmp eax, 0x7fff0000",
        "je 8f",
        "mov eax, dword ptr [{frame} + 30]",
        "and eax, 0x7fff0000",
        "jz 8f",
        "cmp eax, 0x7fff0000",
        "je 8f",
        "mov eax, dword ptr [{frame} + 28]",
        "add eax, eax",
        "jnz 8f",
        "mov eax, dword ptr [{frame} + 4]",
        "add eax, eax",
        "jnz 8f",
        // The first mask check makes the last doubling check fail.
        "mov eax, dword ptr [{frame} + 8]",
        "and eax, 0x7fff",
        "add eax, 63",
        "mov {temporary:e}, dword ptr [{frame} + 32]",
        "and {temporary:e}, 0x7fff",
        "sub {temporary:e}, eax",
        "ja 3f",
        // Reduce the dividend while the exponent difference is at least ten.
        "2:",
        "mov eax, dword ptr [{frame} + 8]",
        "and eax, 0x7fff",
        "add eax, 10",
        "mov {temporary:e}, dword ptr [{frame} + 32]",
        "and {temporary:e}, 0x7fff",
        "sub {temporary:e}, eax",
        "js 8f",
        "fld tbyte ptr [{frame} + 24]",
        "mov eax, dword ptr [{frame} + 8]",
        "mov {temporary:e}, dword ptr [{frame} + 32]",
        "and {temporary:e}, 0x7fff",
        "mov ecx, {temporary:e}",
        "sub {temporary:e}, eax",
        "and {temporary:e}, 7",
        "or {temporary:e}, 4",
        "sub ecx, {temporary:e}",
        "mov {temporary:e}, eax",
        "and {temporary:e}, 0x8000",
        "or ecx, {temporary:e}",
        "mov dword ptr [{frame} + 8], ecx",
        "fld tbyte ptr [{frame}]",
        "mov dword ptr [{frame} + 8], eax",
        "fxch st(1)",
        "fprem",
        "fstp tbyte ptr [{frame} + 24]",
        "fstp st(0)",
        "jmp 2b",
        // The large-exponent loop works on absolute values at extended precision.
        "3:",
        "test dword ptr [{scratch} + {saved_edx}], 2",
        "jnz 4f",
        "fld tbyte ptr [{frame}]",
        "fstp tbyte ptr [{frame} + 12]",
        "4:",
        "fnstcw word ptr [{frame} + 36]",
        "mov eax, dword ptr [{frame} + 36]",
        "or eax, 0x33f",
        "mov dword ptr [{frame} + 40], eax",
        "fldcw word ptr [{frame} + 40]",
        "mov eax, dword ptr [{frame} + 8]",
        "and eax, 0x7fff",
        "mov {temporary:e}, dword ptr [{frame} + 32]",
        "and {temporary:e}, 0x7fff",
        "sub {temporary:e}, eax",
        "and {temporary:e}, 63",
        "or {temporary:e}, 32",
        "add {temporary:e}, 1",
        "mov ecx, {temporary:e}",
        "mov eax, dword ptr [{frame} + 8]",
        "and eax, 0x8000",
        "mov {temporary:e}, dword ptr [{frame} + 32]",
        "and {temporary:e}, 0x7fff",
        "or {temporary:e}, eax",
        "mov dword ptr [{frame} + 8], {temporary:e}",
        "fld tbyte ptr [{frame}]",
        "fabs",
        "fld tbyte ptr [{frame} + 24]",
        "fabs",
        "5:",
        "fcom st(1)",
        "fnstsw ax",
        "and eax, 0x100",
        "jnz 6f",
        "fsub st(0), st(1)",
        "6:",
        "fxch st(1)",
        "fmul qword ptr [{scratch} + {half}]",
        "fxch st(1)",
        "sub ecx, 1",
        "jnz 5b",
        "mov {temporary:e}, dword ptr [{frame} + 32]",
        "fstp tbyte ptr [{frame} + 24]",
        "fstp st(0)",
        "fld tbyte ptr [{frame} + 12]",
        "fld tbyte ptr [{scratch} + {large}]",
        "fprem",
        "fstp st(0)",
        "fld tbyte ptr [{frame} + 24]",
        "fldcw word ptr [{frame} + 36]",
        "and {temporary:e}, 0x8000",
        "jz 9f",
        "fchs",
        "jmp 9f",
        // Load the two operands for the hardware remainder.
        "8:",
        "fld tbyte ptr [{frame}]",
        "fld tbyte ptr [{frame} + 24]",
        "fprem",
        "9:",
        "test dword ptr [{scratch} + {saved_edx}], 3",
        "jz 21f",
        "fnstsw word ptr [{frame} + 44]",
        "test dword ptr [{scratch} + {saved_edx}], 1",
        "jz 20f",
        "fnstcw word ptr [{frame} + 36]",
        "mov eax, dword ptr [{frame} + 36]",
        "or eax, 0x300",
        "mov dword ptr [{frame} + 40], eax",
        "fldcw word ptr [{frame} + 40]",
        "fmul qword ptr [{scratch} + {unscale}]",
        "fldcw word ptr [{frame} + 36]",
        // Restore the saved divisor and the FPREM condition bits.
        "20:",
        "mov eax, dword ptr [{frame} + 44]",
        "fxch st(1)",
        "fstp st(0)",
        "fld tbyte ptr [{frame} + 12]",
        "fxch st(1)",
        "and eax, 0x4300",
        "fnstenv [{scratch} + {environment}]",
        "and dword ptr [{scratch} + {environment} + 4], 0xbcff",
        "or dword ptr [{scratch} + {environment} + 4], eax",
        "fldenv [{scratch} + {environment}]",
        "21:";
        frame = in(reg) frame.as_mut_ptr(),
        scratch = in(reg) &raw mut scratch,
        lookup = const offset_of!(Scratch, lookup),
        half = const offset_of!(Scratch, half),
        large = const offset_of!(Scratch, large),
        unscale = const offset_of!(Scratch, unscale),
        saved_edx = const offset_of!(Scratch, edx),
        environment = const offset_of!(Scratch, environment),
        temporary = out(reg) _,
        out("eax") _,
        out("ecx") _
    );
    eax
}

/// Behavior.dll RVA 0x55d4c.
pub fn fprem_pair(
    frame: &mut [u8; 48],
    stack: &mut X87Stack,
    control: &mut u16,
    _eax: u32,
    _edx: u32,
) -> u32 {
    let mut edx: u32;
    x87!(@stack stack, control;
        "fstp tbyte ptr [{frame} + 24]",
        "fstp tbyte ptr [{frame}]",
        "xor edx, edx";
        frame = in(reg) frame.as_mut_ptr(),
        out("edx") edx
    );
    let eax = u32::from_le_bytes(frame[6..10].try_into().unwrap());
    if eax & 0x7fff0000 != 0 {
        return fprem_core(frame, stack, control, eax, edx);
    }

    x87!(@stack stack, control;
        "fld tbyte ptr [{frame}]",
        "fld tbyte ptr [{frame} + 24]";
        frame = in(reg) frame.as_mut_ptr()
    );
    let eax = u32::from_le_bytes(frame[..4].try_into().unwrap())
        | u32::from_le_bytes(frame[4..8].try_into().unwrap());
    if eax == 0 {
        x87!(@stack stack, control; "fprem";);
        return eax;
    }

    // Scale a denormal divisor and, for small enough exponents, the dividend.
    let scale = 0x43f0000000000000_u64;
    let eax: u32;
    x87!(@stack stack, control;
        "fxch st(1)",
        "fstp tbyte ptr [{frame} + 12]",
        "fld tbyte ptr [{frame}]",
        "fxch st(1)",
        "or edx, 2",
        "fnstcw word ptr [{frame} + 36]",
        "mov eax, dword ptr [{frame} + 36]",
        "or eax, 0x33f",
        "mov dword ptr [{frame} + 40], eax",
        "fldcw word ptr [{frame} + 40]",
        "mov eax, dword ptr [{frame} + 32]",
        "and eax, 0x7fff",
        "cmp eax, 0x7fbe",
        "ja 3f",
        "or edx, 1",
        "fmul qword ptr [{scale}]",
        "fstp tbyte ptr [{frame} + 24]",
        "fmul qword ptr [{scale}]",
        "fstp tbyte ptr [{frame}]",
        "jmp 4f",
        "3:",
        "fnstcw word ptr [{frame} + 36]",
        "mov eax, dword ptr [{frame} + 36]",
        "or eax, 0x300",
        "mov dword ptr [{frame} + 40], eax",
        "fldcw word ptr [{frame} + 40]",
        "fstp st(0)",
        "fmul qword ptr [{scale}]",
        "fstp tbyte ptr [{frame}]",
        "4:",
        "fldcw word ptr [{frame} + 36]";
        frame = in(reg) frame.as_mut_ptr(),
        scale = in(reg) &raw const scale,
        out("eax") eax,
        inout("edx") edx
    );
    fprem_core(frame, stack, control, eax, edx)
}

/// Behavior.dll RVA 0x55dfe.
pub fn fprem1_core(
    frame: &mut [u8; 48],
    stack: &mut X87Stack,
    control: &mut u16,
    eax: u32,
    edx: u32,
) -> u32 {
    // A single base register addresses the original constants and the saved environment.
    #[repr(C)]
    struct Scratch {
        lookup: [u8; 16],
        half: u64,
        large: Real,
        unscale: u64,
        edx: u32,
        environment: MaybeUninit<[u8; 28]>,
    }
    let mut scratch = Scratch {
        lookup: [0, 1, 0, 0, 4, 0, 0, 7, 0, 0, 10, 0, 0, 13, 0, 0],
        half: 0x3fe0000000000000,
        large: [0, 0, 0, 0, 0, 0, 0xff, 0xff, 0xfe, 0x7f],
        unscale: 0x3bf0000000000000,
        edx,
        environment: MaybeUninit::uninit(),
    };
    x87!(@stack stack, control;
        "mov eax, dword ptr [{frame} + 6]",
        "xor eax, 0x700",
        "test eax, 0x700",
        "jnz 8f",
        "shr eax, 11",
        "and eax, 15",
        "mov {temporary:e}, eax",
        "cmp byte ptr [{scratch} + {lookup} + {temporary}], 0",
        "je 8f",
        "mov eax, dword ptr [{frame} + 6]",
        "and eax, 0x7fff0000",
        "cmp eax, 0x7fff0000",
        "je 8f",
        "mov eax, dword ptr [{frame} + 30]",
        "and eax, 0x7fff0000",
        "jz 8f",
        "cmp eax, 0x7fff0000",
        "je 8f",
        "mov eax, dword ptr [{frame} + 28]",
        "add eax, eax",
        "jnz 8f",
        "mov eax, dword ptr [{frame} + 4]",
        "add eax, eax",
        "jnz 8f",
        // The first mask check makes the last doubling check fail.
        "mov eax, dword ptr [{frame} + 8]",
        "and eax, 0x7fff",
        "add eax, 63",
        "mov {temporary:e}, dword ptr [{frame} + 32]",
        "and {temporary:e}, 0x7fff",
        "sub {temporary:e}, eax",
        "ja 3f",
        // Reduce the dividend while the exponent difference is at least ten.
        "2:",
        "mov eax, dword ptr [{frame} + 8]",
        "and eax, 0x7fff",
        "add eax, 10",
        "mov {temporary:e}, dword ptr [{frame} + 32]",
        "and {temporary:e}, 0x7fff",
        "sub {temporary:e}, eax",
        "js 8f",
        "fld tbyte ptr [{frame} + 24]",
        "mov eax, dword ptr [{frame} + 8]",
        "mov {temporary:e}, dword ptr [{frame} + 32]",
        "and {temporary:e}, 0x7fff",
        "mov ecx, {temporary:e}",
        "sub {temporary:e}, eax",
        "and {temporary:e}, 7",
        "or {temporary:e}, 4",
        "sub ecx, {temporary:e}",
        "mov {temporary:e}, eax",
        "and {temporary:e}, 0x8000",
        "or ecx, {temporary:e}",
        "mov dword ptr [{frame} + 8], ecx",
        "fld tbyte ptr [{frame}]",
        "mov dword ptr [{frame} + 8], eax",
        "fxch st(1)",
        "fprem",
        "fstp tbyte ptr [{frame} + 24]",
        "fstp st(0)",
        "jmp 2b",
        // The large-exponent loop works on absolute values at extended precision.
        "3:",
        "test {temporary:e}, 2",
        "jnz 4f",
        "fld tbyte ptr [{frame}]",
        "fstp tbyte ptr [{frame} + 12]",
        "4:",
        "fnstcw word ptr [{frame} + 36]",
        "mov eax, dword ptr [{frame} + 36]",
        "or eax, 0x33f",
        "mov dword ptr [{frame} + 40], eax",
        "fldcw word ptr [{frame} + 40]",
        "mov eax, dword ptr [{frame} + 8]",
        "and eax, 0x7fff",
        "mov {temporary:e}, dword ptr [{frame} + 32]",
        "and {temporary:e}, 0x7fff",
        "sub {temporary:e}, eax",
        "and {temporary:e}, 63",
        "or {temporary:e}, 32",
        "add {temporary:e}, 1",
        "mov ecx, {temporary:e}",
        "mov eax, dword ptr [{frame} + 8]",
        "and eax, 0x8000",
        "mov {temporary:e}, dword ptr [{frame} + 32]",
        "and {temporary:e}, 0x7fff",
        "or {temporary:e}, eax",
        "mov dword ptr [{frame} + 8], {temporary:e}",
        "fld tbyte ptr [{frame}]",
        "fabs",
        "fld tbyte ptr [{frame} + 24]",
        "fabs",
        "5:",
        "fcom st(1)",
        "fnstsw ax",
        "and eax, 0x100",
        "jnz 6f",
        "fsub st(0), st(1)",
        "6:",
        "fxch st(1)",
        "fmul qword ptr [{scratch} + {half}]",
        "fxch st(1)",
        "sub ecx, 1",
        "jnz 5b",
        "mov {temporary:e}, dword ptr [{frame} + 32]",
        "fstp tbyte ptr [{frame} + 24]",
        "fstp st(0)",
        "fld tbyte ptr [{frame} + 12]",
        "fld tbyte ptr [{scratch} + {large}]",
        "fprem1",
        "fstp st(0)",
        "fld tbyte ptr [{frame} + 24]",
        "fldcw word ptr [{frame} + 36]",
        "and {temporary:e}, 0x8000",
        "jz 9f",
        "fchs",
        "jmp 9f",
        // Load the two operands for the hardware remainder.
        "8:",
        "fld tbyte ptr [{frame}]",
        "fld tbyte ptr [{frame} + 24]",
        "fprem1",
        "9:",
        "test dword ptr [{scratch} + {saved_edx}], 3",
        "jz 21f",
        "fnstsw word ptr [{frame} + 44]",
        "test dword ptr [{scratch} + {saved_edx}], 1",
        "jz 20f",
        "fnstcw word ptr [{frame} + 36]",
        "mov eax, dword ptr [{frame} + 36]",
        "or eax, 0x300",
        "mov dword ptr [{frame} + 40], eax",
        "fldcw word ptr [{frame} + 40]",
        "fmul qword ptr [{scratch} + {unscale}]",
        "fldcw word ptr [{frame} + 36]",
        // Restore the saved divisor and the FPREM condition bits.
        "20:",
        "mov eax, dword ptr [{frame} + 44]",
        "fxch st(1)",
        "fstp st(0)",
        "fld tbyte ptr [{frame} + 12]",
        "fxch st(1)",
        "and eax, 0x4300",
        "fnstenv [{scratch} + {environment}]",
        "and dword ptr [{scratch} + {environment} + 4], 0xbcff",
        "or dword ptr [{scratch} + {environment} + 4], eax",
        "fldenv [{scratch} + {environment}]",
        "21:";
        frame = in(reg) frame.as_mut_ptr(),
        scratch = in(reg) &raw mut scratch,
        lookup = const offset_of!(Scratch, lookup),
        half = const offset_of!(Scratch, half),
        large = const offset_of!(Scratch, large),
        unscale = const offset_of!(Scratch, unscale),
        saved_edx = const offset_of!(Scratch, edx),
        environment = const offset_of!(Scratch, environment),
        temporary = out(reg) _,
        out("eax") _,
        out("ecx") _
    );
    eax
}

/// Behavior.dll RVA 0x56004.
pub fn fprem1_pair(
    frame: &mut [u8; 48],
    stack: &mut X87Stack,
    control: &mut u16,
    _eax: u32,
    _edx: u32,
) -> u32 {
    let mut edx: u32;
    x87!(@stack stack, control;
        "fstp tbyte ptr [{frame} + 24]",
        "fstp tbyte ptr [{frame}]",
        "mov edx, 0";
        frame = in(reg) frame.as_mut_ptr(),
        out("edx") edx
    );
    let eax = u32::from_le_bytes(frame[6..10].try_into().unwrap());
    if eax & 0x7fff0000 != 0 {
        return fprem1_core(frame, stack, control, eax, edx);
    }

    x87!(@stack stack, control;
        "fld tbyte ptr [{frame}]",
        "fld tbyte ptr [{frame} + 24]";
        frame = in(reg) frame.as_mut_ptr()
    );
    let eax = u32::from_le_bytes(frame[..4].try_into().unwrap())
        | u32::from_le_bytes(frame[4..8].try_into().unwrap());
    if eax == 0 {
        x87!(@stack stack, control; "fprem";);
        return eax;
    }

    // Scale a denormal divisor and, for small enough exponents, the dividend.
    let scale = 0x43f0000000000000_u64;
    let eax: u32;
    x87!(@stack stack, control;
        "fxch st(1)",
        "fstp tbyte ptr [{frame} + 12]",
        "fld tbyte ptr [{frame}]",
        "fxch st(1)",
        "or edx, 2",
        "fnstcw word ptr [{frame} + 36]",
        "mov eax, dword ptr [{frame} + 36]",
        "or eax, 0x33f",
        "mov dword ptr [{frame} + 40], eax",
        "fldcw word ptr [{frame} + 40]",
        "mov eax, dword ptr [{frame} + 32]",
        "and eax, 0x7fff",
        "cmp eax, 0x7fbe",
        "ja 3f",
        "or edx, 1",
        "fmul qword ptr [{scale}]",
        "fstp tbyte ptr [{frame} + 24]",
        "fmul qword ptr [{scale}]",
        "fstp tbyte ptr [{frame}]",
        "jmp 4f",
        "3:",
        "fnstcw word ptr [{frame} + 36]",
        "mov eax, dword ptr [{frame} + 36]",
        "or eax, 0x300",
        "mov dword ptr [{frame} + 40], eax",
        "fldcw word ptr [{frame} + 40]",
        "fstp st(0)",
        "fmul qword ptr [{scale}]",
        "fstp tbyte ptr [{frame}]",
        "4:",
        "fldcw word ptr [{frame} + 36]";
        frame = in(reg) frame.as_mut_ptr(),
        scale = in(reg) &raw const scale,
        out("eax") eax,
        inout("edx") edx
    );
    fprem1_core(frame, stack, control, eax, edx)
}

/// Behavior.dll RVA 0x560b9.
pub fn fprem_call(
    frame: &mut [u8; 48],
    stack: &mut X87Stack,
    control: &mut u16,
    eax: u32,
    edx: u32,
) -> u32 {
    fprem_pair(frame, stack, control, eax, edx)
}

/// Behavior.dll RVA 0x560bf.
pub fn fprem1_call(
    frame: &mut [u8; 48],
    stack: &mut X87Stack,
    control: &mut u16,
    eax: u32,
    edx: u32,
) -> u32 {
    fprem1_pair(frame, stack, control, eax, edx)
}

/// Behavior.dll RVA 0x560c5.
pub fn fpatan(
    _frame: &mut [u8; 48],
    stack: &mut X87Stack,
    control: &mut u16,
    eax: u32,
    _edx: u32,
) -> u32 {
    x87!(@stack stack, control; "fpatan";);
    eax
}

/// Behavior.dll RVA 0x560c8.
pub fn fptan(
    _frame: &mut [u8; 48],
    stack: &mut X87Stack,
    control: &mut u16,
    eax: u32,
    _edx: u32,
) -> u32 {
    x87!(@stack stack, control; "fptan";);
    eax
}
