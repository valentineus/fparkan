use crate::X87Stack;

pub mod blur;
pub mod compose;
pub mod construct;
pub mod copy;
pub mod cpu;
pub mod create;
pub mod draw;
pub mod draw_vb;
pub mod driver;
pub mod fast;
pub mod font_object;
pub mod mixer;
pub mod normal;
pub mod palette;
pub mod point;
pub mod polygon;
pub mod projection;
pub mod render;
pub mod resfile;
pub mod resource;
pub mod rows;
pub mod sound;
pub mod stages;
pub mod state;
pub mod technique;
pub mod texel;
pub mod texture;
pub mod texture_object;
pub mod vertex_buffer;
pub mod view;

/// Ngi32.dll RVA 0x1bd10. The 3DNow! entry of g_FastProc + 0x34.
pub fn normalize_1bd10(
    v: &mut [u32; 3],
    _scratch: &mut u32,
    _table: &[u32; 128],
    _mxcsr: &mut u32,
) -> u16 {
    #[cfg(target_arch = "x86")]
    use core::arch::x86::__cpuid;
    #[cfg(target_arch = "x86_64")]
    use core::arch::x86_64::__cpuid;
    assert!(
        __cpuid(0x8000_0000).eax >= 0x8000_0001 && __cpuid(0x8000_0001).edx >> 31 != 0,
        "Ngi32.dll RVA 0x1bd10 requires 3DNow!"
    );
    let constants = [0u32, 0x3f80_0000];
    let mut status = 0u16;
    x87!(
        "movq mm0, qword ptr [{v}]", "movd mm1, dword ptr [{v}+8]",
        "movq mm6, mm0", "pfmul mm0, mm0", "movq mm7, mm1", "pfmul mm1, mm1",
        "pfacc mm0, mm0", "movd mm2, dword ptr [{c}]", "pfadd mm0, mm1",
        "movd mm1, dword ptr [{c}+4]", "pfcmpeq mm2, mm0", "pand mm1, mm2",
        "pandn mm2, mm0", "por mm1, mm2", "pfrsqrt mm0, mm1",
        "pfmul mm6, mm0", "pfmul mm7, mm0", "movq qword ptr [{v}], mm6",
        "movd dword ptr [{v}+8], mm7", "femms", "fnstsw word ptr [{status}]";
        v = in(reg) v.as_mut_ptr(), c = in(reg) constants.as_ptr(),
        status = in(reg) &raw mut status
    );
    status
}

/// Ngi32.dll RVA 0x2ce60. ST(0) and status before the caller pops the result.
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

/// Ngi32.dll RVA 0x11320. AX captures the comparison status before
/// the division. The high half of EAX still holds the argument bits.
pub fn font_depth(planes: &[u32; 2], value: u32, out: &mut [u32; 4]) -> u32 {
    let result: u32;
    x87!(
        "fld dword ptr [{planes}]",
        "mov dword ptr [{out} + 12], 0x3f800000",
        "fst dword ptr [{out}]",
        "fld dword ptr [{planes} + 4]",
        "mov eax, dword ptr [{arg}]",
        "fst dword ptr [{out} + 4]",
        "fld st(0)",
        "mov dword ptr [{out} + 8], eax",
        "fmul st(0), st(2)",
        "fldz",
        "fcomp st(1)",
        "fnstsw ax",
        "test ah, 0x44",
        "jnp 2f",
        "fld st(1)",
        "fsub st(0), st(3)",
        "fmul dword ptr [{arg}]",
        "fsubr st(0), st(2)",
        "fdiv st(0), st(1)",
        "fstp dword ptr [{out} + 12]",
        "2:",
        "fstp st(0)",
        "fstp st(0)",
        "fstp st(0)";
        planes = in(reg) planes.as_ptr(), arg = in(reg) &raw const value,
        out = in(reg) out.as_mut_ptr(), out("eax") result
    );
    result
}

/// Ngi32.dll RVA 0x1b6e0 (ngiGetSinCos). Writes the cosine first. The
/// caller's x87 state goes in and out through `stack`: the status keeps C2
/// and the stack fault of large angles, and the two registers FSINCOS
/// filled keep their values after the pops.
pub fn ngi_get_sin_cos(stack: &mut X87Stack, angle: f64, pair: &mut [f32; 2]) {
    x87!(@stack stack;
        "fld qword ptr [{angle}]",
        "fsincos",
        "fstp dword ptr [{pair} + 4]",
        "fstp dword ptr [{pair}]";
        angle = in(reg) &raw const angle, pair = in(reg) pair.as_mut_ptr()
    );
}

