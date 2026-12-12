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
