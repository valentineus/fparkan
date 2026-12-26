//! Control.dll camera motion state.

use crate::X87Stack;

pub mod physics;

/// The fields used by Control.dll RVA 0x23ab0 and 0x234c0.
/// Floating-point fields retain their original binary32 bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CameraMotion {
    pub time_origin: u32,        // +0xa0
    pub power: u32,              // +0xa4
    pub frequency: u32,          // +0xa8
    pub transition_seconds: u32, // +0xac
    pub target: [u32; 3],        // +0xb0
    pub offset: [u32; 3],        // +0xbc
    pub previous: [u32; 3],      // +0xc8
    pub transitioning: u8,       // +0xd4
}

/// Control.dll RVA 0x23ab0. `clock` is the owner's +0xe4 word in milliseconds.
/// The caller supplies the x87 state at the call boundary.
pub fn camera_motion_update_23ab0(
    motion: &mut CameraMotion,
    stack: &mut X87Stack,
    clock: u32,
    vector: [u32; 3],
) {
    const SECONDS_PER_MILLISECOND: u32 = 0x3a83_126f;
    const LENGTH_THRESHOLD: u32 = 0x3e99_999a;
    const HALF: u32 = 0x3f00_0000;
    // Keep the time and the original components live until the comparison.
    // The original compares the 24-bit x87 sum before any binary32 store.
    stack.fld_m32(SECONDS_PER_MILLISECOND);
    stack.fmul_m32(clock);
    stack.fld_m32(vector[2]);
    stack.fld_m32(vector[1]);
    stack.fld_m32(vector[0]);
    stack.fld_st(0);
    stack.fmul_st0_st1();
    stack.fld_st(2);
    stack.fmul_st0_st3();
    stack.faddp_st1();
    stack.fld_st(3);
    stack.fmul_st0_st4();
    stack.faddp_st1();
    stack.fcomp_m32(LENGTH_THRESHOLD);
    stack.fstp_st0();
    let decision = stack.status;
    stack.fstp_st0();
    stack.fstp_st0();

    // C0 is also set for an unordered comparison.
    if decision & 0x0100 == 0 {
        let mut halves = [0_u32; 3];
        for i in 0..3 {
            stack.fld_m32(vector[i]);
            stack.fmul_m32(HALF);
            halves[i] = stack.fstp_m32();
        }
        let time = stack.fstp_m32();
        motion.previous = motion.offset;
        motion.target = halves;
        motion.time_origin = time;
        motion.transitioning = 1;
    } else if motion.transitioning != 0 {
        motion.time_origin = stack.fstp_m32();
        motion.previous = motion.offset;
        motion.target = motion.offset;
        motion.transitioning = 0;
    } else {
        stack.fstp_st0();
    }
}

/// The bounded inputs for Control.dll's cubic CRT call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraMotionError {
    UnsupportedPower(u32),
    NonFinitePowerBase(u32),
}

impl core::fmt::Display for CameraMotionError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match *self {
            Self::UnsupportedPower(bits) => {
                write!(f, "Control.dll RVA 0x33460: unsupported power {bits:#010x}")
            }
            Self::NonFinitePowerBase(bits) => {
                write!(f, "Control.dll RVA 0x33460: nonfinite base {bits:#010x}")
            }
        }
    }
}

// Control.dll RVA 0x13a60. The three products are live before the stores.
pub(super) fn scale_vector_13a60(stack: &mut X87Stack, vector: [u32; 3], scale: u32) -> [u32; 3] {
    for i in (0..3).rev() {
        stack.fld_m32(scale);
        stack.fmul_m32(vector[i]);
    }
    std::array::from_fn(|_| stack.fstp_m32())
}

// Control.dll RVA 0x15f80. Preserve the previous-vector operand order.
pub(super) fn add_vectors_15f80(
    stack: &mut X87Stack,
    previous: [u32; 3],
    target: [u32; 3],
) -> [u32; 3] {
    for i in (0..3).rev() {
        stack.fld_m32(previous[i]);
        stack.fadd_m32(target[i]);
    }
    std::array::from_fn(|_| stack.fstp_m32())
}

