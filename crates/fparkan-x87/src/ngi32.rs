/// Ngi32.dll RVA 0x1b6e0 (ngiGetSinCos). The original takes an empty
/// x87 stack and writes the cosine first. Return the post-store status
/// for comparison, including C2 and stack underflow for large angles.
pub fn ngi_get_sin_cos(angle: f64, pair: &mut [f32; 2]) -> u16 {
    let mut status = 0_u16;
    x87!(
        "fld qword ptr [{angle}]",
        "fsincos",
        "fstp dword ptr [{pair} + 4]",
        "fstp dword ptr [{pair}]",
        "fnstsw word ptr [{status}]";
        angle = in(reg) &raw const angle, pair = in(reg) pair.as_mut_ptr(),
        status = in(reg) &raw mut status
    );
    status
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
