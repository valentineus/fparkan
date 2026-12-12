use core::mem::offset_of;

/// World3D.dll RVA 0x1c970. __allmul, EDX:EAX.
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

/// World3D.dll RVA 0x1e6a0. __allshl, EDX:EAX and the final ECX.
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

/// World3D.dll RVA 0x3030. Each buffer starts one DWORD before the material.
/// Returns EAX and the final x87 status word. The fraction is raw binary32.
pub fn interpolate_material(
    left: &[u32; 18],
    right: &[u32; 18],
    fraction: u32,
    output: &mut [u32; 18],
    mask: u32,
) -> (u32, u16) {
    #[repr(C)]
    struct Operands {
        right: *const u32,
        fraction: u32,
        mask: u32,
        status: u16,
    }

    let mut operands = Operands {
        right: right.as_ptr(),
        fraction,
        mask,
        status: 0,
    };
    let result: usize;

    // Each material displacement addresses a complete word within the array.
    // Keep the right pointer in memory so the pointer and integer copies can
    // share a register on x86. Every path reaches the status store and FXRSTOR.
    x87!(
        "test byte ptr [{operands} + {mask}], 2",
        "jz 2f",
        "mov {scratch}, [{operands} + {right}]",
        "fld dword ptr [{scratch} + 4]",
        "fsub dword ptr [{left} + 4]",
        "fmul dword ptr [{operands} + {fraction}]",
        "fadd dword ptr [{left} + 4]",
        "fstp dword ptr [{output} + 4]",
        "fld dword ptr [{scratch} + 8]",
        "fsub dword ptr [{left} + 8]",
        "fmul dword ptr [{operands} + {fraction}]",
        "fadd dword ptr [{left} + 8]",
        "fstp dword ptr [{output} + 8]",
        "fld dword ptr [{scratch} + 12]",
        "fsub dword ptr [{left} + 12]",
        "fmul dword ptr [{operands} + {fraction}]",
        "fadd dword ptr [{left} + 12]",
        "fstp dword ptr [{output} + 12]",
        "jmp 3f",
        "2:",
        "mov {scratch:e}, dword ptr [{left} + 4]",
        "mov dword ptr [{output} + 4], {scratch:e}",
        "mov {scratch:e}, dword ptr [{left} + 8]",
        "mov dword ptr [{output} + 8], {scratch:e}",
        "mov {scratch:e}, dword ptr [{left} + 12]",
        "mov dword ptr [{output} + 12], {scratch:e}",
        "3:",
        "test byte ptr [{operands} + {mask}], 1",
        "jz 4f",
        "mov {scratch}, [{operands} + {right}]",
        "fld dword ptr [{scratch} + 20]",
        "fsub dword ptr [{left} + 20]",
        "fmul dword ptr [{operands} + {fraction}]",
        "fadd dword ptr [{left} + 20]",
        "fstp dword ptr [{output} + 20]",
        "fld dword ptr [{scratch} + 24]",
        "fsub dword ptr [{left} + 24]",
        "fmul dword ptr [{operands} + {fraction}]",
        "fadd dword ptr [{left} + 24]",
        "fstp dword ptr [{output} + 24]",
        "fld dword ptr [{scratch} + 28]",
        "fsub dword ptr [{left} + 28]",
        "fmul dword ptr [{operands} + {fraction}]",
        "fadd dword ptr [{left} + 28]",
        "fstp dword ptr [{output} + 28]",
        "jmp 5f",
        "4:",
        "mov {scratch:e}, dword ptr [{left} + 20]",
        "mov dword ptr [{output} + 20], {scratch:e}",
        "mov {scratch:e}, dword ptr [{left} + 24]",
        "mov dword ptr [{output} + 24], {scratch:e}",
        "mov {scratch:e}, dword ptr [{left} + 28]",
        "mov dword ptr [{output} + 28], {scratch:e}",
        "5:",
        "test byte ptr [{operands} + {mask}], 4",
        "jz 6f",
        "mov {scratch}, [{operands} + {right}]",
        "fld dword ptr [{scratch} + 36]",
        "fsub dword ptr [{left} + 36]",
        "fmul dword ptr [{operands} + {fraction}]",
        "fadd dword ptr [{left} + 36]",
        "fstp dword ptr [{output} + 36]",
        "fld dword ptr [{scratch} + 40]",
        "fsub dword ptr [{left} + 40]",
        "fmul dword ptr [{operands} + {fraction}]",
        "fadd dword ptr [{left} + 40]",
        "fstp dword ptr [{output} + 40]",
        "fld dword ptr [{scratch} + 44]",
        "fsub dword ptr [{left} + 44]",
        "fmul dword ptr [{operands} + {fraction}]",
        "fadd dword ptr [{left} + 44]",
        "fstp dword ptr [{output} + 44]",
        "jmp 7f",
        "6:",
        "mov {scratch:e}, dword ptr [{left} + 36]",
        "mov dword ptr [{output} + 36], {scratch:e}",
        "mov {scratch:e}, dword ptr [{left} + 40]",
        "mov dword ptr [{output} + 40], {scratch:e}",
        "mov {scratch:e}, dword ptr [{left} + 44]",
        "mov dword ptr [{output} + 44], {scratch:e}",
        "7:",
        "test byte ptr [{operands} + {mask}], 8",
        "jz 8f",
        "mov {scratch}, [{operands} + {right}]",
        "fld dword ptr [{scratch} + 52]",
        "fsub dword ptr [{left} + 52]",
        "fmul dword ptr [{operands} + {fraction}]",
        "fadd dword ptr [{left} + 52]",
        "fstp dword ptr [{output} + 52]",
        "fld dword ptr [{scratch} + 56]",
        "fsub dword ptr [{left} + 56]",
        "fmul dword ptr [{operands} + {fraction}]",
        "fadd dword ptr [{left} + 56]",
        "fstp dword ptr [{output} + 56]",
        "fld dword ptr [{scratch} + 60]",
        "fsub dword ptr [{left} + 60]",
        "fmul dword ptr [{operands} + {fraction}]",
        "fadd dword ptr [{left} + 60]",
        "fstp dword ptr [{output} + 60]",
        "jmp 9f",
        "8:",
        "mov {scratch:e}, dword ptr [{left} + 52]",
        "mov dword ptr [{output} + 52], {scratch:e}",
        "mov {scratch:e}, dword ptr [{left} + 56]",
        "mov dword ptr [{output} + 56], {scratch:e}",
        "mov {scratch:e}, dword ptr [{left} + 60]",
        "mov dword ptr [{output} + 60], {scratch:e}",
        "9:",
        "test byte ptr [{operands} + {mask}], 16",
        "jz 12f",
        "mov {scratch}, [{operands} + {right}]",
        "fld dword ptr [{scratch} + 32]",
        "fsub dword ptr [{left} + 32]",
        "fmul dword ptr [{operands} + {fraction}]",
        "fadd dword ptr [{left} + 32]",
        "fstp dword ptr [{output} + 32]",
        "jmp 13f",
        "12:",
        "mov {scratch:e}, dword ptr [{left} + 32]",
        "mov dword ptr [{output} + 32], {scratch:e}",
        "13:",
        "mov {scratch:e}, dword ptr [{left} + 68]",
        "mov dword ptr [{output} + 68], {scratch:e}",
        "fnstsw word ptr [{operands} + {status}]";
        left = in(reg) left.as_ptr(),
        output = in(reg) output.as_mut_ptr(),
        operands = in(reg) &raw mut operands,
        right = const offset_of!(Operands, right),
        fraction = const offset_of!(Operands, fraction),
        mask = const offset_of!(Operands, mask),
        status = const offset_of!(Operands, status),
        scratch = out(reg) result
    );

    (result as u32, operands.status)
}
