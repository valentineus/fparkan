//! Terrain.dll shadow projection matrix arithmetic.

use crate::ngi32::driver::Heap;
use crate::X87Stack;

/// Terrain.dll RVA 0x2b8b0, CShade slot +0x84.
pub fn planes_2b8b0(shade: u32) -> u32 {
    shade.wrapping_add(0x57c)
}

/// Terrain.dll RVA 0x320f0, EAX, EDX and ECX after testing a sphere.
pub fn test_sphere_320f0(
    stack: &mut X87Stack,
    heap: &Heap,
    ecx: u32,
    eax: u32,
    sphere: [u32; 4],
) -> (u32, u32, u32) {
    let mut ecx = heap.word(ecx.wrapping_add(0x1f0), 0x320f5);
    let [x, y, z, r] = sphere;
    stack.fld_m32(r);
    stack.fchs();
    let nr = stack.fstp_m32();
    for edx in 0..6 {
        stack.fld_m32(heap.word(ecx.wrapping_add(8), 0x32106));
        stack.fmul_m32(z);
        stack.fld_m32(heap.word(ecx.wrapping_add(4), 0x3210c));
        stack.fmul_m32(y);
        stack.faddp_st1();
        stack.fld_m32(x);
        stack.fmul_m32(heap.word(ecx, 0x32116));
        stack.faddp_st1();
        stack.fadd_m32(heap.word(ecx.wrapping_add(12), 0x3211a));
        let sw = stack.fcomp_m32(nr);
        if sw & 0x4100 != 0 {
            return ((eax & 0xffff0000) | u32::from(sw & 0xff00), edx, ecx);
        }
        ecx = ecx.wrapping_add(16);
    }
    (
        (eax & 0xffff0000) | u32::from(stack.status & 0xff00) | 1,
        6,
        ecx,
    )
}

/// Terrain.dll RVA 0x30640 @0x30707..0x30755, sphere query result and
/// visibility test, including the rejected branch @0x30770..0x30781.
pub fn shadow_visibility_30640(
    stack: &mut X87Stack,
    heap: &mut Heap,
    shade: u32,
    sphere: [u32; 4],
) -> (u32, u32, u32, u32) {
    let si = shade.wrapping_add(4);
    let address = si.wrapping_add(0x15e4);
    // Query (2) has written these four words by 0x30707.
    for (i, word) in sphere.into_iter().enumerate() {
        heap.set_word(address.wrapping_add(i as u32 * 4), word, 0x30707);
    }
    let mut local = [
        heap.word(address, 0x30715),
        heap.word(address.wrapping_add(4), 0x3071b),
        heap.word(address.wrapping_add(8), 0x30722),
        heap.word(address.wrapping_add(12), 0x3072d),
    ];
    stack.fld_m32(local[3]);
    stack.fadd_m32(0x42c80000);
    local[3] = stack.fstp_m32();
    let getter = planes_2b8b0(shade);
    let (eax, edx, ecx) = test_sphere_320f0(stack, heap, getter, getter, local);
    if eax & 0xff == 0 {
        heap.set_byte(si.wrapping_add(0xd30), 0, 0x30771);
    }
    (eax, edx, ecx, local[3])
}

/// Terrain.dll RVA 0x19670, scale one column of the first three matrix rows.
pub fn scale_column_19670(stack: &mut X87Stack, matrix: &mut [u32; 16], column: u32, factor: u32) {
    let offset = column.wrapping_mul(4);
    for row in [0u32, 0x10, 0x20] {
        stack.fld_m32(factor);
        let index = row.wrapping_add(offset) as usize / 4;
        let word = matrix.get_mut(index).unwrap_or_else(|| {
            panic!("Terrain.dll RVA 0x19670: matrix word {index} out of bounds")
        });
        stack.fmul_m32(*word);
        *word = stack.fstp_m32();
    }
}

/// Terrain.dll RVA 0x31f20, selects a scale component using x87 C0.
pub fn largest_scale_31f20(stack: &mut X87Stack, scale: [u32; 3]) -> u32 {
    stack.fld_m32(scale[0]);
    if stack.fcomp_m32(scale[1]) & 0x100 != 0 {
        stack.fld_m32(scale[1]);
        if stack.fcomp_m32(scale[2]) & 0x100 != 0 {
            2
        } else {
            1
        }
    } else {
        stack.fld_m32(scale[0]);
        if stack.fcomp_m32(scale[2]) & 0x100 != 0 {
            2
        } else {
            0
        }
    }
}

/// Terrain.dll RVA 0x30db9..0x30f29, matrix and local scale words in 0x30d00.
pub fn scale_shadow_matrix_30d00(
    stack: &mut X87Stack,
    mut matrix: [u32; 16],
    scale: [u32; 3],
) -> ([u32; 16], [u32; 7]) {
    let mut local = [0; 7];
    local[..3].copy_from_slice(&scale);
    for (i, factor) in scale.into_iter().enumerate() {
        stack.fld_m32(0x3f800000);
        stack.fdiv_m32(factor);
        local[i + 3] = stack.fstp_m32();
    }
    local[6] = (8 << 16) | (largest_scale_31f20(stack, scale) & 0xffff);
    scale_column_19670(stack, &mut matrix, 0, scale[0]);
    scale_column_19670(stack, &mut matrix, 1, scale[1]);
    for i in [2, 6, 10] {
        stack.fld_m32(scale[2]);
        stack.fmul_m32(matrix[i]);
        matrix[i] = stack.fstp_m32();
    }
    (matrix, local)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod visibility_tests;
