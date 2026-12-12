// Terrain.dll RVA 0x55e80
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