/// Ngi32.dll RVA 0x1d560. On success, writes the intersection and returns 1.
/// The caller supplies the comparison threshold from RVA 0x37224.
pub fn segment_plane(
    plane: &[f32; 4],
    start: &[f32; 3],
    end: &[f32; 3],
    out: &mut [f32; 3],
    threshold: f32,
) -> u32 {
    let result: usize;
    x87!(
        "movups xmm0, [{plane}]",
        "movss xmm1, [{start} + 8]",
        "movhps xmm1, [{start}]",
        "movss xmm2, [{end} + 8]",
        "shufps xmm1, xmm1, 0x4e",
        "movhps xmm2, [{end}]",
        "shufps xmm2, xmm2, 0x4e",
        "movaps xmm3, xmm0",
        "subps xmm2, xmm1",
        "movss xmm6, [{threshold}]",
        "mulps xmm3, xmm2",
        "xor {end:e}, {end:e}",
        "movss xmm4, xmm3",
        "shufps xmm3, xmm3, 0xe1",
        "addss xmm4, xmm3",
        "shufps xmm3, xmm3, 0xfe",
        "addss xmm3, xmm4",
        "comiss xmm3, xmm6",
        "jae 2f",
        "mulps xmm0, xmm1",
        "movss xmm7, xmm3",
        "movaps xmm4, xmm0",
        "addss xmm0, [{plane} + 12]",
        "movaps xmm5, xmm4",
        "unpckhps xmm4, xmm4",
        "addss xmm0, xmm4",
        "shufps xmm5, xmm5, 0xfd",
        "addss xmm5, xmm0",
        "comiss xmm5, xmm6",
        "jbe 2f",
        "addss xmm7, xmm5",
        "comiss xmm7, xmm6",
        "ja 2f",
        // Refine the SSE reciprocal once before scaling the direction.
        "rcpss xmm4, xmm3",
        "movss xmm0, xmm4",
        "addss xmm0, xmm0",
        "mulss xmm4, xmm4",
        "mov {end:e}, 1",
        "mulss xmm4, xmm3",
        "subss xmm0, xmm4",
        "mulss xmm0, xmm5",
        "shufps xmm0, xmm0, 0",
        "mulps xmm2, xmm0",
        "subps xmm1, xmm2",
        "movlps [{out}], xmm1",
        "unpckhps xmm1, xmm1",
        "movss [{out} + 8], xmm1",
        "2:";
        plane = in(reg) plane.as_ptr(), start = in(reg) start.as_ptr(),
        // The original reuses EAX after its final load from the end point.
        end = inout(reg) end.as_ptr() as usize => result,
        out = in(reg) out.as_mut_ptr(), threshold = in(reg) &raw const threshold
    );
    result as u32
}

