use crate::arealmap::normal::Inverse;

static EPSILON: u32 = 0x3586_37bd;

/// Behavior.dll RVA 0x21070.
pub fn xy_copy<'a>(
    out: &'a mut [u32; 3],
    v: &[u32; 3],
    inverse: Inverse,
    scratch: &mut u32,
    table: &[u32; 128],
    mxcsr: &mut u32,
) -> (&'a mut [u32; 3], u16) {
    let mut stack = crate::X87Stack::EMPTY;
    xy_copy_on_stack(out, v, &mut stack, |stack, sum| {
        let (factor, status) = inverse(sum, scratch, table, mxcsr);
        stack.status |= status & 0x003f;
        x87!(@stack stack;
            "fld tbyte ptr [{factor}]";
            factor = in(reg) factor.as_ptr()
        );
    });
    (out, stack.status)
}

// The caller supplies the inverse implementation and the live x87 stack.
// The inverse leaves its result in ST(0), as the native FastProc slot does.
pub(crate) fn xy_copy_on_stack(
    out: &mut [u32; 3],
    v: &[u32; 3],
    stack: &mut crate::X87Stack,
    inverse: impl FnOnce(&mut crate::X87Stack, u32),
) {
    x87!(@stack stack;
        "fld dword ptr [{v} + 4]",
        "fld dword ptr [{v}]",
        "fld st(0)",
        "fmul st(0), st(1)",
        "fld st(2)",
        "fmul st(0), st(3)",
        "faddp st(1), st(0)",
        "fstp st(2)",
        "fstp st(0)",
        "fcom dword ptr [{epsilon}]";
        v = in(reg) v.as_ptr(), epsilon = in(reg) &raw const EPSILON
    );
    if stack.status & 0x4100 != 0 {
        *out = [0; 3];
        stack.fstp_st0();
        return;
    }
    let sum = stack.fstp_m32();
    inverse(stack, sum);
    x87!(@stack stack;
        "fld st(0)",
        "fmul dword ptr [{v}]",
        "mov dword ptr [{out} + 8], 0",
        "fstp dword ptr [{out}]",
        "fmul dword ptr [{v} + 4]",
        "fstp dword ptr [{out} + 4]";
        v = in(reg) v.as_ptr(), out = in(reg) out.as_mut_ptr()
    );
}

/// Behavior.dll RVA 0x1f5b0. `source` is the object resolved through field 0x38.
pub fn update_direction(
    object: &mut [u32; 57],
    source: &[u32; 6],
    inverse: Inverse,
    scratch: &mut u32,
    table: &[u32; 128],
    mxcsr: &mut u32,
) -> u16 {
    object[0x4c / 4..0x58 / 4].copy_from_slice(&source[..3]);
    object[0x58 / 4] = source[5];
    object[0x5c / 4] = source[3];

    let mut difference = [0_u32; 3];
    let difference_status: u16;
    x87!(
        "fld dword ptr [{object} + 0x4c]",
        "fsub dword ptr [{object} + 0x40]",
        "fstp dword ptr [{difference}]",
        "fld dword ptr [{object} + 0x50]",
        "fsub dword ptr [{object} + 0x44]",
        "fstp dword ptr [{difference} + 4]",
        "fld dword ptr [{object} + 0x54]",
        "fsub dword ptr [{object} + 0x48]",
        "fstp dword ptr [{difference} + 8]",
        "fnstsw ax";
        object = in(reg) object.as_ptr(), difference = in(reg) difference.as_mut_ptr(),
        out("ax") difference_status
    );
    object[0x60 / 4..0x6c / 4].copy_from_slice(&difference);

    let mut direction = [0_u32; 3];
    let (direction, direction_status) =
        xy_copy(&mut direction, &difference, inverse, scratch, table, mxcsr);
    object[0x6c / 4..0x78 / 4].copy_from_slice(direction);

    let (length, length_status) = super::length_xy(&difference);
    let status: u16;
    x87!(
        "fld tbyte ptr [{length}]",
        "fstp dword ptr [{object} + 0x78]",
        "fnstsw ax";
        length = in(reg) length.as_ptr(), object = in(reg) object.as_mut_ptr(),
        out("ax") status
    );
    object[0x7c / 4] = 2.5_f32.to_bits();
    object[0x80 / 4] = 1.0_f32.to_bits();

    status | ((difference_status | length_status) & 0x003f) | (direction_status & 0x453f)
}

