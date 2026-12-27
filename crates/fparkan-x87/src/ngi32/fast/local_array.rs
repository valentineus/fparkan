//! Ngi32.dll SSE FastProc +0x80, RVA 0x1cbf0.

use super::{movaps, movhps, movlps_store, movss, movss_store};
use crate::sse::{addps, mulps, shufps, subps, unpckhps};

/// Transform a strided array of points into the local coordinate system.
/// Matrix, source and destination can overlap. All four SSE lanes participate
/// in arithmetic, and the two destination stores occur separately.
pub fn local_array_1cbf0(
    mem: &mut [u8],
    ecx: u32,
    edx: u32,
    src: u32,
    stride: u32,
    count: u32,
    mxcsr: &mut u32,
) -> u32 {
    const RVA: u32 = 0x1cbf0;
    let mut eax = count;
    if eax == 0 {
        return eax;
    }

    let xmm5 = movaps(mem, edx, RVA);
    let xmm6 = movaps(mem, edx.wrapping_add(0x10), RVA);
    let xmm3 = unpckhps(xmm5, xmm6);
    let xmm7 = movaps(mem, edx.wrapping_add(0x20), RVA);
    let xmm4 = shufps(xmm7, xmm3, 0xef);
    let mut src = src;
    let mut dst = ecx;
    loop {
        let xmm0 = movss(mem, src.wrapping_add(8), RVA);
        let xmm0 = movhps(xmm0, mem, src, RVA);
        let xmm0 = subps(xmm0, xmm4, mxcsr);
        let mut xmm1 = xmm0;
        let mut xmm2 = xmm0;
        let xmm0 = mulps(shufps(xmm0, xmm0, 0xaa), xmm5, mxcsr);
        xmm1 = mulps(shufps(xmm1, xmm1, 0xff), xmm6, mxcsr);
        xmm2 = mulps(shufps(xmm2, xmm2, 0), xmm7, mxcsr);
        let xmm0 = addps(xmm0, xmm1, mxcsr);
        let xmm0 = addps(xmm0, xmm2, mxcsr);
        movlps_store(mem, dst, xmm0, RVA);
        movss_store(mem, dst.wrapping_add(8), unpckhps(xmm0, xmm0), RVA);
        src = src.wrapping_add(stride);
        dst = dst.wrapping_add(stride);
        eax = eax.wrapping_sub(1);
        if eax == 0 {
            return eax;
        }
    }
}

#[cfg(test)]
mod tests;
