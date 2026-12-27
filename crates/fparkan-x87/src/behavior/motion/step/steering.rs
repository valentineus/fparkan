use super::{physics, MotionFp, MotionHost};
use crate::behavior::{curves::signed_curve_on_stack, length_xy_on_stack};

static ZERO: u32 = 0;
static ONE: u32 = 0x3f80_0000;
static NORMAL_FLOOR: u32 = 0x3586_37bd;

// Behavior.dll RVA 0x21070 uses the shared direction implementation.
pub(super) fn normalize_21070(input: &[u32; 3], fp: &mut MotionFp<'_>) -> [u32; 3] {
    let mut result = [0; 3];
    crate::behavior::direction::xy_copy_on_stack(&mut result, input, fp.stack, |stack, squared| {
        crate::ngi32::normal::rsqrt_1d6d0_stack(stack, squared, fp.normalize_cell, fp.mxcsr);
    });
    result
}

/// Behavior.dll RVA 0x212a0. Returns the signed XY angle in ST(0).
pub fn angle_212a0(left: &[u32; 3], right: &[u32; 3], fp: &mut MotionFp<'_>) {
    let stack = &mut *fp.stack;
    let mut cosine = 0_u32;
    x87!(@stack stack;
        "fld dword ptr [{r} + 4]", "fld dword ptr [{r}]", "fld st(0)",
        "fmul st(0), st(1)", "fld st(2)", "fmul st(0), st(3)",
        "faddp st(1), st(0)", "fsqrt", "fstp st(2)", "fstp st(0)",
        "fld dword ptr [{l}]", "fmul st(0), st(0)",
        "fld dword ptr [{l} + 4]", "fmul st(0), st(0)",
        "faddp st(1), st(0)", "fsqrt", "fmulp st(1), st(0)",
        "fcom dword ptr [{floor}]";
        l = in(reg) left.as_ptr(), r = in(reg) right.as_ptr(), floor = in(reg) &raw const NORMAL_FLOOR
    );
    // TEST AH,0x41 / JP accepts greater and unordered.
    if ((stack.status >> 8) & 0x41).count_ones() % 2 != 0 {
        stack.fstp_st0();
        stack.fld_m32(ZERO);
        return;
    }
    x87!(@stack stack;
        "fld dword ptr [{l}]", "fmul dword ptr [{r}]",
        "fld dword ptr [{l} + 4]", "fmul dword ptr [{r} + 4]",
        "faddp st(1), st(0)", "fdiv st(0), st(1)",
        "fstp dword ptr [{c}]", "fstp st(0)",
        "fld dword ptr [{c}]", "fcomp dword ptr [{minus_one}]";
        l = in(reg) left.as_ptr(), r = in(reg) right.as_ptr(),
        c = in(reg) &raw mut cosine, minus_one = in(reg) &raw const NEGATIVE_ONE
    );
    if ((stack.status >> 8) & 5).count_ones() % 2 != 0 {
        stack.fld_m32(0x4049_0ff1);
        return;
    }
    x87!(@stack stack;
        "fld dword ptr [{c}]", "fcomp dword ptr [{one}]";
        c = in(reg) &raw const cosine, one = in(reg) &raw const ONE
    );
    if stack.status & 0x4100 == 0 {
        stack.fld_m32(ZERO);
        return;
    }
    x87!(@stack stack;
        "fld dword ptr [{l}]", "fmul dword ptr [{r} + 4]",
        "fld dword ptr [{r}]", "fmul dword ptr [{l} + 4]",
        "fsubp st(1), st(0)", "fcomp dword ptr [{zero}]";
        l = in(reg) left.as_ptr(), r = in(reg) right.as_ptr(), zero = in(reg) &raw const ZERO
    );
    let sign = if stack.status & 0x100 != 0 {
        0xbf80_0000
    } else {
        ONE
    };
    stack.fld_m32(cosine);
    crate::crt::ci_acos(stack, fp.errno);
    stack.fmul_m32(sign);
}

static NEGATIVE_ONE: u32 = 0xbf80_0000;

