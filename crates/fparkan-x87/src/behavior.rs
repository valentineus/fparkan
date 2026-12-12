use crate::{fistp64, Real};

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
