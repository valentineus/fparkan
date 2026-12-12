use crate::X87Stack;

// Ngi32.dll RVA 0x25d70
// GOG SHA-256: bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5
#[allow(clippy::too_many_arguments)]
pub fn blur(
    pixels: &mut [u8],
    offset: u32,
    pitch: u32,
    width: u32,
    height: u32,
    reverse: u32,
    seed: u32,
    stack: &mut X87Stack,
) -> u32 {
    let mut m5 = u64::MAX >> 16;
    let m7 = 0x0f0f_0f0f_0f0f_0f0f;
    let mut m6 = m7;
    if width == 1 {
        crate::mmx_write(stack, &[0, 0, 0, 0, 0, m5, m6, m7], false);
        return seed;
    }
    m6 <<= 4;
    if height == 1 {
        crate::mmx_write(stack, &[0, 0, 0, 0, 0, m5, m6, m7], false);
        return 0;
    }
    assert!(
        width != 0 && height != 0,
        "Ngi32.dll RVA 0x25d70: zero image dimension"
    );

    let (mut m0, mut m1, mut m2, mut m3, mut m4) = (0, 0, 0, 0, 0);
    let mut ecx = offset;
    let mut edx = pitch;
    let mut backward = false;
    loop {
        for _ in 0..height - 1 {
            let row = ecx;
            let mut edi = width - 1;
            while edi >= 3 {
                let ptr = if backward { ecx.wrapping_sub(6) } else { ecx };
                let next = ptr.wrapping_add(edx);
                m0 = u64::from_le_bytes(
                    *pixels
                        .get(ptr as usize..)
                        .and_then(|remaining| remaining.first_chunk())
                        .expect("Ngi32.dll RVA 0x25d70: pixel read outside surface"),
                );
                m2 = u64::from_le_bytes(
                    *pixels
                        .get(next as usize..)
                        .and_then(|remaining| remaining.first_chunk())
                        .expect("Ngi32.dll RVA 0x25d70: pixel read outside surface"),
                );
                m4 = !m5 & m0;
                m1 = (m0 >> 4) & m7;
                m0 &= m7;
                m3 = (m2 >> 4) & m7;
                m2 &= m7;
                // PADDB sums at most four nibbles per byte, so no carry crosses a byte boundary.
                m0 = m0.wrapping_add(m2);
                m1 = m1.wrapping_add(m3);
                m2 = m0;
                m3 = m1;
                if backward {
                    m0 <<= 16;
                    m1 <<= 16;
                } else {
                    m0 >>= 16;
                    m1 >>= 16;
                }
                m0 = m0.wrapping_add(m2);
                m1 = m1.wrapping_add(m3);
                m0 = (m0 >> 2) & m7;
                m1 = (m1 << 2) & m6;
                m0 = ((m0 | m1) & m5) | m4;
                pixels
                    .get_mut(ptr as usize..)
                    .and_then(|remaining| remaining.first_chunk_mut::<8>())
                    .expect("Ngi32.dll RVA 0x25d70: pixel write outside surface")
                    .copy_from_slice(&m0.to_le_bytes());
                edi -= 3;
                ecx = if backward {
                    ecx.wrapping_sub(6)
                } else {
                    ecx.wrapping_add(6)
                };
            }

            for _ in 0..edi {
                let next = ecx.wrapping_add(edx);
                let a = u32::from_le_bytes(
                    *pixels
                        .get(ecx as usize..)
                        .and_then(|remaining| remaining.first_chunk())
                        .expect("Ngi32.dll RVA 0x25d70: pixel read outside surface"),
                );
                let b = u32::from_le_bytes(
                    *pixels
                        .get(next as usize..)
                        .and_then(|remaining| remaining.first_chunk())
                        .expect("Ngi32.dll RVA 0x25d70: pixel read outside surface"),
                );
                let lo = (a & 0x0f0f_0f0f) + (b & 0x0f0f_0f0f);
                // The wider sum preserves the carry consumed by RCR.
                let hi = ((u64::from(a & 0xf0f0_f0f0) + u64::from(b & 0xf0f0_f0f0)) >> 1) as u32;
                let lo = ((lo >> 16).wrapping_add(lo) >> 2) & 0x0f0f;
                let hi = ((hi >> 16).wrapping_add(hi) >> 1) & 0xf0f0;
                let ptr = if backward {
                    ecx = ecx.wrapping_sub(2);
                    // The original reverse tail stores one pixel to the right of its source.
                    ecx.wrapping_add(4)
                } else {
                    ecx = ecx.wrapping_add(2);
                    ecx.wrapping_sub(2)
                };
                pixels
                    .get_mut(ptr as usize..)
                    .and_then(|remaining| remaining.first_chunk_mut::<2>())
                    .expect("Ngi32.dll RVA 0x25d70: pixel write outside surface")
                    .copy_from_slice(&((lo | hi) as u16).to_le_bytes());
            }
            ecx = row.wrapping_add(edx);
        }
        if backward || reverse == 0 {
            break;
        }
        backward = true;
        edx = edx.wrapping_neg();
        ecx = ecx.wrapping_add((width - 1).wrapping_mul(2));
        m5 <<= 16;
    }

    crate::mmx_write(stack, &[m0, m1, m2, m3, m4, m5, m6, m7], width >= 4);
    crate::mmx_empty(stack);
    0
}
