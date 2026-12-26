//! The shared masked-exception _CIasin and _CIacos path.

use crate::{ai::math, X87Stack};

#[derive(Clone, Copy, Debug)]
enum Operation {
    Asin,
    Acos,
}

/// Control.dll RVA 0x331f0, _CIasin.
pub fn ci_asin(stack: &mut X87Stack, errno: &mut u32) {
    inverse_trig(stack, errno, &mut 0x007f, Operation::Asin);
}

/// Control.dll RVA 0x33680 and iron3d.dll RVA 0xb4fb0, _CIacos.
pub fn ci_acos(stack: &mut X87Stack, errno: &mut u32) {
    inverse_trig(stack, errno, &mut 0x007f, Operation::Acos);
}

// Control.dll RVAs 0x3320d and 0x3369d. The first FST belongs to the
// entry point and uses the incoming control word, including its rounding mode.
fn inverse_trig(stack: &mut X87Stack, errno: &mut u32, control: &mut u16, op: Operation) {
    assert_eq!(*control & 0x003f, 0x003f);
    let mut saved = 0_u64;
    x87!(@stack stack, control; "fst qword ptr [{saved}]"; saved = in(reg) &raw mut saved);
    let (eax, flags) = math::classify_double(saved);
    let old = *control;
    if old != 0x027f {
        // Control.dll 0x344f5 preserves PC and selects nearest rounding.
        *control = (old & 0x0300) | 0x007f;
    }

    let fraction = saved & 0x000f_ffff_ffff_ffff;
    if flags & 0x40 == 0 {
        if eax < 0x3ff0_0000 {
            // Control.dll 0x33228 and 0x336b8. Only acos exchanges the
            // operands immediately before FPATAN.
            x87!(@stack stack, control;
                "fld1", "fadd st(0), st(1)", "fld1", "fsub st(0), st(2)",
                "fmulp st(1), st(0)", "fsqrt";);
            if matches!(op, Operation::Acos) {
                x87!(@stack stack, control; "fxch st(1)";);
            }
            x87!(@stack stack, control; "fpatan";);
        } else if eax == 0x3ff0_0000 && fraction == 0 {
            let negative = saved >> 63 != 0;
            x87!(@stack stack, control; "fstp st(0)";);
            match op {
                Operation::Asin => {
                    // Control.dll 0x3eeca, exact extended pi/2.
                    let half_pi: crate::Real =
                        [0x35, 0xc2, 0x68, 0x21, 0xa2, 0xda, 0x0f, 0xc9, 0xff, 0x3f];
                    x87!(@stack stack, control; "fld tbyte ptr [{v}]"; v = in(reg) half_pi.as_ptr());
                    if negative {
                        x87!(@stack stack, control; "fchs";);
                    }
                }
                Operation::Acos => {
                    if negative {
                        x87!(@stack stack, control; "fldpi";);
                    } else {
                        x87!(@stack stack, control; "fldz";);
                    }
                }
            }
        } else {
            domain_result(stack, control);
            inverse_tail(stack, errno, control, old, 1);
            return;
        }
        // Control.dll 0x3458b. With the original 0x027f, the saved
        // control word already matches the working word.
        if old != 0x027f && old & 0x20 != 0 && stack.status & 0x20 != 0 {
            inverse_tail(stack, errno, control, old, 8);
        } else {
            *control = old;
        }
    } else if fraction != 0 {
        // Control.dll 0x3450c. The test is on the saved binary64's quiet bit.
        let code = if saved & (1_u64 << 51) != 0 {
            7
        } else {
            let one = 0x3ff0_0000_0000_0000_u64;
            x87!(@stack stack, control; "fadd qword ptr [{one}]"; one = in(reg) &raw const one);
            1
        };
        inverse_tail(stack, errno, control, old, code);
    } else {
        domain_result(stack, control);
        inverse_tail(stack, errno, control, old, 1);
    }
}

// Control.dll RVAs 0x3328f and 0x3371f.
fn domain_result(stack: &mut X87Stack, control: &mut u16) {
    let indefinite: crate::Real = [0, 0, 0, 0, 0, 0, 0, 0xc0, 0xff, 0xff];
    x87!(@stack stack, control; "fstp st(0)", "fld tbyte ptr [{v}]"; v = in(reg) indefinite.as_ptr());
}

// Control.dll RVAs 0x34497, 0x37c35 and 0x34eb7. The common exit rounds
// through binary64, restores the caller's CW, and reloads under that CW.
fn inverse_tail(stack: &mut X87Stack, errno: &mut u32, control: &mut u16, old: u16, code: u32) {
    let mut saved = 0_u64;
    x87!(@stack stack, control; "fstp qword ptr [{saved}]"; saved = in(reg) &raw mut saved);
    if code == 1 {
        let invalid_integer: crate::Real = [0, 0, 0, 0, 0, 0, 0, 0x80, 0x10, 0x44];
        let mut dummy = 0_i32;
        x87!(@stack stack, control;
            "fld tbyte ptr [{v}]", "fistp dword ptr [{dummy}]";
            v = in(reg) invalid_integer.as_ptr(), dummy = in(reg) &raw mut dummy);
    } else if code == 8 {
        let mut dummy = 0_u64;
        x87!(@stack stack, control; "fldpi", "fstp qword ptr [{dummy}]"; dummy = in(reg) &raw mut dummy);
    }
    if code == 1 || code == 7 {
        *errno = 0x21;
    }
    *control = old;
    x87!(@stack stack, control; "fld qword ptr [{saved}]"; saved = in(reg) &raw const saved);
}

#[cfg(test)]
mod tests;
