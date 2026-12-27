//! Behavior.dll movement entry and its self-contained arithmetic helpers.
//!
//! The original owner contains pointers. The borrowed source arguments resolve
//! those pointers at the caller, preserving the native word offsets.

use crate::X87Stack;

pub mod step;

/// Behavior.dll RVA 0x0cad0. The second stack argument is passed unchanged to
/// 0x1fc00, whose receiver is the embedded object at owner + 0x220.
/// When the global gate is open, the owner must cover bytes 0..0xafc.
pub fn dispatch_0cad0(
    global_5d378: u32,
    owner: &mut [u32],
    argument: u32,
    step_1fc00: impl FnOnce(&mut [u32], u32),
) {
    if global_5d378 != 0 {
        return;
    }
    assert!(
        owner.len() >= 0xafc / 4,
        "Behavior.dll RVA 0x0cad0 requires owner through +0xafb"
    );
    if owner[0xaf8 / 4] & 0x8000_0000 != 0 {
        return;
    }
    if owner[0xa04 / 4] as u8 & 0x10 == 0 {
        return;
    }
    step_1fc00(&mut owner[0x220 / 4..], argument);
}

/// Behavior.dll RVA 0x1f4b0. `source_614` is the six-word region
/// beginning at the resolved owner's +0x614. Only words 0, 1, 4 and 5
/// are read. `object` begins at the receiver of this function.
pub fn prepare_limits_1f4b0(object: &mut [u32; 57], source_614: &[u32; 6], stack: &mut X87Stack) {
    let forward = source_614[0];
    let reverse = source_614[1];
    let speed = source_614[4];
    object[0x84 / 4] = forward;
    object[0x88 / 4] = reverse;
    object[0x8c / 4] = speed;
    object[0xa4 / 4] = speed;
    object[0xb0 / 4] = speed;
    object[0x90 / 4] = source_614[5];
    object[0x9c / 4] = 0x3fc9_0ff1;
    object[0xb8 / 4] = forward;
    object[0xc4 / 4] = 0x3fc9_0ff1;
    object[0xe0 / 4] = source_614[5];
    object[0x98 / 4] = 0;
    object[0xb4 / 4] = 0;
    object[0xd4 / 4] = 0;
    object[0xdc / 4] = 0;
    object[0xc0 / 4] = 0x3f20_d98e;
    object[0xcc / 4] = forward;
    object[0xc8 / 4] = 0;

    // The three multiplications use the constants at 0x597e8, 0x597f4
    // and 0x595c0, with a separate single-precision store after each.
    let constants = [0x3e4c_cccd_u32, 0x3f19_999a, 0x3f00_0000];
    x87!(@stack stack;
        "fld dword ptr [{object} + 0x8c]",
        "fmul dword ptr [{constants}]",
        "fstp dword ptr [{object} + 0xa0]",
        "fld dword ptr [{object} + 0x8c]",
        "fmul dword ptr [{constants} + 4]",
        "fstp dword ptr [{object} + 0xac]",
        "fld dword ptr [{object} + 0x84]",
        "fmul dword ptr [{constants} + 8]",
        "fstp dword ptr [{object} + 0xd8]";
        object = in(reg) object.as_mut_ptr(), constants = in(reg) constants.as_ptr()
    );
}

/// Behavior.dll RVA 0x1f8c0. `source` resolves the pointer at object +0x38.
/// Only its XY components are read. The result pointer is the caller's
/// output vector, whose Z word is unconditionally cleared.
pub fn project_motion_1f8c0(
    object: &[u32; 57],
    source: &[u32; 6],
    velocity: &[u32; 3],
    output: &mut [u32; 3],
    stack: &mut X87Stack,
) {
    let one = 0x3f80_0000_u32;
    let mut temporary = [0_u32; 2];
    x87!(@stack stack;
        "fld dword ptr [{source}]",
        "fsub dword ptr [{object} + 0x40]",
        "fld dword ptr [{source} + 4]",
        "fsub dword ptr [{object} + 0x44]",
        "fld st(0)",
        "fmul st(0), st(1)",
        "fld st(2)",
        "fmul st(0), st(3)",
        "faddp st(1), st(0)",
        "mov dword ptr [{output} + 8], 0",
        "fld st(1)",
        "fmul dword ptr [{velocity} + 4]",
        "fld st(3)",
        "fmul dword ptr [{velocity}]",
        "faddp st(1), st(0)",
        "fstp dword ptr [{temporary} + 4]",
        "fld st(2)",
        "fmul dword ptr [{object} + 0x44]",
        "fld st(2)",
        "fmul dword ptr [{object} + 0x40]",
        "fsubp st(1), st(0)",
        "fstp dword ptr [{temporary}]",
        "fdivr dword ptr [{one}]",
        "fld dword ptr [{temporary} + 4]",
        "fmul st(0), st(3)",
        "fld dword ptr [{temporary}]",
        "fmul st(0), st(3)",
        "fsubp st(1), st(0)",
        "fmul st(0), st(1)",
        "fsub dword ptr [{velocity}]",
        "fstp dword ptr [{output}]",
        "fld dword ptr [{temporary} + 4]",
        "fmul st(0), st(2)",
        "fld dword ptr [{temporary}]",
        "fmul st(0), st(4)",
        "faddp st(1), st(0)",
        "fmul st(0), st(1)",
        "fsub dword ptr [{velocity} + 4]",
        "fstp dword ptr [{output} + 4]",
        "fstp st(0)",
        "fstp st(0)",
        "fstp st(0)";
        source = in(reg) source.as_ptr(), object = in(reg) object.as_ptr(),
        velocity = in(reg) velocity.as_ptr(), output = in(reg) output.as_mut_ptr(),
        temporary = in(reg) temporary.as_mut_ptr(), one = in(reg) &raw const one
    );
}