// Behavior.dll RVA 0x1f230. The result remains in ST(0).
fn piecewise_1f230(stack: &mut crate::X87Stack, fields: &[u32; 5], input: u32) {
    x87!(@stack stack;
        "fld dword ptr [{input}]", "fcomp dword ptr [{zero}]",
        "fld dword ptr [{input}]", "fnstsw ax", "and eax, 0x4100", "jz 2f", "fchs",
        "2:", "fcom dword ptr [{fields} + 4]", "fnstsw ax", "test ah, 0x41", "jp 3f",
        "fstp st(0)", "fld dword ptr [{fields} + 16]", "jmp 5f",
        "3:", "fcom dword ptr [{fields} + 8]", "fnstsw ax", "and eax, 0x100", "jnz 4f",
        "fstp st(0)", "fld dword ptr [{fields} + 12]", "jmp 5f",
        "4:", "fld dword ptr [{fields} + 12]", "fsub dword ptr [{fields} + 16]",
        "fxch st(1)", "fsub dword ptr [{fields} + 4]", "fmulp st(1), st(0)",
        "fld dword ptr [{fields} + 8]", "fsub dword ptr [{fields} + 4]",
        "fdivp st(1), st(0)", "fadd dword ptr [{fields} + 16]", "5:";
        fields = in(reg) fields.as_ptr(), input = in(reg) &raw const input,
        zero = in(reg) &raw const ZERO, out("eax") _
    );
}