// Control.dll RVA 0x23bc0. Each division is rounded at its own store.
pub(super) fn divide_vector_23bc0(
    stack: &mut X87Stack,
    vector: [u32; 3],
    divisor: u32,
) -> [u32; 3] {
    for i in (0..3).rev() {
        stack.fld_m32(vector[i]);
        stack.fdiv_m32(divisor);
    }
    std::array::from_fn(|_| stack.fstp_m32())
}

// Control.dll RVA 0x33655, for the fixed integer exponent 3. The two
// comparisons and the rounding of 1.5 leave observable x87 flags.
fn classify_cubic_33655(stack: &mut X87Stack) {
    let half64 = 0x3fe0_0000_0000_0000_u64;
    x87!(@stack stack;
        "fld st(0)", "frndint", "fcomp st(1)",
        "fmul qword ptr [{half}]", "fld st(0)", "frndint", "fcompp";
        half = in(reg) &raw const half64
    );
}

// Control.dll RVA 0x33460, finite base and exponent 3. Preserve its binary64
// stores, integer-exponent classification and 0x344e0 reduction.
fn cubic_power_33460(stack: &mut X87Stack, base: u32) {
    stack.fld_m32(base);
    stack.fld_m32(0x4040_0000);
    stack.fxch(1);
    let base64 = stack.fstp_m64();
    let mut power64 = 0_u64;
    x87!(@stack stack; "fst qword ptr [{value}]"; value = in(reg) &raw mut power64);
    stack.fld_m64(base64);
    let negative = base & 0x8000_0000 != 0;
    if base & 0x7fff_ffff == 0 {
        stack.fstp_st0();
        classify_cubic_33655(stack);
        x87!(@stack stack; "fldz";);
        if negative {
            stack.fchs();
        }
        return;
    }
    if negative {
        stack.fld_st(1);
        classify_cubic_33655(stack);
        stack.fchs();
    }
    x87!(@stack stack; "fyl2x";);
    crate::crt::exp2_in_place(stack);
    if negative {
        stack.fchs();
    }
    // RVA 0x345c9 inspects a binary64 store while leaving ST(0) live.
    let mut checked = 0_u64;
    x87!(@stack stack; "fst qword ptr [{value}]"; value = in(reg) &raw mut checked);
}

/// Control.dll RVA 0x234c0, through the offset store preceding CPT queries.
/// `active` is the result of the receiver/flag gate. `clock` is the owner's
/// binary32 millisecond word. Errors leave both arguments unchanged.
pub fn camera_motion_offset_234c0(
    motion: &mut CameraMotion,
    stack: &mut X87Stack,
    clock: u32,
    active: bool,
) -> Result<(), CameraMotionError> {
    if !active {
        return Ok(());
    }
    const ONE: u32 = 0x3f80_0000;
    const PI_OVER_TWO: u32 = 0x3fc9_0fdb;
    let mut next = *stack;
    next.fld_m32(0x3a83_126f);
    next.fmul_m32(clock);
    next.fsub_m32(motion.time_origin);
    let offset = if motion.transitioning != 0 {
        next.fdiv_m32(motion.transition_seconds);
        let t = next.fstp_m32();
        let target = scale_vector_13a60(&mut next, motion.target, t);
        next.fld_m32(ONE);
        next.fsub_m32(t);
        let inverse = next.fstp_m32();
        let previous = scale_vector_13a60(&mut next, motion.previous, inverse);
        add_vectors_15f80(&mut next, previous, target)
    } else {
        let elapsed = next.fst_m32();
        next.fadd_m32(ONE);
        let base = next.fstp_m32();
        let divisor = match motion.power {
            ONE => base,
            0x4040_0000 => {
                if base & 0x7f80_0000 == 0x7f80_0000 {
                    return Err(CameraMotionError::NonFinitePowerBase(base));
                }
                cubic_power_33460(&mut next, base);
                next.fstp_m32()
            }
            bits => return Err(CameraMotionError::UnsupportedPower(bits)),
        };
        next.fld_m32(PI_OVER_TWO);
        next.fmul_m32(motion.frequency);
        next.fmul_m32(elapsed);
        next.fcos();
        let cosine = next.fstp_m32();
        let divided = divide_vector_23bc0(&mut next, motion.target, divisor);
        scale_vector_13a60(&mut next, divided, cosine)
    };
    motion.offset = offset;
    *stack = next;
    Ok(())
}

#[cfg(test)]
mod tests;