/// Behavior.dll RVA 0x20090. Tests whether the requested motion should
/// continue. The original's second stack argument is unused.
pub fn continue_motion_20090(
    object: &[u32; 57],
    requested: &[u32; 3],
    stack: &mut X87Stack,
) -> bool {
    if object[0x30 / 4] == 0 {
        return true;
    }

    let constants = [0x3f80_0000_u32, 0];
    // XY position difference, intermediate spills, and the boolean result.
    let mut work = [0_u32; 7];
    x87!(@stack stack;
        "fld dword ptr [{object} + 0x78]",
        "fcomp dword ptr [{constants}]",
        "fnstsw ax",
        "test ah, 0x5",
        "jnp 2f",
        "fld dword ptr [{object} + 0x5c]",
        "fcomp dword ptr [{constants}]",
        "fnstsw ax",
        "test ah, 0x5",
        "jp 3f",
        "fld dword ptr [{object} + 0x6c]",
        "fld dword ptr [{object} + 0x70]",
        "fld dword ptr [{object} + 0x74]",
        "fstp dword ptr [{work} + 8]",
        "fld dword ptr [{object} + 0x4c]",
        "fsub st(0), st(2)",
        "fstp dword ptr [{work} + 12]",
        "fld dword ptr [{object} + 0x50]",
        "fsub st(0), st(1)",
        "fstp dword ptr [{work} + 16]",
        "fstp st(0)",
        "fstp st(0)",
        "fld dword ptr [{object} + 0x54]",
        "fsub dword ptr [{work} + 8]",
        "fstp dword ptr [{work} + 20]",
        "mov eax, dword ptr [{work} + 12]",
        "mov dword ptr [{work}], eax",
        "mov eax, dword ptr [{work} + 16]",
        "mov dword ptr [{work} + 4], eax",
        "mov eax, dword ptr [{work} + 20]",
        "mov dword ptr [{work} + 8], eax",
        "jmp 4f",
        "3:",
        "fld dword ptr [{object} + 0x80]",
        "fld st(0)",
        "fmul dword ptr [{object} + 0x6c]",
        "fld st(1)",
        "fmul dword ptr [{object} + 0x70]",
        "fstp dword ptr [{work} + 4]",
        "fxch st(1)",
        "fmul dword ptr [{object} + 0x74]",
        "fstp dword ptr [{work} + 8]",
        "fld dword ptr [{object} + 0x4c]",
        "fsub st(0), st(1)",
        "fstp dword ptr [{work} + 12]",
        "fstp st(0)",
        "fld dword ptr [{object} + 0x50]",
        "fsub dword ptr [{work} + 4]",
        "fstp dword ptr [{work} + 16]",
        "fld dword ptr [{object} + 0x54]",
        "fsub dword ptr [{work} + 8]",
        "fstp dword ptr [{work} + 20]",
        "mov eax, dword ptr [{work} + 12]",
        "mov dword ptr [{work}], eax",
        "mov eax, dword ptr [{work} + 16]",
        "mov dword ptr [{work} + 4], eax",
        "mov eax, dword ptr [{work} + 20]",
        "mov dword ptr [{work} + 8], eax",
        "4:",
        "fld dword ptr [{work}]",
        "fsub dword ptr [{requested}]",
        "fld dword ptr [{work} + 4]",
        "fsub dword ptr [{requested} + 4]",
        "fld dword ptr [{object} + 0x74]",
        "fld dword ptr [{object} + 0x70]",
        "fld dword ptr [{object} + 0x6c]",
        "fld st(0)",
        "fmul st(0), st(1)",
        "fld st(2)",
        "fmul st(0), st(3)",
        "faddp st(1), st(0)",
        "fld st(3)",
        "fmul st(0), st(4)",
        "faddp st(1), st(0)",
        "fsqrt",
        "fstp st(3)",
        "fstp st(0)",
        "fstp st(0)",
        "fdivr dword ptr [{constants}]",
        "fld st(0)",
        "fmul dword ptr [{object} + 0x6c]",
        "fxch st(1)",
        "fmul dword ptr [{object} + 0x70]",
        "fmul st(0), st(2)",
        "fxch st(1)",
        "fmul st(0), st(3)",
        "faddp st(1), st(0)",
        "fcomp dword ptr [{constants}]",
        "fnstsw ax",
        "test ah, 0x5",
        "jp 5f",
        "fstp st(0)",
        "fstp st(0)",
        "jmp 2f",
        "5:",
        "fmul dword ptr [{object} + 0x70]",
        "fxch st(1)",
        "fmul dword ptr [{object} + 0x6c]",
        "faddp st(1), st(0)",
        "fcomp dword ptr [{constants} + 4]",
        "fnstsw ax",
        "and eax, 0x4100",
        "jnz 2f",
        "mov dword ptr [{work} + 24], 0",
        "jmp 6f",
        "2:",
        "mov dword ptr [{work} + 24], 1",
        "6:";
        object = in(reg) object.as_ptr(), requested = in(reg) requested.as_ptr(),
        constants = in(reg) constants.as_ptr(), work = in(reg) work.as_mut_ptr(),
        out("eax") _
    );
    work[6] != 0
}

#[cfg(test)]
mod tests;
