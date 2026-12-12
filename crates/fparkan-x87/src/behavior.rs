use crate::{fistp64, Real};

pub mod curves;
pub mod direction;
pub mod division;
pub mod expression;
pub mod remainder;
pub mod values;

/// Behavior.dll RVA 0x1f660. The embedded curve begins at ECX + 0x94.
pub fn curve_94(object: &[u32; 57], arg: u32) -> (Real, u16) {
    curves::signed_curve(object[37..42].try_into().unwrap(), arg)
}

/// Behavior.dll RVA 0x1f8a0. The embedded curve begins at ECX + 0xd0.
pub fn curve_d0(object: &[u32; 57], arg: u32) -> (Real, u16) {
    curves::signed_curve(object[52..57].try_into().unwrap(), arg)
}

/// Behavior.dll RVA 0x20f70. Length in the XY plane, with ST(0) still live.
pub fn length_xy(vector: &[u32; 3]) -> (Real, u16) {
    let mut result = [0; 10];
    let status: u16;
    x87!(
        "fld dword ptr [{v} + 4]",
        "fld dword ptr [{v}]",
        "fld st(0)",
        "fmul st(0), st(1)",
        "fld st(2)",
        "fmul st(0), st(3)",
        "faddp st(1), st(0)",
        "fsqrt",
        "fstp st(2)",
        "fstp st(0)",
        "fnstsw ax",
        "fstp tbyte ptr [{result}]";
        v = in(reg) vector.as_ptr(), result = in(reg) result.as_mut_ptr(), out("ax") status
    );
    (result, status)
}

/// Behavior.dll RVA 0x4efe0. __allmul, EDX:EAX.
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

/// Behavior.dll RVA 0x50800. ST(0) and status before the caller pops the result.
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

/// Behavior.dll RVA 0x564f0. __allshl, EDX:EAX and the final ECX.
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

// Behavior.dll RVA 0x433d0
pub fn project_point(
    camera: &[u32; 40],
    matrix: &[u32; 12],
    point: &[u32; 3],
    output: &mut [u32; 3],
    transform: fn(&[u32; 12], &mut [u32; 3], bool),
    flush_to_zero: bool,
) -> u32 {
    let mut v = *point;
    transform(matrix, &mut v, flush_to_zero);

    let result: u32;
    x87!(
        "fld dword ptr [{v}]",
        "fcomp dword ptr [{camera} + 0x50]",
        "fnstsw ax",
        "test ah, 1",
        "jne 2f",
        "fld dword ptr [{v}]",
        "fcomp dword ptr [{camera} + 0x54]",
        "fnstsw ax",
        "test ah, 0x41",
        "jz 2f",
        "fld dword ptr [{v}]",
        "fmul dword ptr [{camera} + 0x5c]",
        "fmul dword ptr [{camera} + 0x98]",
        "fdivr dword ptr [{v} + 4]",
        "fsubr dword ptr [{camera} + 0x64]",
        "fstp dword ptr [{output}]",
        "fld dword ptr [{v}]",
        "fmul dword ptr [{camera} + 0x60]",
        "fmul dword ptr [{camera} + 0x98]",
        "fdivr dword ptr [{v} + 8]",
        "fsubr dword ptr [{camera} + 0x68]",
        "fstp dword ptr [{output} + 4]",
        "fld dword ptr [{v}]",
        "fsub dword ptr [{camera} + 0x50]",
        "fmul dword ptr [{camera} + 0x54]",
        "fld dword ptr [{camera} + 0x54]",
        "fsub dword ptr [{camera} + 0x50]",
        "fmul dword ptr [{v}]",
        "fdivp st(1), st(0)",
        "fld dword ptr [{camera} + 0x70]",
        "fsub dword ptr [{camera} + 0x6c]",
        "fmulp st(1), st(0)",
        "fadd dword ptr [{camera} + 0x6c]",
        "fstp dword ptr [{output} + 8]",
        "mov eax, 1",
        "jmp 3f",
        "2:",
        "xor eax, eax",
        "3:";
        camera = in(reg) camera.as_ptr(),
        v = in(reg) v.as_ptr(),
        output = in(reg) output.as_mut_ptr(),
        out("eax") result
    );
    result
}