/// Ngi32.dll RVA 0x1e60 (mrnPointInPoly). A positive `count` requires
/// at least that many vertex pointers in `vertices`.
pub fn mrn_point_in_poly(
    normal: &[f32; 3],
    vertices: &[&[f32; 3]],
    count: i32,
    point: &[f32; 3],
) -> u32 {
    // Share one address for the normal and the comparison constant on x86.
    let normal = [normal[0], normal[1], normal[2], 0.0];
    let axis: u32;
    x87!(
        "mov {axis:e}, 0",
        "fld dword ptr [{normal}]",
        "fcom dword ptr [{normal} + 12]",
        "fld st(0)",
        "fnstsw ax",
        "test ah, 1",
        "jz 2f",
        "fchs",
        "2:",
        "fld dword ptr [{normal} + 4]",
        "fcom dword ptr [{normal} + 12]",
        "fnstsw ax",
        "test ah, 1",
        "jz 3f",
        "fchs",
        "3:",
        "fxch st(1)",
        "fcomp st(1)",
        "fnstsw ax",
        "fstp st(0)",
        // Even parity keeps the earlier axis for ties and unordered inputs.
        "test ah, 5",
        "jp 4f",
        "fstp st(0)",
        "mov {axis:e}, 1",
        "fld dword ptr [{normal} + 4]",
        "4:",
        "fcom dword ptr [{normal} + 12]",
        "fnstsw ax",
        "test ah, 1",
        "jz 5f",
        "fchs",
        "5:",
        "fld dword ptr [{normal} + 8]",
        "fcom dword ptr [{normal} + 12]",
        "fnstsw ax",
        "test ah, 1",
        "jz 6f",
        "fchs",
        "6:",
        "fxch st(1)",
        "fcomp st(1)",
        "fnstsw ax",
        "fstp st(0)",
        "test ah, 5",
        "jp 7f",
        "mov {axis:e}, 2",
        "7:";
        normal = in(reg) normal.as_ptr(),
        axis = out(reg) axis, out("ax") _
    );

    match axis {
        0 => {
            if count <= 0 {
                return 1;
            }
            let mut prev = vertices[count as usize - 1];
            for &cur in &vertices[..count as usize] {
                let status: u16;
                x87!(
                    "fld dword ptr [{prev} + 8]",
                    "fsub dword ptr [{cur} + 8]",
                    "fld dword ptr [{point} + 4]",
                    "fsub dword ptr [{prev} + 4]",
                    "fmulp",
                    "fld dword ptr [{cur} + 4]",
                    "fsub dword ptr [{prev} + 4]",
                    "fld dword ptr [{point} + 8]",
                    "fsub dword ptr [{prev} + 8]",
                    "fmulp",
                    "faddp",
                    "fmul dword ptr [{normal}]",
                    "fcomp dword ptr [{normal} + 12]",
                    "fnstsw ax";
                    prev = in(reg) prev.as_ptr(), cur = in(reg) cur.as_ptr(),
                    point = in(reg) point.as_ptr(), normal = in(reg) normal.as_ptr(),
                    out("ax") status
                );
                if status & 0x0500 == 0x0100 {
                    return 0;
                }
                prev = cur;
            }
        }
        1 => {
            if count <= 0 {
                return 1;
            }
            let mut prev = vertices[count as usize - 1];
            for &cur in &vertices[..count as usize] {
                let status: u16;
                x87!(
                    "fld dword ptr [{cur} + 8]",
                    "fsub dword ptr [{prev} + 8]",
                    "fld dword ptr [{point}]",
                    "fsub dword ptr [{prev}]",
                    "fmulp",
                    "fld dword ptr [{point} + 8]",
                    "fsub dword ptr [{prev} + 8]",
                    "fld dword ptr [{prev}]",
                    "fsub dword ptr [{cur}]",
                    "fmulp",
                    "faddp",
                    "fmul dword ptr [{normal} + 4]",
                    "fcomp dword ptr [{normal} + 12]",
                    "fnstsw ax";
                    prev = in(reg) prev.as_ptr(), cur = in(reg) cur.as_ptr(),
                    point = in(reg) point.as_ptr(), normal = in(reg) normal.as_ptr(),
                    out("ax") status
                );
                if status & 0x0500 == 0x0100 {
                    return 0;
                }
                prev = cur;
            }
        }
        _ => {
            if count <= 0 {
                return 1;
            }
            let mut prev = vertices[count as usize - 1];
            for &cur in &vertices[..count as usize] {
                let status: u16;
                x87!(
                    "fld dword ptr [{prev} + 4]",
                    "fsub dword ptr [{cur} + 4]",
                    "fld dword ptr [{point}]",
                    "fsub dword ptr [{prev}]",
                    "fmulp",
                    "fld dword ptr [{cur}]",
                    "fsub dword ptr [{prev}]",
                    "fld dword ptr [{point} + 4]",
                    "fsub dword ptr [{prev} + 4]",
                    "fmulp",
                    "faddp",
                    "fmul dword ptr [{normal} + 8]",
                    "fcomp dword ptr [{normal} + 12]",
                    "fnstsw ax";
                    prev = in(reg) prev.as_ptr(), cur = in(reg) cur.as_ptr(),
                    point = in(reg) point.as_ptr(), normal = in(reg) normal.as_ptr(),
                    out("ax") status
                );
                if status & 0x0500 == 0x0100 {
                    return 0;
                }
                prev = cur;
            }
        }
    }
    1
}

