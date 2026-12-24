use crate::{fcos, fld32, fld64, fsqrt, fst32, Real, X87Stack};

pub mod hemisphere;

/// Terrain.dll RVA 0x5e840. __allmul, EDX:EAX.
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

/// Terrain.dll RVA 0x5efb0. ST(0) and status before the caller pops the result.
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

/// Terrain.dll RVA 0x603c0. __allshl, EDX:EAX and the final ECX.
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

pub mod buffering_camera;
pub mod camera;
pub mod frustum;
pub mod landscape;
pub mod projection;
pub mod scene;
pub mod shadow;
pub mod sky;
pub mod sun;
pub mod sun_params;
pub mod waves;

/// Terrain.dll RVA 0x246a0, distance arithmetic at 0x24725..0x24770
/// after the first indexed vertex has been read in world space.
pub fn packet_distance(
    vertex: [f32; 3],
    camera: [f32; 3],
    scratch: &mut u32,
    mxcsr: &mut u32,
) -> (Real, u16) {
    let mut stack = X87Stack::EMPTY;
    packet_distance_on_stack(
        &mut stack,
        vertex.map(f32::to_bits),
        camera.map(f32::to_bits),
        scratch,
        mxcsr,
    );
    (stack.st[0], stack.status)
}

/// Terrain.dll RVA 0x246a0, distance arithmetic at 0x24725..0x24770
/// on the caller's stack, after the indexed vertex is in world space.
pub fn packet_distance_on_stack(
    stack: &mut X87Stack,
    vertex: [u32; 3],
    camera: [u32; 3],
    scratch: &mut u32,
    mxcsr: &mut u32,
) {
    let mut factor = 0_u32;
    let mut input = 0_u32;
    x87!(@stack stack;
        "fld dword ptr [{camera}]",
        "fsub dword ptr [{vertex}]",
        "fld dword ptr [{camera} + 4]",
        "fsub dword ptr [{vertex} + 4]",
        "fld dword ptr [{camera} + 8]",
        "fsub dword ptr [{vertex} + 8]",
        "fld st(0)",
        "fmul st(0), st(1)",
        "fld st(2)",
        "fmul st(0), st(3)",
        "faddp st(1), st(0)",
        "fld st(3)",
        "fmul st(0), st(4)",
        "faddp st(1), st(0)",
        "fst dword ptr [{factor}]",
        "fstp st(3)",
        "fstp st(0)",
        "fstp st(0)",
        "fstp dword ptr [{input}]";
        camera = in(reg) camera.as_ptr(), vertex = in(reg) vertex.as_ptr(),
        factor = in(reg) &raw mut factor, input = in(reg) &raw mut input
    );

    crate::ngi32::normal::rsqrt_1d6d0_stack(stack, input, scratch, mxcsr);
    stack.fmul_m32(factor);
}

/// Terrain.dll RVA 0x6210. Constant at RVA 0x64208, destination at 0x718f0.
pub fn init_cosine(destination: &mut f32) {
    *destination = fst32(fcos(fld32(f32::from_bits(0x3f49_0fdb))));
}

/// Terrain.dll RVA 0x44c80. Constant at RVA 0x65d90, destination at 0x73030.
pub fn init_sqrt_two(destination: &mut f32) {
    *destination = fst32(fsqrt(fld64(2.0)));
}

/// Terrain.dll RVA 0x58e14 (__ftol). Temporarily set both rounding bits,
/// then restore the original word before returning EDX:EAX.
pub fn ftol(value: Real) -> i64 {
    let mut words = [0_u16; 2];
    let mut result = 0_i64;
    x87!(
        "fld tbyte ptr [{value}]",
        "fstcw word ptr [{words}]",
        "mov ax, word ptr [{words}]",
        "or ah, 0x0c",
        "mov word ptr [{words} + 2], ax",
        "fldcw word ptr [{words} + 2]",
        "fistp qword ptr [{result}]",
        "fldcw word ptr [{words}]";
        value = in(reg) &raw const value, words = in(reg) words.as_mut_ptr(),
        result = in(reg) &raw mut result, out("ax") _
    );
    result
}
