use crate::X87Stack;

pub mod companion;
pub mod group;
pub mod placement;

// Control.dll RVA 0x3ef0.
pub fn effect_basis_3ef0(
    stack: &mut X87Stack,
    axis: [u32; 3],
    position: [u32; 3],
    mxcsr: &mut u32,
) -> [u32; 16] {
    let u = perpendicular_axis(stack, axis, mxcsr);
    store_basis_matrix(stack, axis, u, position)
}

// Control.dll RVAs 0x3ef0..0x3fab and 0x41a8..0x425b select the same axis.
pub(in crate::control) fn perpendicular_axis(
    stack: &mut X87Stack,
    axis: [u32; 3],
    mxcsr: &mut u32,
) -> [u32; 3] {
    const ZERO: u32 = 0;
    const ONE: u32 = 0x3f80_0000;

    stack.fld_m32(axis[0]);
    let x_equal_or_unordered = stack.fcomp_m32(ZERO) & 0x4000 != 0;
    let fallback = if x_equal_or_unordered {
        true
    } else {
        stack.fld_m32(axis[1]);
        stack.fcomp_m32(ZERO) & 0x4000 != 0
    };
    if fallback {
        // The original reloads and compares X again before selecting the
        // initialized Control.dll vectors at 0x41d80 and 0x41d90.
        stack.fld_m32(axis[0]);
        if stack.fcomp_m32(ZERO) & 0x4000 != 0 {
            [ONE, ZERO, ZERO]
        } else {
            [ZERO, ONE, ZERO]
        }
    } else {
        stack.fld_m32(axis[1]);
        stack.fchs();
        let x = stack.fstp_m32();
        stack.fld_m32(axis[0]);
        let y = stack.fstp_m32();
        let mut u = [x, y, ZERO];
        stack.fld_m32(axis[2]);
        if stack.fcomp_m32(ZERO) & 0x4000 == 0 {
            let mut scratch = 0;
            crate::ngi32::normal::normalize_1d7b0(&mut u, &mut scratch, &[0; 128], mxcsr);
        }
        u
    }
}

// Control.dll RVAs 0x3fac and 0x40e7 leave the first cross component on ST(0)
// while storing the other components and the row-major matrix.
fn store_basis_matrix(
    stack: &mut X87Stack,
    axis: [u32; 3],
    u: [u32; 3],
    position: [u32; 3],
) -> [u32; 16] {
    const ZERO: u32 = 0;
    const ONE: u32 = 0x3f80_0000;

    stack.fld_m32(u[2]);
    stack.fmul_m32(axis[1]);
    stack.fld_m32(u[1]);
    stack.fmul_m32(axis[2]);
    stack.fsubp_st1();
    stack.fld_m32(u[0]);
    stack.fmul_m32(axis[2]);
    stack.fld_m32(u[2]);
    stack.fmul_m32(axis[0]);
    stack.fsubp_st1();
    let cross_y = stack.fstp_m32();
    stack.fld_m32(u[1]);
    stack.fmul_m32(axis[0]);
    stack.fld_m32(u[0]);
    stack.fmul_m32(axis[1]);
    stack.fsubp_st1();
    let cross_z = stack.fstp_m32();

    let mut matrix = [ZERO; 16];
    for i in 0..3 {
        stack.fld_m32(axis[i]);
        matrix[i * 4] = stack.fstp_m32();
        stack.fld_m32(u[i]);
        matrix[i * 4 + 1] = stack.fstp_m32();
        matrix[i * 4 + 2] = match i {
            0 => stack.fstp_m32(),
            1 => {
                stack.fld_m32(cross_y);
                stack.fstp_m32()
            }
            _ => {
                stack.fld_m32(cross_z);
                stack.fstp_m32()
            }
        };
        stack.fld_m32(position[i]);
        matrix[i * 4 + 3] = stack.fstp_m32();
    }
    matrix[15] = ONE;
    matrix
}

#[cfg(test)]
mod tests;
