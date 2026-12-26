use crate::X87Stack;

// The byte-addressed entry also serves callers that share a matrix with the
// source or destination. Keep one implementation of the native SSE loop.
pub use crate::ngi32::fast::{transform_array_1d280, transform_points_1d280};

#[repr(C, align(16))]
struct Matrix([u32; 12]);

// Ngi32.dll RVA 0x24180
pub fn transform_24180(matrix: &[u32; 12], point: &mut [u32; 3], _flush_to_zero: bool) {
    x87!(
        "fld dword ptr [{point}]",
        "fsub dword ptr [{matrix} + 0x0c]",
        "fld dword ptr [{point} + 4]",
        "fsub dword ptr [{matrix} + 0x1c]",
        "fld st(1)",
        "fmul dword ptr [{matrix}]",
        "fld dword ptr [{point} + 8]",
        "fsub dword ptr [{matrix} + 0x2c]",
        "fld st(2)",
        "fmul dword ptr [{matrix} + 0x10]",
        "fld st(1)",
        "fmul dword ptr [{matrix} + 0x20]",
        "fxch st(3)",
        "faddp st(1), st(0)",
        "fld st(4)",
        "fmul dword ptr [{matrix} + 4]",
        "fxch st(1)",
        "faddp st(3), st(0)",
        "fld st(3)",
        "fmul dword ptr [{matrix} + 0x14]",
        "fld st(2)",
        "fmul dword ptr [{matrix} + 0x24]",
        "fxch st(4)",
        "fstp dword ptr [{point}]",
        "faddp st(1), st(0)",
        "fxch st(4)",
        "fmul dword ptr [{matrix} + 8]",
        "fxch st(2)",
        "faddp st(4), st(0)",
        "fmul dword ptr [{matrix} + 0x28]",
        "fxch st(2)",
        "fmul dword ptr [{matrix} + 0x18]",
        "fxch st(2)",
        "faddp st(1), st(0)",
        "fxch st(2)",
        "fstp dword ptr [{point} + 4]",
        "faddp st(1), st(0)",
        "fstp dword ptr [{point} + 8]";
        matrix = in(reg) matrix.as_ptr(),
        point = in(reg) point.as_mut_ptr()
    );
}

// Ngi32.dll RVA 0x1f850
pub fn transform_1f850(matrix: &[u32; 12], point: &mut [u32; 3], _flush_to_zero: bool) {
    x87!(
        "fld dword ptr [{point}]",
        "fsub dword ptr [{matrix} + 0x0c]",
        "fld dword ptr [{matrix}]",
        "fmul st(0), st(1)",
        "fld dword ptr [{point} + 8]",
        "fsub dword ptr [{matrix} + 0x2c]",
        "fld dword ptr [{matrix} + 4]",
        "fmul st(0), st(3)",
        "fld dword ptr [{point} + 4]",
        "fsub dword ptr [{matrix} + 0x1c]",
        "fld dword ptr [{matrix} + 8]",
        "fmulp st(5), st(0)",
        "fld dword ptr [{matrix} + 0x10]",
        "fmul st(0), st(1)",
        "faddp st(4), st(0)",
        "fld dword ptr [{matrix} + 0x14]",
        "fmul st(0), st(1)",
        "faddp st(2), st(0)",
        "fmul dword ptr [{matrix} + 0x18]",
        "faddp st(4), st(0)",
        "fld dword ptr [{matrix} + 0x20]",
        "fmul st(0), st(2)",
        "faddp st(3), st(0)",
        "fld dword ptr [{matrix} + 0x24]",
        "fmul st(0), st(2)",
        "faddp st(1), st(0)",
        "fstp dword ptr [{point} + 4]",
        "fmul dword ptr [{matrix} + 0x28]",
        "faddp st(2), st(0)",
        "fstp dword ptr [{point}]",
        "fstp dword ptr [{point} + 8]";
        matrix = in(reg) matrix.as_ptr(),
        point = in(reg) point.as_mut_ptr()
    );
}

