use crate::control::set_control_word;
use crate::X87Stack;

/// Terrain.dll RVA 0x5ba3c and Control.dll RVA 0x34d21, __frnd.
pub(crate) fn frnd(stack: &mut X87Stack, control: &mut u16, bits: u64) {
    let mut scratch = 0u64;
    x87!(@stack stack, control;
        "fld qword ptr [{bits}]",
        "frndint",
        "fstp qword ptr [{scratch}]",
        "fld qword ptr [{scratch}]";
        bits = in(reg) &raw const bits, scratch = in(reg) &raw mut scratch
    );
}

/// Terrain.dll RVA 0x5ba77, classify the raw binary64 word.
fn special_type_5ba77(bits: u64) -> u32 {
    let lo = bits as u32;
    let hi = (bits >> 32) as u32;
    if hi == 0x7ff00000 && lo == 0 {
        return 1;
    }
    if hi == 0xfff00000 && lo == 0 {
        return 2;
    }
    match (hi >> 16) & 0x7ff8 {
        0x7ff8 => 3,
        0x7ff0 if hi & 0x7ffff != 0 || lo != 0 => 4,
        _ => 0,
    }
}

/// Terrain.dll RVA 0x583b3, floor at entry and exit CW 0x007f.
pub fn floor_583b3(stack: &mut X87Stack, errno: &mut u32, bits: u64) {
    round_integer(stack, errno, bits, 0x173f);
}

/// Control.dll RVA 0x3338a and Terrain.dll RVA 0x58b24. Ceiling at CW 0x007f.
pub fn ceil_3338a(stack: &mut X87Stack, errno: &mut u32, bits: u64) {
    round_integer(stack, errno, bits, 0x1b3f);
}

fn round_integer(stack: &mut X87Stack, errno: &mut u32, bits: u64, rounding: u16) {
    let (old, mut control, _) = set_control_word(0x007f, 0, u32::from(rounding), &mut 0xffff);
    let arg = roundtrip_m64(stack, &mut control, bits);
    if (bits >> 48) & 0x7ff0 == 0x7ff0 {
        match special_type_5ba77(arg) {
            1 | 2 => restore_and_load(stack, control, old, bits),
            3 => {
                let forwarded = roundtrip_m64(stack, &mut control, bits);
                nan_5b387(stack, errno, control, old, forwarded);
            }
            _ if rounding == 0x173f => {
                panic!("Terrain.dll RVA 0x5841c: unsupported exception at 0x5b3da")
            }
            _ => panic!("Control.dll RVA 0x333f3: unsupported exception at 0x346bf"),
        }
        return;
    }

    frnd(stack, &mut control, arg);
    let mut rounded = 0u64;
    let control_ref = &mut control;
    let status: u16;
    x87!(@stack stack, control_ref;
        "fstp qword ptr [{rounded}]",
        "fld qword ptr [{rounded}]",
        "fcomp qword ptr [{bits}]",
        "fnstsw ax";
        rounded = in(reg) &raw mut rounded, bits = in(reg) &raw const bits, out("ax") status
    );
    if status & 0x4000 != 0 || old & 0x20 != 0 {
        restore_and_load(stack, control, old, rounded);
    } else if rounding == 0x173f {
        panic!("Terrain.dll RVA 0x58461: unsupported unmasked precision exception at 0x5b3da");
    } else {
        panic!("Control.dll RVA 0x33438: unsupported unmasked precision exception at 0x346bf");
    }
}

/// Terrain.dll RVA 0x583b3 @0x583cb..0x583df and @0x583f9..0x583ff.
fn roundtrip_m64(stack: &mut X87Stack, control: &mut u16, bits: u64) -> u64 {
    let mut result = 0u64;
    x87!(@stack stack, control;
        "fld qword ptr [{bits}]", "fstp qword ptr [{result}]";
        bits = in(reg) &raw const bits, result = in(reg) &raw mut result
    );
    result
}

/// Terrain.dll RVA 0x583b3 @0x58410..0x58415 and @0x58450..0x58455,
/// and RVA 0x5b387 @0x5b3ce..0x5b3d3.
fn restore_and_load(stack: &mut X87Stack, current: u16, old: u32, bits: u64) {
    let (_, mut restored, _) = set_control_word(current, 0, old, &mut 0xffff);
    let control = &mut restored;
    x87!(@stack stack, control; "fld qword ptr [{bits}]"; bits = in(reg) &raw const bits);
}

/// Terrain.dll RVA 0x5b387, the GOG matherr path with [0x71230] = 0x2694.
fn nan_5b387(stack: &mut X87Stack, errno: &mut u32, control: u16, old: u32, forwarded: u64) {
    // The alternate handler at 0x5b93c belongs to the branch where this word is zero.
    *errno = 0x21;
    restore_and_load(stack, control, old, forwarded);
}

#[cfg(test)]
mod tests;
