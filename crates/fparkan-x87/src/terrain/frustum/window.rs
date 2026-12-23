use crate::ngi32::fast::{normalize_1d6f0, transform_array_1d280};
use crate::X87Stack;

/// Terrain.dll RVA 0x56a80.
pub(super) fn window_56a80(
    stack: &mut X87Stack,
    mxcsr: &mut u32,
    dispatch: &[u32; 197],
    m: &mut [u32],
    base: u32,
    rect: Option<[u32; 4]>,
    pp: u32,
    pt: u32,
    write: &mut impl FnMut(u32, u32),
) -> u32 {
    if rect.is_some() {
        assert_ne!(pp, 0, "Terrain.dll RVA 0x56a9a: null planes slot");
        write(pp, 0);
        assert_ne!(pt, 0, "Terrain.dll RVA 0x56a9c: null points slot");
        write(pt, 0);
        return pp;
    }
    let r = [
        m[0x74 / 4],
        m[0x78 / 4],
        m[0x74 / 4].wrapping_add(m[0x7c / 4]).wrapping_sub(1),
        m[0x78 / 4].wrapping_add(m[0x80 / 4]).wrapping_sub(1),
    ];
    if m[0x84 / 4] != r[0] || m[0x88 / 4] != r[1] || m[0x8c / 4] != r[2] || m[0x90 / 4] != r[3] {
        m[0x84 / 4..0x94 / 4].copy_from_slice(&r);
        m[0x564 / 4] &= !0xff00;
        m[0x564 / 4] &= !0x00ff;
    }
    if m[0x564 / 4] & 0xff00 == 0 {
        m[0x564 / 4] |= 0x0100;
        let q = (m[0].wrapping_sub(base) / 4) as usize;
        let matrix = m
            .get(q..q + 12)
            .expect("Terrain.dll RVA 0x56b14: matrix outside object");
        let mut eye = [0; 3];
        // The local output is at ESP+0x20; its returned address is unused.
        column_578d0(stack, &mut eye, 0x20, matrix, 3);

        stack.fld_m32(m[0x54 / 4]);
        m[0x114 / 4] = stack.fst_m32();
        m[0x108 / 4] = stack.fst_m32();
        m[0xfc / 4] = stack.fst_m32();
        m[0xf0 / 4] = stack.fstp_m32();
        m[0xe4 / 4] = eye[0];
        stack.fld_m32(m[0x54 / 4]);
        stack.fdiv_m32(m[0x560 / 4]);
        m[0xe8 / 4] = eye[1];
        m[0xec / 4] = eye[2];
        m[0x120 / 4] = m[0x50 / 4];
        m[0x128 / 4] = 0;
        m[0x124 / 4] = 0;
        stack.fld_st(0);
        stack.fmul_m32(m[0x550 / 4]);
        m[0xf4 / 4] = stack.fst_m32();
        m[0x118 / 4] = stack.fstp_m32();
        stack.fld_m32(m[0x558 / 4]);
        stack.fadd_m32(m[0x550 / 4]);
        stack.fmul_st0_st1();
        m[0x100 / 4] = stack.fst_m32();
        m[0x10c / 4] = stack.fstp_m32();
        stack.fld_st(0);
        stack.fmul_m32(m[0x554 / 4]);
        m[0xf8 / 4] = stack.fst_m32();
        m[0x104 / 4] = stack.fstp_m32();
        stack.fld_m32(m[0x55c / 4]);
        stack.fadd_m32(m[0x554 / 4]);
        stack.fmulp_st(1);
        m[0x110 / 4] = stack.fst_m32();
        m[0x11c / 4] = stack.fstp_m32();

        assert_eq!(
            dispatch[0x78 / 4],
            0x1001_d280,
            "Terrain.dll RVA 0x56bed: FastProc +0x78"
        );
        assert_eq!(m[0] & 15, 0, "Terrain.dll RVA 0x56bed: unaligned matrix");
        let q = (m[0].wrapping_sub(base) / 4) as usize;
        let matrix = m
            .get(q..q + 16)
            .expect("Terrain.dll RVA 0x56bed: matrix outside object");
        let mut bytes = [0; 124];
        for (dst, word) in bytes[..64].chunks_exact_mut(4).zip(matrix) {
            dst.copy_from_slice(&word.to_le_bytes());
        }
        for (dst, word) in bytes[64..].chunks_exact_mut(4).zip(&m[0xf0 / 4..0x12c / 4]) {
            dst.copy_from_slice(&word.to_le_bytes());
        }
        transform_array_1d280(&mut bytes, 64, 0, 64, 12, 5, mxcsr);
        for (word, src) in m[0xf0 / 4..0x12c / 4]
            .iter_mut()
            .zip(bytes[64..].chunks_exact(4))
        {
            *word = u32::from_le_bytes(src.try_into().unwrap());
        }
    }
    if pp != 0 && m[0x564 / 4] & 0xff == 0 {
        m[0x564 / 4] |= 1;
        let p = m[0x31c / 4].wrapping_sub(base);
        assert_eq!(p & 3, 0, "Terrain.dll RVA 0x56c40: unaligned planes offset");
        let p = (p / 4) as usize;
        assert!(
            p + 120 <= m.len(),
            "Terrain.dll RVA 0x56c40: planes outside object"
        );
        for i in 1..=5 {
            let index = 0x514 / 4 + 3 * (i - 1);
            let a = (0xe4_u32.wrapping_add(12_u32.wrapping_mul(m[index])) / 4) as usize;
            let b = (0xe4_u32.wrapping_add(12_u32.wrapping_mul(m[index + 1])) / 4) as usize;
            let c = (0xe4_u32.wrapping_add(12_u32.wrapping_mul(m[index + 2])) / 4) as usize;
            assert!(
                a + 3 <= m.len() && b + 3 <= m.len() && c + 3 <= m.len(),
                "Terrain.dll RVA 0x56c40: point outside object"
            );
            let (ax, ay, az) = (a, a + 1, a + 2);
            let (bx, by, bz) = (b, b + 1, b + 2);
            let (cx, cy, cz) = (c, c + 1, c + 2);

            // X = (Cy-Ay)*(Az+Cz) + (By-Cy)*(Cz+Bz) + (Az+Bz)*(Ay-By)
            stack.fld_m32(m[cy]);
            stack.fsub_m32(m[ay]);
            stack.fld_m32(m[az]);
            stack.fadd_m32(m[cz]);
            stack.fmulp_st(1);
            stack.fld_m32(m[by]);
            stack.fsub_m32(m[cy]);
            stack.fld_m32(m[cz]);
            stack.fadd_m32(m[bz]);
            stack.fmulp_st(1);
            stack.faddp_st1();
            stack.fld_m32(m[az]);
            stack.fadd_m32(m[bz]);
            stack.fld_m32(m[ay]);
            stack.fsub_m32(m[by]);
            stack.fmulp_st(1);
            stack.faddp_st1();
            let nx = stack.fstp_m32();

            // Y = (Bx+Ax)*(Az-Bz) + (Bz-Cz)*(Cx+Bx) + (Cz-Az)*(Cx+Ax)
            stack.fld_m32(m[bx]);
            stack.fadd_m32(m[ax]);
            stack.fld_m32(m[az]);
            stack.fsub_m32(m[bz]);
            stack.fmulp_st(1);
            stack.fld_m32(m[bz]);
            stack.fsub_m32(m[cz]);
            stack.fld_m32(m[cx]);
            stack.fadd_m32(m[bx]);
            stack.fmulp_st(1);
            stack.faddp_st1();
            stack.fld_m32(m[cz]);
            stack.fsub_m32(m[az]);
            stack.fld_m32(m[cx]);
            stack.fadd_m32(m[ax]);
            stack.fmulp_st(1);
            stack.faddp_st1();
            let ny = stack.fstp_m32();

            // Z = (Ay+Cy)*(Cx-Ax) + (By+Cy)*(Bx-Cx) + (Ax-Bx)*(By+Ay)
            stack.fld_m32(m[ay]);
            stack.fadd_m32(m[cy]);
            stack.fld_m32(m[cx]);
            stack.fsub_m32(m[ax]);
            stack.fmulp_st(1);
            stack.fld_m32(m[by]);
            stack.fadd_m32(m[cy]);
            stack.fld_m32(m[bx]);
            stack.fsub_m32(m[cx]);
            stack.fmulp_st(1);
            stack.faddp_st1();
            stack.fld_m32(m[ax]);
            stack.fsub_m32(m[bx]);
            stack.fld_m32(m[by]);
            stack.fadd_m32(m[ay]);
            stack.fmulp_st(1);
            stack.faddp_st1();
            let nz = stack.fstp_m32();

            assert_eq!(
                dispatch[0x30 / 4],
                0x1001_d6f0,
                "Terrain.dll RVA 0x56d6c: FastProc +0x30"
            );
            let mut bytes = [0; 12];
            for (dst, word) in bytes.chunks_exact_mut(4).zip([nx, ny, nz]) {
                dst.copy_from_slice(&word.to_le_bytes());
            }
            normalize_1d6f0(&mut bytes, 0, mxcsr);
            let plane = p + 4 * i;
            let copies = p + 24 + 16 * i;
            for (c, src) in bytes.chunks_exact(4).enumerate() {
                let word = u32::from_le_bytes(src.try_into().unwrap());
                m[plane + c] = word;
                for j in (0..4).rev() {
                    m[copies + 4 * c + j] = word;
                }
            }
            stack.fld_m32(m[plane]);
            stack.fmul_m32(m[ax]);
            stack.fchs();
            stack.fld_m32(m[plane + 1]);
            stack.fmul_m32(m[ay]);
            stack.fsubp_st1();
            stack.fld_m32(m[plane + 2]);
            stack.fmul_m32(m[az]);
            stack.fsubp_st1();
            m[plane + 3] = stack.fst_m32();
            m[copies + 15] = stack.fst_m32();
            m[copies + 14] = stack.fst_m32();
            m[copies + 13] = stack.fst_m32();
            m[copies + 12] = stack.fstp_m32();
        }
        for c in 0..3 {
            stack.fld_m32(m[p + 0x50 / 4 + c]);
            stack.fchs();
            m[p + c] = stack.fst_m32();
            let copies = p + 24 + 4 * c;
            m[copies + 3] = stack.fst_m32();
            m[copies + 2] = stack.fst_m32();
            m[copies + 1] = stack.fst_m32();
            m[copies] = stack.fstp_m32();
        }
        stack.fld_m32(m[0x128 / 4]);
        stack.fmul_m32(m[p + 0x58 / 4]);
        stack.fld_m32(m[0x124 / 4]);
        stack.fmul_m32(m[p + 0x54 / 4]);
        stack.faddp_st1();
        stack.fld_m32(m[0x120 / 4]);
        stack.fmul_m32(m[p + 0x50 / 4]);
        stack.faddp_st1();
        m[p + 3] = stack.fst_m32();
        m[p + 39] = stack.fst_m32();
        m[p + 38] = stack.fst_m32();
        m[p + 37] = stack.fst_m32();
        m[p + 36] = stack.fstp_m32();
    }

    let p = m[0x31c / 4].wrapping_sub(base);
    assert_eq!(p & 3, 0, "Terrain.dll RVA 0x56a80: unaligned planes offset");
    let p = (p / 4) as usize;
    assert!(
        p + 4 <= m.len(),
        "Terrain.dll RVA 0x56a80: planes outside object"
    );
    stack.fld_m32(m[0xec / 4]);
    stack.fmul_m32(m[p + 2]);
    stack.fld_m32(m[0xe8 / 4]);
    stack.fmul_m32(m[p + 1]);
    stack.faddp_st1();
    stack.fld_m32(m[p]);
    stack.fmul_m32(m[0xe4 / 4]);
    stack.faddp_st1();
    stack.fadd_m32(m[p + 3]);
    if stack.fcomp_m32(0) & 0x4100 == 0 {
        assert!(
            p + 120 <= m.len(),
            "Terrain.dll RVA 0x56a80: planes outside object"
        );
        for i in 1..=5 {
            for c in 0..4 {
                let plane = p + 4 * i + c;
                let copies = p + 24 + 16 * i + 4 * c;
                stack.fld_m32(m[plane]);
                stack.fchs();
                stack.fld_st(0);
                stack.fxch(1);
                m[plane] = stack.fstp_m32();
                m[copies + 3] = stack.fst_m32();
                m[copies + 2] = stack.fst_m32();
                m[copies + 1] = stack.fst_m32();
                m[copies] = stack.fstp_m32();
            }
        }
        for c in 0..4 {
            stack.fld_m32(m[p + c]);
            stack.fchs();
            m[p + c] = stack.fst_m32();
            let copies = p + 24 + 4 * c;
            m[copies + 3] = stack.fst_m32();
            m[copies + 2] = stack.fst_m32();
            m[copies + 1] = stack.fst_m32();
            m[copies] = stack.fstp_m32();
        }
    }
    if pt != 0 {
        write(pt, base.wrapping_add(0xe4));
    }
    if pp != 0 {
        write(pp, base.wrapping_add(0x12c));
    }
    pt
}

/// Terrain.dll RVA 0x578d0.
fn column_578d0(
    stack: &mut X87Stack,
    dst: &mut [u32; 3],
    out: u32,
    matrix: &[u32],
    column: u32,
) -> u32 {
    for (k, word) in dst.iter_mut().enumerate() {
        let index = (column.wrapping_mul(4).wrapping_add(k as u32 * 16) / 4) as usize;
        stack.fld_m32(
            *matrix
                .get(index)
                .expect("Terrain.dll RVA 0x578d0: matrix column outside memory"),
        );
        *word = stack.fstp_m32();
    }
    out
}

#[cfg(test)]
mod tests;