/// Ngi32.dll RVA 0x7030. Writes the projection matrix and the cached reciprocal
/// of the far plane. The near plane adjustment uses that rounded reciprocal.
/// The x87 state goes in and out through `stack`: the original leaves its
/// exception flags and the values of popped registers behind.
pub fn projection_matrix(
    stack: &mut X87Stack,
    viewport: [i32; 4],
    params: &[f32; 8],
    mode: u8,
    inverse_far: &mut f32,
    out: &mut [f32; 16],
) {
    *out = [0.0; 16];
    x87!(@stack stack;
        "fld1",
        "fdiv dword ptr [{params} + 4]",
        "fstp dword ptr [{inverse_far}]";
        params = in(reg) params.as_ptr(), inverse_far = in(reg) &raw mut *inverse_far
    );

    let depth = [*inverse_far, params[0], 1.0_f32];
    if mode != 0 {
        let mut half_angle = 0.0_f64;
        let half = 0.5_f32;
        x87!(@stack stack;
            "fld dword ptr [{params} + 28]",
            "fmul dword ptr [{half}]",
            "fstp qword ptr [{half_angle}]";
            params = in(reg) params.as_ptr(), half = in(reg) &raw const half,
            half_angle = in(reg) &raw mut half_angle
        );

        let mut sin_cos = [0.0; 2];
        ngi_get_sin_cos(stack, half_angle, &mut sin_cos);
        let dimensions = [
            viewport[2].wrapping_sub(viewport[0]),
            viewport[3].wrapping_sub(viewport[1]),
        ];
        x87!(@stack stack;
            "fld dword ptr [{depth}]",
            "fmul dword ptr [{depth} + 4]",
            "fsubr dword ptr [{depth} + 8]",
            "fdivr dword ptr [{sin_cos}]",
            "fld dword ptr [{sin_cos} + 4]",
            "fstp dword ptr [{out}]",
            "fild dword ptr [{dimensions}]",
            "fmul dword ptr [{sin_cos} + 4]",
            "fidiv dword ptr [{dimensions} + 4]",
            "fstp dword ptr [{out} + 20]",
            "fst dword ptr [{out} + 40]",
            "movss xmm0, dword ptr [{sin_cos}]",
            "movss dword ptr [{out} + 44], xmm0",
            "fmul dword ptr [{depth} + 4]",
            "fchs",
            "fstp dword ptr [{out} + 56]";
            sin_cos = in(reg) sin_cos.as_ptr(), dimensions = in(reg) dimensions.as_ptr(),
            depth = in(reg) depth.as_ptr(), out = in(reg) out.as_mut_ptr()
        );
    } else {
        x87!(@stack stack;
            "fld1",
            "fdiv dword ptr [{params} + 16]",
            "fld st(0)",
            "fmul dword ptr [{params} + 24]",
            "fadd st(0), st(0)",
            "fstp dword ptr [{out}]",
            "fld dword ptr [{params} + 8]",
            "fadd st(0), st(0)",
            "fadd dword ptr [{params} + 16]",
            "fmul st(0), st(1)",
            "fstp dword ptr [{out} + 32]",
            "fstp st(0)",
            "fld1",
            "fdiv dword ptr [{params} + 20]",
            "fld st(0)",
            "fmul dword ptr [{params} + 24]",
            "fadd st(0), st(0)",
            "fstp dword ptr [{out} + 20]",
            "fld dword ptr [{params} + 12]",
            "fadd st(0), st(0)",
            "fadd dword ptr [{params} + 20]",
            "fmul st(0), st(1)",
            "fchs",
            "fstp dword ptr [{out} + 36]",
            "fstp st(0)",
            "fld dword ptr [{depth}]",
            "fmul dword ptr [{depth} + 4]",
            "fsubr dword ptr [{depth} + 8]",
            "fdivr dword ptr [{depth} + 8]",
            "fst dword ptr [{out} + 40]",
            "fmul dword ptr [{depth} + 4]",
            "fchs",
            "fstp dword ptr [{out} + 56]";
            params = in(reg) params.as_ptr(), depth = in(reg) depth.as_ptr(),
            out = in(reg) out.as_mut_ptr()
        );
        out[11] = 1.0;
    }
}

/// Ngi32.dll RVA 0x9450. Copies the camera basis in view coordinates and
/// computes the translation with the original x87 multiply and add order.
/// The x87 state goes in and out through `stack`.
pub fn view_matrix(stack: &mut X87Stack, camera: &[f32; 16], out: &mut [f32; 16]) {
    for row in [0, 4, 8] {
        x87!(@stack stack;
            "fld dword ptr [{camera_y}]",
            "fchs",
            "fstp dword ptr [{out}]";
            camera_y = in(reg) &raw const camera[row + 1], out = in(reg) &raw mut out[row]
        );
        out[row + 1] = camera[row + 2];
        out[row + 2] = camera[row];
        out[row + 3] = 0.0;
    }

    x87!(@stack stack;
        "fld dword ptr [{camera}]",
        "fmul dword ptr [{camera} + 12]",
        "fld dword ptr [{camera} + 44]",
        "fmul dword ptr [{camera} + 32]",
        "faddp st(1), st(0)",
        "fld dword ptr [{camera} + 28]",
        "fmul dword ptr [{camera} + 16]",
        "faddp st(1), st(0)",
        "fchs",
        "fstp dword ptr [{out} + 56]",
        "fld dword ptr [{camera} + 44]",
        "fmul dword ptr [{camera} + 36]",
        "fld dword ptr [{camera} + 28]",
        "fmul dword ptr [{camera} + 20]",
        "faddp st(1), st(0)",
        "fld dword ptr [{camera} + 4]",
        "fmul dword ptr [{camera} + 12]",
        "faddp st(1), st(0)",
        "fstp dword ptr [{out} + 48]",
        "fld dword ptr [{camera} + 44]",
        "fmul dword ptr [{camera} + 40]",
        "fld dword ptr [{camera} + 28]",
        "fmul dword ptr [{camera} + 24]",
        "faddp st(1), st(0)",
        "fld dword ptr [{camera} + 12]",
        "fmul dword ptr [{camera} + 8]",
        "faddp st(1), st(0)",
        "fchs",
        "fstp dword ptr [{out} + 52]";
        camera = in(reg) camera.as_ptr(), out = in(reg) out.as_mut_ptr()
    );
    out[15] = 1.0;
}