// Ngi32.dll RVA 0x1d090
pub fn transform_1d090(matrix: &[u32; 12], point: &mut [u32; 3], flush_to_zero: bool) {
    let matrix = Matrix(*matrix);
    let mxcsr: u32 = if flush_to_zero { 0x9f80 } else { 0x1f80 };
    x87!(
        "ldmxcsr dword ptr [{mxcsr}]",
        "movaps xmm5, xmmword ptr [{matrix}]",
        "movaps xmm6, xmmword ptr [{matrix} + 0x10]",
        "movaps xmm4, xmm5",
        "movaps xmm7, xmmword ptr [{matrix} + 0x20]",
        "movhlps xmm4, xmm6",
        "movss xmm0, dword ptr [{point} + 8]",
        "movaps xmm3, xmm7",
        "movhps xmm0, qword ptr [{point}]",
        "shufps xmm3, xmm4, 0x7f",
        "subps xmm0, xmm3",
        "movaps xmm1, xmm0",
        "shufps xmm0, xmm0, 0x0aa",
        "mulps xmm0, xmm5",
        "movaps xmm2, xmm1",
        "shufps xmm1, xmm1, 0x0ff",
        "mulps xmm1, xmm6",
        "shufps xmm2, xmm2, 0",
        "mulps xmm2, xmm7",
        "addps xmm0, xmm1",
        "addps xmm0, xmm2",
        "movlps qword ptr [{point}], xmm0",
        "movhlps xmm0, xmm0",
        "movss dword ptr [{point} + 8], xmm0";
        matrix = in(reg) matrix.0.as_ptr(),
        point = in(reg) point.as_mut_ptr(),
        mxcsr = in(reg) &raw const mxcsr
    );
}

pub fn transform_1cef0(matrix: &[u32; 12], point: &mut [u32; 3], flush_to_zero: bool) {
    let mut mxcsr = if flush_to_zero { 0x9f80 } else { 0x1f80 };
    transform_1cef0_mxcsr(matrix, point, &mut mxcsr);
}

// Ngi32.dll RVA 0x1cef0
pub fn transform_1cef0_mxcsr(matrix: &[u32; 12], point: &mut [u32; 3], mxcsr: &mut u32) {
    crate::sse::masked(*mxcsr);
    let matrix = Matrix(*matrix);
    x87!(
        "ldmxcsr dword ptr [{mxcsr}]",
        "movaps xmm5, xmmword ptr [{matrix}]",
        "movaps xmm4, xmm5",
        "movss xmm3, dword ptr [{matrix} + 0x2c]",
        "movlps xmm4, qword ptr [{matrix} + 0x18]",
        "movss xmm0, dword ptr [{point} + 8]",
        "shufps xmm3, xmm4, 0x74",
        "movhps xmm0, qword ptr [{point}]",
        "movaps xmm6, xmmword ptr [{matrix} + 0x10]",
        "subps xmm0, xmm3",
        "movaps xmm7, xmmword ptr [{matrix} + 0x20]",
        "movaps xmm1, xmm0",
        "shufps xmm0, xmm0, 0x0aa",
        "mulps xmm0, xmm5",
        "movaps xmm2, xmm1",
        "shufps xmm1, xmm1, 0x0ff",
        "mulps xmm1, xmm6",
        "shufps xmm2, xmm2, 0",
        "mulps xmm2, xmm7",
        "addps xmm0, xmm1",
        "addps xmm0, xmm2",
        "movlps qword ptr [{point}], xmm0",
        "unpckhps xmm0, xmm0",
        "movss dword ptr [{point} + 8], xmm0",
        "stmxcsr dword ptr [{mxcsr}]";
        matrix = in(reg) matrix.0.as_ptr(),
        point = in(reg) point.as_mut_ptr(),
        mxcsr = in(reg) mxcsr
    );
}

#[cfg(test)]
#[test]
fn transform_1cef0_preserves_and_accumulates_mxcsr() {
    const ONE: u32 = 0x3f80_0000;
    let matrix = [ONE, 0, 0, 0, ONE, ONE, 0, 0, 0, 0, ONE, 0];
    let mut point = [ONE, 0x3380_0000, 0];
    let mut mxcsr = 0x5f81;
    transform_1cef0_mxcsr(&matrix, &mut point, &mut mxcsr);
    assert_eq!(point, [ONE + 1, 0x3380_0000, 0]);
    assert_eq!(mxcsr, 0x5fa1);
}

// A byte packet may have an unaligned vector inside its matrix. In the game
// the caller can also pass two disjoint typed slices without packing them.
enum Operands<'a> {
    Shared(&'a mut [u8], u32, u32),
    Separate(&'a [u32; 12], &'a mut [u32; 3]),
}

impl Operands<'_> {
    fn addresses(&mut self, rva: u32) -> (*const u8, *mut u8) {
        match self {
            Self::Shared(memory, matrix, vector) => {
                let (m, v) = (*matrix as usize, *vector as usize);
                assert!(
                    memory.get(m..).is_some_and(|b| b.len() >= 48),
                    "Ngi32.dll RVA {rva:#x}: matrix outside memory at {m:#x}"
                );
                assert!(
                    memory.get(v..).is_some_and(|b| b.len() >= 12),
                    "Ngi32.dll RVA {rva:#x}: vector outside memory at {v:#x}"
                );
                let base = memory.as_mut_ptr();
                (base.wrapping_add(m), base.wrapping_add(v))
            }
            Self::Separate(m, v) => (m.as_ptr().cast(), v.as_mut_ptr().cast()),
        }
    }
}