/// Behavior.dll RVA 0x1f950. The two commands are emitted in native order.
pub fn steer_1f950<H: MotionHost>(
    state: &mut [u32; 79],
    elapsed: u32,
    frame: &[u32; 18],
    normal: &[u32; 3],
    length: u32,
    host: &mut H,
    fp: &mut MotionFp<'_>,
) -> Result<(), H::Error> {
    let velocity: [u32; 3] = frame[3..6].try_into().unwrap();
    length_xy_on_stack(fp.stack, &velocity);
    fp.stack.fstp_st0();
    let position: [u32; 3] = state[0x4c / 4..0x58 / 4].try_into().unwrap();
    let target: [u32; 3] = frame[0..3].try_into().unwrap();
    let difference = super::difference(position, target, fp.stack);
    let direction = normalize_21070(&difference, fp);
    #[cfg(test)]
    super::check_stack(fp.stack, "steer normalize");
    let difference = super::difference(position, target, fp.stack);
    length_xy_on_stack(fp.stack, &difference);
    fp.stack.fstp_st0();
    let target_direction: [u32; 3] = frame[6..9].try_into().unwrap();
    angle_212a0(&target_direction, &direction, fp);
    #[cfg(test)]
    super::check_stack(fp.stack, "angle");
    let angle = fp.stack.fstp_m32();
    let curve: [u32; 5] = state[0x94 / 4..0xa8 / 4].try_into().unwrap();
    signed_curve_on_stack(fp.stack, &curve, angle);
    #[cfg(test)]
    super::check_stack(fp.stack, "signed curve");

    let mut curve_value = 0_u32;
    let mut rate = 0_u32;
    let mut angle_status = 0_u16;
    let stack = &mut *fp.stack;
    x87!(@stack stack;
        "fst dword ptr [{curve}]", "fld dword ptr [{angle}]", "fcomp dword ptr [{zero}]",
        "fnstsw word ptr [{angle_status}]", "fld dword ptr [{angle}]",
        "fdiv dword ptr [{elapsed}]", "fstp dword ptr [{rate}]",
        "fcomp dword ptr [{rate}]";
        curve = in(reg) &raw mut curve_value, angle = in(reg) &raw const angle,
        zero = in(reg) &raw const ZERO, angle_status = in(reg) &raw mut angle_status,
        elapsed = in(reg) &raw const elapsed, rate = in(reg) &raw mut rate
    );
    let comparison = fp.stack.status;
    let use_rate = if angle_status & 0x4100 != 0 {
        comparison & 0x4100 != 0
    } else {
        ((comparison >> 8) & 5).count_ones() % 2 == 0
    };
    if use_rate {
        curve_value = rate;
    }
    let a: [u32; 5] = state[0xa8 / 4..0xbc / 4].try_into().unwrap();
    let b: [u32; 5] = state[0xbc / 4..0xd0 / 4].try_into().unwrap();
    piecewise_1f230(fp.stack, &a, curve_value);
    #[cfg(test)]
    super::check_stack(fp.stack, "angle curve");
    let angle_curve = fp.stack.fstp_m32();
    piecewise_1f230(fp.stack, &b, angle);
    #[cfg(test)]
    super::check_stack(fp.stack, "speed curve");
    let speed_curve = fp.stack.fstp_m32();

    // Keep the acceleration calculation and its comparisons on the same x87
    // stack, including the unordered paths and the binary32 spills.
    let mut cap = speed_curve;
    let mut dot = 0_u32;
    let mut discarded = 0_u32;
    let stack = &mut *fp.stack;
    x87!(@stack stack;
        "fld dword ptr [{s} + 0x84]", "fld dword ptr [{frame} + 28]",
        "fmul dword ptr [{normal} + 4]", "fld dword ptr [{normal}]",
        "fmul dword ptr [{frame} + 24]", "faddp st(1), st(0)", "fcomp dword ptr [{zero}]",
        "fnstsw ax", "test ah, 5", "jp 2f",
        "fld dword ptr [{length}]", "fcomp dword ptr [{s} + 0x7c]",
        "fnstsw ax", "and eax, 0x4100", "jnz 3f",
        "fstp st(0)", "fld dword ptr [{zero}]", "jmp 2f",
        "3:", "fld dword ptr [{s} + 0x70]", "fmul dword ptr [{frame} + 28]",
        "fld dword ptr [{s} + 0x6c]", "fmul dword ptr [{frame} + 24]", "faddp st(1), st(0)",
        "fst dword ptr [{dot}]", "fcomp dword ptr [{threshold}]", "fnstsw ax", "test ah, 5", "jp 2f",
        "fstp st(0)", "fld dword ptr [{s} + 0x7c]", "fsub dword ptr [{length}]",
        "fmul dword ptr [{curve}]", "fld dword ptr [{one}]", "fsub dword ptr [{dot}]",
        "fdivp st(1), st(0)",
        "2:", "fld dword ptr [{s} + 0x58]", "fcom dword ptr [{cap}]",
        "fnstsw ax", "test ah, 5", "jnp 4f", "fstp st(0)", "jmp 5f",
        "4:", "mov eax, dword ptr [{s} + 0x58]", "fstp st(0)", "mov dword ptr [{cap}], eax",
        "5:", "fld dword ptr [{angle_curve}]", "fcomp st(1)", "fnstsw ax", "test ah, 5", "jp 6f",
        "fstp st(0)", "fld dword ptr [{angle_curve}]", "6:", "fcom dword ptr [{cap}]",
        "fnstsw ax", "test ah, 5", "jnp 7f", "fstp st(0)", "fld dword ptr [{cap}]", "7:",
        "fld dword ptr [{s} + 0x88]", "fst dword ptr [{cap}]", "fcomp st(1)",
        "fnstsw ax", "and eax, 0x4100", "jnz 8f", "fstp st(0)", "fld dword ptr [{cap}]",
        "8:", "fst dword ptr [{s} + 0xe4]", "fstp dword ptr [{discarded}]";
        s = in(reg) state.as_mut_ptr(), frame = in(reg) frame.as_ptr(), normal = in(reg) normal.as_ptr(),
        length = in(reg) &raw const length, curve = in(reg) &raw const curve_value,
        zero = in(reg) &raw const ZERO, one = in(reg) &raw const ONE,
        threshold = in(reg) &raw const ALIGNMENT_LIMIT, dot = in(reg) &raw mut dot,
        cap = in(reg) &raw mut cap, angle_curve = in(reg) &raw const angle_curve,
        discarded = in(reg) &raw mut discarded, out("eax") _
    );
    #[cfg(test)]
    super::check_stack(stack, "acceleration");
    state[0xe8 / 4] = curve_value;
    let ratio = {
        let speed = state[0x8c / 4];
        fp.stack.fld_m32(curve_value);
        fp.stack.fdiv_m32(speed);
        fp.stack.fstp_m32()
    };
    let mut first = [0, state[0xe4 / 4], 0];
    let mut second = [0, 0, ratio];
    let p = physics(state, host)?;
    host.command(p, 0x14, &mut first, fp)?;
    let p = physics(state, host)?;
    host.command(p, 0x10, &mut second, fp)
}

static ALIGNMENT_LIMIT: u32 = 0x3f66_6666;