/// Behavior.dll RVA 0x1f780.
pub fn blend_direction<'a>(
    object: &[u32; 57],
    out: &'a mut [u32; 3],
    a: &[u32; 3],
    b: &[u32; 3],
    arg: u32,
    inverse: Inverse,
    scratch: &mut u32,
    table: &[u32; 128],
    mxcsr: &mut u32,
) -> (&'a mut [u32; 3], u16) {
    let low_status: u16;
    x87!(
        "fld dword ptr [{arg}]",
        "fcomp dword ptr [{object} + 0x80]",
        "fnstsw ax";
        arg = in(reg) &raw const arg, object = in(reg) object.as_ptr(),
        out("ax") low_status
    );
    // TEST AH, 0x41 followed by JNP takes the branch when exactly one bit is set.
    if matches!(low_status & 0x4100, 0x0100 | 0x4000) {
        *out = *a;
        return (out, low_status);
    }

    let high_status: u16;
    x87!(
        "fld dword ptr [{arg}]",
        "fcomp dword ptr [{object} + 0x7c]",
        "fnstsw ax";
        arg = in(reg) &raw const arg, object = in(reg) object.as_ptr(),
        out("ax") high_status
    );

    let sums;
    let arithmetic_status: u16;
    if high_status & 0x0100 == 0 {
        let mut direct = [0_u32; 3];
        x87!(
            "fld dword ptr [{a}]",
            "fadd dword ptr [{b}]",
            "fstp dword ptr [{direct}]",
            "fld dword ptr [{a} + 4]",
            "fadd dword ptr [{b} + 4]",
            "fstp dword ptr [{direct} + 4]",
            "fld dword ptr [{a} + 8]",
            "fadd dword ptr [{b} + 8]",
            "fstp dword ptr [{direct} + 8]",
            "fnstsw ax";
            a = in(reg) a.as_ptr(), b = in(reg) b.as_ptr(),
            direct = in(reg) direct.as_mut_ptr(), out("ax") arithmetic_status
        );
        sums = direct;
    } else {
        // One pointer addresses the inputs and x87 spill slots on 32-bit hosts.
        #[repr(C)]
        struct Interpolation {
            arg: u32,
            low: u32,
            high: u32,
            one: u32,
            temp_z: u32,
            scaled_x: u32,
            scaled_z: u32,
            base_y: u32,
            base_z: u32,
            sums: [u32; 3],
        }

        let mut work = Interpolation {
            arg,
            low: object[0x80 / 4],
            high: object[0x7c / 4],
            one: 1.0_f32.to_bits(),
            temp_z: 0,
            scaled_x: 0,
            scaled_z: 0,
            base_y: 0,
            base_z: 0,
            sums: [0; 3],
        };
        x87!(
            "fld dword ptr [{work} + {arg}]",
            "fsub dword ptr [{work} + {low}]",
            "fld dword ptr [{work} + {high}]",
            "fsub dword ptr [{work} + {low}]",
            "fdivp st(1), st(0)",
            "fld dword ptr [{a}]",
            "fadd dword ptr [{b}]",
            "fld dword ptr [{b} + 4]",
            "fadd dword ptr [{a} + 4]",
            "fld dword ptr [{b} + 8]",
            "fadd dword ptr [{a} + 8]",
            "fstp dword ptr [{work} + {temp_z}]",
            "fxch st(1)",
            "fmul st(0), st(2)",
            "fstp dword ptr [{work} + {scaled_x}]",
            "fmul st(0), st(1)",
            "fld dword ptr [{work} + {temp_z}]",
            "fmul st(0), st(2)",
            "fstp dword ptr [{work} + {scaled_z}]",
            "fld dword ptr [{work} + {one}]",
            "fsub st(0), st(2)",
            "fld st(0)",
            "fmul dword ptr [{a}]",
            "fld st(1)",
            "fmul dword ptr [{a} + 4]",
            "fstp dword ptr [{work} + {base_y}]",
            "fxch st(1)",
            "fmul dword ptr [{a} + 8]",
            "fstp dword ptr [{work} + {base_z}]",
            "fadd dword ptr [{work} + {scaled_x}]",
            "fstp dword ptr [{work} + {sums}]",
            "fld dword ptr [{work} + {base_y}]",
            "fadd st(0), st(1)",
            "fstp dword ptr [{work} + {sums} + 4]",
            "fstp st(0)",
            "fstp st(0)",
            "fld dword ptr [{work} + {base_z}]",
            "fadd dword ptr [{work} + {scaled_z}]",
            "fstp dword ptr [{work} + {sums} + 8]",
            "fnstsw ax";
            a = in(reg) a.as_ptr(), b = in(reg) b.as_ptr(),
            work = in(reg) &raw mut work, out("ax") arithmetic_status,
            arg = const core::mem::offset_of!(Interpolation, arg),
            low = const core::mem::offset_of!(Interpolation, low),
            high = const core::mem::offset_of!(Interpolation, high),
            one = const core::mem::offset_of!(Interpolation, one),
            temp_z = const core::mem::offset_of!(Interpolation, temp_z),
            scaled_x = const core::mem::offset_of!(Interpolation, scaled_x),
            scaled_z = const core::mem::offset_of!(Interpolation, scaled_z),
            base_y = const core::mem::offset_of!(Interpolation, base_y),
            base_z = const core::mem::offset_of!(Interpolation, base_z),
            sums = const core::mem::offset_of!(Interpolation, sums)
        );
        sums = work.sums;
    }

    let (out, status) = xy_copy(out, &sums, inverse, scratch, table, mxcsr);
    (
        out,
        status | ((low_status | high_status | arithmetic_status) & 0x003f),
    )
}