/// Ngi32.dll RVA 0x23fc0. Transform a point in place, including translation.
pub fn transform_23fc0(memory: &mut [u8], matrix: u32, vector: u32, stack: &mut X87Stack) {
    point_23fc0(Operands::Shared(memory, matrix, vector), stack);
}

/// Ngi32.dll RVA 0x23fc0 with a disjoint matrix and point.
pub fn transform_point_23fc0(matrix: &[u32; 12], point: &mut [u32; 3], stack: &mut X87Stack) {
    point_23fc0(Operands::Separate(matrix, point), stack);
}

fn point_23fc0(mut operands: Operands<'_>, stack: &mut X87Stack) {
    let (matrix, vector) = operands.addresses(0x23fc0);
    // Keep the native load/store order when vector overlaps matrix.
    x87!(@stack stack;
        "fld dword ptr [{m}]", "fmul dword ptr [{v}]",
        "fld dword ptr [{v}+4]", "fld st(0)", "fmul dword ptr [{m}+4]",
        "fld dword ptr [{v}+8]", "fld st(0)", "fmul dword ptr [{m}+8]",
        "fxch st(4)", "faddp st(2), st(0)",
        "fld dword ptr [{v}]", "fld st(0)", "fmul dword ptr [{m}+0x10]",
        "fxch st(3)", "faddp st(5), st(0)",
        "fld st(3)", "fmul dword ptr [{m}+0x14]",
        "fxch st(5)", "fadd dword ptr [{m}+0x0c]",
        "fld st(2)", "fmul dword ptr [{m}+0x18]",
        "fxch st(4)", "faddp st(6), st(0)",
        "fstp dword ptr [{v}]",
        "fmul dword ptr [{m}+0x20]", "fxch st(4)", "faddp st(2), st(0)",
        "fmul dword ptr [{m}+0x28]", "fxch st(1)", "fadd dword ptr [{m}+0x1c]",
        "fxch st(2)", "fmul dword ptr [{m}+0x24]", "fxch st(3)",
        "faddp st(1), st(0)", "fxch st(2)", "fadd dword ptr [{m}+0x2c]",
        "fxch st(1)", "fstp dword ptr [{v}+4]",
        "faddp st(1), st(0)", "fstp dword ptr [{v}+8]";
        m = in(reg) matrix, v = in(reg) vector
    );
}

/// Ngi32.dll RVA 0x240a0. Transform a direction in place without translation.
pub fn transform_240a0(memory: &mut [u8], matrix: u32, vector: u32, stack: &mut X87Stack) {
    direction_240a0(Operands::Shared(memory, matrix, vector), stack);
}

/// Ngi32.dll RVA 0x240a0 with a disjoint matrix and direction.
pub fn transform_direction_240a0(
    matrix: &[u32; 12],
    direction: &mut [u32; 3],
    stack: &mut X87Stack,
) {
    direction_240a0(Operands::Separate(matrix, direction), stack);
}

fn direction_240a0(mut operands: Operands<'_>, stack: &mut X87Stack) {
    let (matrix, vector) = operands.addresses(0x240a0);
    x87!(@stack stack;
        "fld dword ptr [{m}]", "fmul dword ptr [{v}]",
        "fld dword ptr [{v}+4]", "fld st(0)", "fmul dword ptr [{m}+4]",
        "fld dword ptr [{v}+8]", "fld st(0)", "fmul dword ptr [{m}+8]",
        "fxch st(4)", "faddp st(2), st(0)",
        "fld dword ptr [{v}]", "fld st(0)", "fmul dword ptr [{m}+0x10]",
        "fxch st(3)", "faddp st(5), st(0)",
        "fld st(1)", "fld st(4)", "fmul dword ptr [{m}+0x14]",
        "fxch st(6)", "fstp dword ptr [{v}]",
        "fmul dword ptr [{m}+0x18]", "fxch st(5)", "faddp st(3), st(0)",
        "fmul dword ptr [{m}+0x20]", "fxch st(2)", "faddp st(4), st(0)",
        "fmul dword ptr [{m}+0x28]", "fxch st(2)", "fmul dword ptr [{m}+0x24]",
        "fxch st(2)", "faddp st(1), st(0)", "fxch st(2)",
        "fstp dword ptr [{v}+4]", "faddp st(1), st(0)",
        "fstp dword ptr [{v}+8]";
        m = in(reg) matrix, v = in(reg) vector
    );
}

#[cfg(test)]
mod transform_tests;

#[cfg(test)]
mod batch_tests;