/// Behavior.dll RVA 0x1000. Preserve the whole scratch QWORD at RVA 0x5d0e0.
pub fn round_to_word(value: Real, scratch: &mut i64) -> u32 {
    *scratch = fistp64(value);
    *scratch as u32
}

/// Behavior.dll RVA 0x4ce3c, state at RVA 0x63c1c.
pub fn next_crt_rand(state: &mut u32) -> u32 {
    *state = state.wrapping_mul(0x343fd).wrapping_add(0x269ec3);
    (*state >> 16) & 0x7fff
}

/// Behavior.dll, first 0x60 bytes of the receiver at RVA 0x2ccb0.
#[repr(C)]
pub struct TimerOwner {
    pub prefix: [u8; 0x58],
    pub timer: Timer,
}

/// Behavior.dll RVA 0x2ccb0.
pub fn embedded_timer_due(owner: &mut TimerOwner, now_ms: u32, rng: &mut u32) -> bool {
    owner.timer.due(now_ms, rng)
}

/// Behavior.dll timer. Both intervals are in units of 64 milliseconds.
#[repr(C)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Timer {
    pub deadline_ms: u32,
    pub base: u16,
    pub jitter: u16,
}

impl Timer {
    /// Behavior.dll RVA 0x4c4c0. Keep both calls to 0x1000 in one x87
    /// context so the second FISTP retains the first one's exceptions.
    pub fn configure(&mut self, seconds: [u32; 2], scratch: &mut i64) -> (u32, u16) {
        let scale = 1000.0_f32; // RVA 0x59670
        let mut sw = 0u16;
        let base: u32;
        x87!(
            "fld dword ptr [{src}]",
            "fmul dword ptr [{scale}]",
            "fistp qword ptr [{scratch}]",
            "mov {base:e}, dword ptr [{scratch}]",
            "fld dword ptr [{src} + 4]",
            "fmul dword ptr [{scale}]",
            "shr {base:e}, 6",
            "fistp qword ptr [{scratch}]",
            "fnstsw word ptr [{sw}]";
            src = in(reg) seconds.as_ptr(), scale = in(reg) &raw const scale,
            scratch = in(reg) &raw mut *scratch, base = out(reg) base,
            sw = in(reg) &raw mut sw
        );
        self.base = base as u16;
        let eax = (*scratch as u32) >> 6;
        self.jitter = eax as u16;
        self.deadline_ms = 0;
        (eax, sw)
    }

    /// Behavior.dll RVA 0x4c500. EAX retains the jitter in milliseconds.
    pub fn start(&mut self, now_ms: u32, rng: &mut u32) -> u32 {
        let random = next_crt_rand(rng) & 0xff;
        let eax = (random * (u32::from(self.jitter) << 6)) >> 8;
        let now = now_ms.wrapping_add(eax);
        self.deadline_ms = (u32::from(self.base) << 6).wrapping_add(now);
        eax
    }

    /// Behavior.dll RVA 0x4c540. MOV leaves EAX unchanged.
    pub fn reset(&mut self, incoming_eax: u32) -> u32 {
        self.deadline_ms = 0;
        incoming_eax
    }

    /// Behavior.dll RVA 0x4c550. The deadline comparison is unsigned.
    pub fn due(&mut self, now_ms: u32, rng: &mut u32) -> bool {
        if self.deadline_ms != 0 && now_ms <= self.deadline_ms {
            return false;
        }
        let random = next_crt_rand(rng) & 0xff;
        let delta = (random * (u32::from(self.jitter) << 6)) >> 8;
        let now = now_ms.wrapping_add(delta);
        self.deadline_ms = (u32::from(self.base) << 6).wrapping_add(now);
        true
    }
}

/// Behavior.dll RVA 0x519ee. ST(1) is present when returning to the immediate caller.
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
        // JMP at RVA 0x519ca executes exp_zero at RVA 0x506d6.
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

/// Behavior.dll RVA 0x506d6. Replace ST(0) with positive zero.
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
