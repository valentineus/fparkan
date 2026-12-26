//! Shared MSVC math runtime, the masked-exception GOG path at CW 0x007f.

use crate::{ai::math, X87Stack};

pub mod floor;

/// Shared 21-byte CRT routine. The entry receives its exponent in ST(0).
/// ai.dll 0x23c80, ArealMap.dll 0x30b80, Behavior.dll 0x50800,
/// Control.dll 0x344e0, Effect.dll 0x16420, iron3d.dll 0xbba30,
/// Ngi32.dll 0x2ce60, Terrain.dll 0x5efb0 and Wizard.dll 0x6130.
pub(crate) fn exp2_in_place(stack: &mut X87Stack) {
    x87!(@stack stack;
        "fld st(0)", "frndint", "fsubr st(1), st(0)", "fxch st(1)", "fchs",
        "f2xm1", "fld1", "faddp st(1), st(0)", "fscale", "fstp st(1)";
    );
}

/// Isolated entry, with the result and status taken before the caller pops ST(0).
pub fn exp2stack(value: crate::Real) -> (crate::Real, u16) {
    let mut stack = X87Stack::EMPTY;
    stack.fld_m80(value);
    exp2_in_place(&mut stack);
    (stack.st[0], stack.status)
}

// iron3d.dll RVA 0xb4fb0, _CIacos. GOG's standard _matherr path.
pub fn ci_acos(stack: &mut X87Stack, errno: &mut u32) {
    let mut saved = 0_u64;
    x87!(@stack stack; "fst qword ptr [{saved}]"; saved = in(reg) &raw mut saved);
    let (eax, flags) = math::classify_double(saved);
    acos_implementation(stack, errno, saved, eax, flags);
}

// iron3d.dll RVA 0xb4fcd, common implementation entry of _CIacos and acos.
fn acos_implementation(stack: &mut X87Stack, errno: &mut u32, saved: u64, eax: u32, flags: u16) {
    let fraction = saved & 0x000f_ffff_ffff_ffff;
    if flags & 0x40 == 0 {
        let valid = if eax < 0x3ff0_0000 {
            x87!(@stack stack;
                "fld1", "fadd st(0), st(1)", "fld1", "fsub st(0), st(2)",
                "fmulp st(1), st(0)", "fsqrt", "fxch st(1)", "fpatan";);
            true
        } else if eax == 0x3ff0_0000 && fraction == 0 {
            if saved >> 63 != 0 {
                x87!(@stack stack; "fstp st(0)", "fldpi";);
            } else {
                x87!(@stack stack; "fstp st(0)", "fldz";);
            }
            true
        } else {
            false
        };
        if valid {
            if stack.status & 0x20 != 0 {
                acos_tail(stack, errno, 8);
            }
            return;
        }
    } else if fraction != 0 {
        let (code, result, status) = math::nan_code(stack.st[0], (saved >> 32) as u32);
        if code != 7 {
            stack.st[0] = result;
            // The shared helper operates on an isolated ST(0). Its FADD
            // updates C1 and contributes sticky exceptions to this stack.
            stack.status = (stack.status & !0x0200) | (status & 0x023f);
        }
        acos_tail(stack, errno, code);
        return;
    }

    let indefinite: crate::Real = [0, 0, 0, 0, 0, 0, 0, 0xc0, 0xff, 0xff];
    x87!(@stack stack; "fstp st(0)", "fld tbyte ptr [{v}]"; v = in(reg) indefinite.as_ptr());
    acos_tail(stack, errno, 1);
}

// iron3d.dll RVAs 0xbb9e7 and 0xbf466. Masked exceptions, CW 0x007f,
// standard _matherr, 0x10ba4c = 0, subset of the common CRT exit.
fn acos_tail(stack: &mut X87Stack, errno: &mut u32, code: u32) {
    let mut saved = 0_u64;
    x87!(@stack stack; "fstp qword ptr [{saved}]"; saved = in(reg) &raw mut saved);
    if code == 1 {
        let invalid_integer: crate::Real = [0, 0, 0, 0, 0, 0, 0, 0x80, 0x10, 0x44];
        let mut dummy = 0_i32;
        x87!(@stack stack;
            "fld tbyte ptr [{v}]", "fistp dword ptr [{dummy}]";
            v = in(reg) invalid_integer.as_ptr(), dummy = in(reg) &raw mut dummy);
    } else if code == 8 {
        let mut dummy = 0_u64;
        x87!(@stack stack; "fldpi", "fstp qword ptr [{dummy}]"; dummy = in(reg) &raw mut dummy);
    }
    if code == 1 || code == 7 {
        *errno = 0x21;
    }
    x87!(@stack stack; "fld qword ptr [{saved}]"; saved = in(reg) &raw const saved);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acos_native_vectors() {
        let vectors = "\
0 3f000000 00d001bbb0910a86ff3f 3820 55555555
0 bf000000 00d8e7c3c9910a860040 3820 55555555
0 3eaaaaab 00a8a4fbc713909dff3f 3820 55555555
0 3f7fffff 00c8fb563cf304b5f33f 3820 55555555
0 bf7fffff 000886877a320ac90040 3820 55555555
0 3f800000 00000000000000000000 3800 55555555
0 bf800000 35c26821a2da0fc90040 3800 55555555
0 3f800001 00000000000000c0ffff 3801 00000021
0 bf800001 00000000000000c0ffff 3801 00000021
0 00000000 00c06821a2da0fc9ff3f 3820 55555555
0 80000000 00c06821a2da0fc9ff3f 3820 55555555
0 00000001 00c06821a2da0fc9ff3f 3822 55555555
0 7f7fffff 00000000000000c0ffff 3801 00000021
0 7f800000 00000000000000c0ffff 3801 00000021
0 ff800000 00000000000000c0ffff 3801 00000021
0 7fc12345 00000000004523c1ff7f 3800 00000021
0 ff812345 00000000004523c1ffff 3801 00000021
1 bf800000 00c06821a2da0fc90040 3820 55555555
1 3f800000 00000000000000000000 3820 55555555
";
        let mut count = 0;
        for row in vectors.lines() {
            let fields: Vec<_> = row.split_whitespace().collect();
            let word = |column| u32::from_str_radix(fields[column], 16).unwrap();
            let expected: crate::Real = std::array::from_fn(|i| {
                u8::from_str_radix(&fields[2][i * 2..i * 2 + 2], 16).unwrap()
            });
            let mut stack = X87Stack::EMPTY;
            if word(0) != 0 {
                stack.status = 0x20;
            }
            stack.fld_m32(word(1));
            let mut errno = 0x55555555;
            ci_acos(&mut stack, &mut errno);
            assert_eq!(stack.st[0], expected, "{row}");
            assert_eq!(u32::from(stack.status), word(3), "{row}");
            assert_eq!(errno, word(4), "{row}");

            // The same operation leaves a live lower register intact.
            let mut stack = X87Stack::EMPTY;
            stack.fld_m32(0x40000000);
            let lower = stack.st[0];
            if word(0) != 0 {
                stack.status |= 0x20;
            }
            stack.fld_m32(word(1));
            errno = 0x55555555;
            ci_acos(&mut stack, &mut errno);
            assert_eq!(stack.st[0], expected, "{row}");
            assert_eq!(stack.st[1], lower, "{row}");
            assert_eq!(u32::from(stack.status), word(3) - 0x0800, "{row}");
            assert_eq!(errno, word(4), "{row}");
            count += 1;
        }
        assert_eq!(count, 19);
    }
}
