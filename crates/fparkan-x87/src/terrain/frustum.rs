use crate::{ngi32::fast, X87Stack};

mod window;

/// Terrain.dll RVA 0x564e0. Dispatch according to byte m+0x566.
pub fn build_564e0(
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
    if m[0x564 / 4] & 0x00ff_0000 != 0 {
        window::window_56a80(stack, mxcsr, dispatch, m, base, rect, pp, pt, write)
    } else {
        perspective_56500(stack, mxcsr, dispatch, m, base, rect, pp, pt, write)
    }
}

/// Terrain.dll RVA 0x56500. Perspective frustum points and plane cache.
fn perspective_56500(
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
    let r = rect.unwrap_or_else(|| {
        [
            m[0x74 / 4],
            m[0x78 / 4],
            m[0x74 / 4].wrapping_add(m[0x7c / 4]).wrapping_sub(1),
            m[0x78 / 4].wrapping_add(m[0x80 / 4]).wrapping_sub(1),
        ]
    });
    if m[0x84 / 4] != r[0] || m[0x88 / 4] != r[1] || m[0x8c / 4] != r[2] || m[0x90 / 4] != r[3] {
        m[0x84 / 4..0x94 / 4].copy_from_slice(&r);
        m[0x564 / 4] &= !0x0000_ff00;
        m[0x564 / 4] &= !0x0000_00ff;
    }

    if m[0x564 / 4] & 0x0000_ff00 == 0 {
        let q = (m[0].wrapping_sub(base) / 4) as usize;
        assert!(
            q + 16 <= m.len(),
            "Terrain.dll RVA 0x56589: matrix address {:#x}",
            m[0]
        );
        stack.fld_m32(m[0x98 / 4]);
        stack.fld_m32(m[0x54 / 4]);
        m[0x114 / 4] = stack.fst_m32();
        m[0xe4 / 4] = m[q + 3];
        m[0x108 / 4] = stack.fst_m32();
        m[0xfc / 4] = stack.fst_m32();
        m[0xec / 4] = m[q + 11];
        m[0xf0 / 4] = stack.fstp_m32();

        stack.fild_m32(m[0x84 / 4] as i32);
        m[0xe8 / 4] = m[q + 7];
        stack.fsubr_m32(m[0x64 / 4]);
        m[0x120 / 4] = m[0x50 / 4];
        stack.fmul_m32(m[0x5c / 4]);
        m[0x128 / 4] = 0;
        stack.fmul_st0_st1();
        m[0x124 / 4] = 0;
        stack.fmul_m32(m[0x54 / 4]);
        m[0x564 / 4] = (m[0x564 / 4] & !0x0000_ff00) | 0x0000_0100;
        m[0xf4 / 4] = stack.fst_m32();
        m[0x118 / 4] = stack.fstp_m32();

        stack.fild_m32(m[0x8c / 4] as i32);
        stack.fsubr_m32(m[0x64 / 4]);
        stack.fmul_m32(m[0x5c / 4]);
        stack.fmul_st0_st1();
        stack.fmul_m32(m[0x54 / 4]);
        m[0x100 / 4] = stack.fst_m32();
        m[0x10c / 4] = stack.fstp_m32();

        stack.fild_m32(m[0x88 / 4] as i32);
        stack.fsubr_m32(m[0x68 / 4]);
        stack.fmul_st0_st1();
        stack.fmul_m32(m[0x60 / 4]);
        stack.fmul_m32(m[0x54 / 4]);
        m[0xf8 / 4] = stack.fst_m32();
        m[0x104 / 4] = stack.fstp_m32();

        stack.fild_m32(m[0x90 / 4] as i32);
        stack.fsubr_m32(m[0x68 / 4]);
        stack.fmulp_st(1);
        stack.fmul_m32(m[0x60 / 4]);
        stack.fmul_m32(m[0x54 / 4]);
        m[0x110 / 4] = stack.fst_m32();
        m[0x11c / 4] = stack.fstp_m32();

        assert_eq!(
            dispatch[0x78 / 4],
            0x1001_d280,
            "Terrain.dll RVA 0x56664: FastProc+78"
        );
        assert_eq!(m[0] & 0xf, 0, "Terrain.dll RVA 0x56664: matrix alignment");
        let mut bytes = [0u8; 124];
        for (dst, word) in bytes[..64].chunks_exact_mut(4).zip(&m[q..q + 16]) {
            dst.copy_from_slice(&word.to_le_bytes());
        }
        for (dst, word) in bytes[64..].chunks_exact_mut(4).zip(&m[0xf0 / 4..0x12c / 4]) {
            dst.copy_from_slice(&word.to_le_bytes());
        }
        fast::transform_array_1d280(&mut bytes, 64, 0, 64, 12, 5, mxcsr);
        for (word, src) in m[0xf0 / 4..0x12c / 4]
            .iter_mut()
            .zip(bytes[64..].chunks_exact(4))
        {
            *word = u32::from_le_bytes(src.try_into().unwrap());
        }
    }

    if pp != 0 && m[0x564 / 4] & 0xff == 0 {
        m[0x564 / 4] = (m[0x564 / 4] & !0xff) | 1;
        let p_offset = m[0x31c / 4].wrapping_sub(base);
        assert_eq!(
            p_offset & 3,
            0,
            "Terrain.dll RVA 0x566b2: plane address alignment"
        );
        let p = (p_offset / 4) as usize;
        assert!(
            p + 120 <= m.len(),
            "Terrain.dll RVA 0x566b2: plane address {:#x}",
            m[0x31c / 4]
        );

        for i in 1..6 {
            let indices = 0x514 / 4 + 3 * (i - 1);
            let a = (0xe4u32.wrapping_add(12u32.wrapping_mul(m[indices])) / 4) as usize;
            let b = (0xe4u32.wrapping_add(12u32.wrapping_mul(m[indices + 1])) / 4) as usize;
            let c = (0xe4u32.wrapping_add(12u32.wrapping_mul(m[indices + 2])) / 4) as usize;
            assert!(
                a + 3 <= m.len() && b + 3 <= m.len() && c + 3 <= m.len(),
                "Terrain.dll RVA 0x566b2: point indices"
            );
            let [ax, ay, az]: [u32; 3] = m[a..a + 3].try_into().unwrap();
            let [bx, by, bz]: [u32; 3] = m[b..b + 3].try_into().unwrap();
            let [cx, cy, cz]: [u32; 3] = m[c..c + 3].try_into().unwrap();

            // (Cz+Az)*(Cy-Ay) + (Ay-By)*(Bz+Az) + (Cz+Bz)*(By-Cy)
            stack.fld_m32(cz);
            stack.fadd_m32(az);
            stack.fld_m32(cy);
            stack.fsub_m32(ay);
            stack.fmulp_st(1);
            stack.fld_m32(ay);
            stack.fsub_m32(by);
            stack.fld_m32(bz);
            stack.fadd_m32(az);
            stack.fmulp_st(1);
            stack.faddp_st1();
            stack.fld_m32(cz);
            stack.fadd_m32(bz);
            stack.fld_m32(by);
            stack.fsub_m32(cy);
            stack.fmulp_st(1);
            stack.faddp_st1();
            let nx = stack.fstp_m32();

            // (Bx+Cx)*(Bz-Cz) + (Bx+Ax)*(Az-Bz) + (Cz-Az)*(Ax+Cx)
            stack.fld_m32(bx);
            stack.fadd_m32(cx);
            stack.fld_m32(bz);
            stack.fsub_m32(cz);
            stack.fmulp_st(1);
            stack.fld_m32(bx);
            stack.fadd_m32(ax);
            stack.fld_m32(az);
            stack.fsub_m32(bz);
            stack.fmulp_st(1);
            stack.faddp_st1();
            stack.fld_m32(cz);
            stack.fsub_m32(az);
            stack.fld_m32(ax);
            stack.fadd_m32(cx);
            stack.fmulp_st(1);
            stack.faddp_st1();
            let ny = stack.fstp_m32();

            // (Bx-Cx)*(Cy+By) + (Cx-Ax)*(Cy+Ay) + (By+Ay)*(Ax-Bx)
            stack.fld_m32(bx);
            stack.fsub_m32(cx);
            stack.fld_m32(cy);
            stack.fadd_m32(by);
            stack.fmulp_st(1);
            stack.fld_m32(cx);
            stack.fsub_m32(ax);
            stack.fld_m32(cy);
            stack.fadd_m32(ay);
            stack.fmulp_st(1);
            stack.faddp_st1();
            stack.fld_m32(by);
            stack.fadd_m32(ay);
            stack.fld_m32(ax);
            stack.fsub_m32(bx);
            stack.fmulp_st(1);
            stack.faddp_st1();
            let nz = stack.fstp_m32();

            assert_eq!(
                dispatch[0x30 / 4],
                0x1001_d6f0,
                "Terrain.dll RVA 0x567e7: FastProc+30"
            );
            let mut bytes = [0u8; 12];
            for (dst, word) in bytes.chunks_exact_mut(4).zip([nx, ny, nz]) {
                dst.copy_from_slice(&word.to_le_bytes());
            }
            fast::normalize_1d6f0(&mut bytes, 0, mxcsr);
            for (c, src) in bytes.chunks_exact(4).enumerate() {
                let word = u32::from_le_bytes(src.try_into().unwrap());
                m[p + 4 * i + c] = word;
                let copies = p + 0x60 / 4 + 16 * i + 4 * c;
                for copy in (0..4).rev() {
                    m[copies + copy] = word;
                }
            }

            stack.fld_m32(m[p + 4 * i]);
            stack.fmul_m32(ax);
            stack.fchs();
            stack.fld_m32(m[p + 4 * i + 1]);
            stack.fmul_m32(ay);
            stack.fsubp_st1();
            stack.fld_m32(m[p + 4 * i + 2]);
            stack.fmul_m32(az);
            stack.fsubp_st1();
            m[p + 4 * i + 3] = stack.fst_m32();
            let copies = p + 0x60 / 4 + 16 * i + 12;
            for copy in (1..4).rev() {
                m[copies + copy] = stack.fst_m32();
            }
            m[copies] = stack.fstp_m32();
        }

        for c in 0..3 {
            stack.fld_m32(m[p + 0x50 / 4 + c]);
            stack.fchs();
            m[p + c] = stack.fst_m32();
            let copies = p + 0x60 / 4 + 4 * c;
            for copy in (1..4).rev() {
                m[copies + copy] = stack.fst_m32();
            }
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
        let copies = p + 0x60 / 4 + 12;
        for copy in (1..4).rev() {
            m[copies + copy] = stack.fst_m32();
        }
        m[copies] = stack.fstp_m32();
    }

    let p_offset = m[0x31c / 4].wrapping_sub(base);
    assert_eq!(
        p_offset & 3,
        0,
        "Terrain.dll RVA 0x56941: plane address alignment"
    );
    let p = (p_offset / 4) as usize;
    assert!(
        p + 4 <= m.len(),
        "Terrain.dll RVA 0x56941: plane address {:#x}",
        m[0x31c / 4]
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
            "Terrain.dll RVA 0x56941: plane address {:#x}",
            m[0x31c / 4]
        );
        for i in 1..6 {
            for c in 0..4 {
                stack.fld_m32(m[p + 4 * i + c]);
                stack.fchs();
                stack.fld_st(0);
                stack.fxch(1);
                m[p + 4 * i + c] = stack.fstp_m32();
                let copies = p + 0x60 / 4 + 16 * i + 4 * c;
                for copy in (1..4).rev() {
                    m[copies + copy] = stack.fst_m32();
                }
                m[copies] = stack.fstp_m32();
            }
        }
        for c in 0..4 {
            stack.fld_m32(m[p + c]);
            stack.fchs();
            m[p + c] = stack.fst_m32();
            let copies = p + 0x60 / 4 + 4 * c;
            for copy in (1..4).rev() {
                m[copies + copy] = stack.fst_m32();
            }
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

#[cfg(test)]
mod tests;
