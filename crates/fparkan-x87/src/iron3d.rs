use crate::{fld32, fsin, fst32};

pub mod instrument;
pub mod pool;
pub mod volume;

/// iron3d.dll RVA 0x5ba60, return the global game interface pointer.
pub fn get_i_game_5ba60(global_10a5f8: &u32) -> u32 {
    *global_10a5f8
}

/// iron3d.dll RVA 0xa1920 @0xa1956, delete the landscape held by the game.
pub fn release_landscape_a1956(
    scene: &mut u32,
    delete_game_object: impl FnOnce(&mut u32, u32, u32) -> u32,
) -> u32 {
    let address = *scene;
    if address == 0 {
        return 0;
    }
    let eax = delete_game_object(scene, address, 1);
    *scene = 0;
    eax
}

#[cfg(test)]
mod close_tests;

/// iron3d.dll RVA 0x3fa10 @0x3fa4a..0x3fa70.
pub fn altitude_3fa4a(stack: &mut crate::X87Stack, level: u32, z: u32) -> i64 {
    let mut altitude = 0_i64;
    x87!(@stack stack;
        "fld dword ptr [{level}]",
        "fld dword ptr [{z}]",
        "fsub st(0), st(1)",
        "fistp qword ptr [{altitude}]",
        "fstp st(0)";
        level = in(reg) &raw const level,
        z = in(reg) &raw const z,
        altitude = in(reg) &raw mut altitude
    );
    altitude
}

/// iron3d.dll RVA 0xb8f90. __allmul, EDX:EAX.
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

/// iron3d.dll RVA 0xbba30. ST(0) and status before the caller pops the result.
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

// iron3d.dll RVA 0xcd150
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
        "test ah, 5",
        "jnp 2f",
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

/// iron3d.dll RVA 0x41270. Constant at RVA 0xe5db8, destination at 0x10918c.
pub fn init_sine(destination: &mut f32) {
    *destination = fst32(fsin(fld32(f32::from_bits(0x3f06_0a92))));
}

/// iron3d.dll RVA 0x745f0. Each frame holds its left and bottom edges.
/// Returns the address left in EAX and the final x87 status word.
pub fn project_map(
    point: [i32; 2],
    extent: f32,
    layout: u8,
    frames: [[i32; 2]; 2],
    output: &mut [i32; 2],
) -> (&mut i32, u16) {
    // The last two DWORDs are the constants at RVAs 0xe59cc and 0xe64cc.
    let source = [
        point[0] as u32,
        point[1] as u32,
        extent.to_bits(),
        0x3f80_0000,
        0x4380_0000,
    ];
    let mut xy = [0i64; 2];
    let mut status = 0u16;
    // All five reads are inside source. Each FISTP writes a full i64.
    x87!(
        "fld dword ptr [{src} + 8]",
        "fdivr dword ptr [{src} + 12]",
        "fild dword ptr [{src}]",
        "fmul dword ptr [{src} + 16]",
        "fmul st(0), st(1)",
        "fistp qword ptr [{xy}]",
        "fild dword ptr [{src} + 4]",
        "fmul dword ptr [{src} + 16]",
        "fmul st(0), st(1)",
        "fistp qword ptr [{xy} + 8]",
        "fstp st(0)",
        "fnstsw word ptr [{sw}]";
        src = in(reg) source.as_ptr(), xy = in(reg) xy.as_mut_ptr(), sw = in(reg) &raw mut status
    );
    let [left, bottom] = if layout == 0 { frames[0] } else { frames[1] };
    output[0] = left.wrapping_add(xy[0] as i32).wrapping_add(5);
    output[1] = bottom.wrapping_sub(xy[1] as i32).wrapping_sub(5);
    (&mut output[1], status)
}
