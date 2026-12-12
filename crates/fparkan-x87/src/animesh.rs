/// AniMesh.dll RVA 0x11eb0. The result is stored at RVA 0x269c0.
pub fn normal_scale() -> f32 {
    let mut scale = 0.0_f32;
    x87!(
        "fld dword ptr [{one}]",
        "fdiv dword ptr [{divisor}]",
        "fstp dword ptr [{scale}]";
        one = in(reg) &1.0_f32, divisor = in(reg) &32767.0_f32,
        scale = in(reg) &raw mut scale
    );
    scale
}

/// AniMesh.dll RVA 0xee40. Three DWORD copies, including signaling NaNs.
pub fn vector(x: f32, y: f32, z: f32) -> [f32; 3] {
    [x, y, z]
}

/// AniMesh.dll RVA 0xe3b0. Products are pushed Z first and popped X first.
pub fn scale_vector(v: &[f32; 3], factor: f32) -> [f32; 3] {
    let mut out = [0.0_f32; 3];
    x87!(
        "fld dword ptr [{factor}]",
        "fmul dword ptr [{v} + 8]",
        "fld dword ptr [{factor}]",
        "fmul dword ptr [{v} + 4]",
        "fld dword ptr [{factor}]",
        "fmul dword ptr [{v}]",
        "fstp dword ptr [{out}]",
        "fstp dword ptr [{out} + 4]",
        "fstp dword ptr [{out} + 8]";
        factor = in(reg) &raw const factor, v = in(reg) v.as_ptr(),
        out = in(reg) out.as_mut_ptr()
    );
    out
}

/// AniMesh.dll RVA 0xf260. Z passes through ST(0) while X and Y are copied.
pub fn plane(normal: &[f32; 3], anchor: &[f32; 3]) -> [f32; 4] {
    let mut out = [normal[0], normal[1], 0.0, 0.0];
    x87!(
        "fld dword ptr [{normal} + 8]",
        "fst dword ptr [{out} + 8]",
        "fmul dword ptr [{anchor} + 8]",
        "fld dword ptr [{anchor} + 4]",
        "fmul dword ptr [{out} + 4]",
        "faddp st(1), st(0)",
        "fld dword ptr [{out}]",
        "fmul dword ptr [{anchor}]",
        "faddp st(1), st(0)",
        "fchs",
        "fstp dword ptr [{out} + 12]";
        normal = in(reg) normal.as_ptr(), anchor = in(reg) anchor.as_ptr(),
        out = in(reg) out.as_mut_ptr()
    );
    out
}
