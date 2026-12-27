//! Addressed SSE point operations used by the Terrain bounds routines.

use super::memory::FastMemory;
use super::{HALF, LENGTH_FLOOR, THREE};
use crate::sse::{addps, addss, maxss, movss_load, mulps, mulss, shufps, subss, unpckhps, Xmm};

fn read_point<M: FastMemory + ?Sized>(
    mem: &mut M,
    address: u32,
    z_rva: u32,
    xy_rva: u32,
) -> Result<Xmm, M::Error> {
    let mut z = [0; 4];
    mem.read(address.wrapping_add(8), &mut z, z_rva)?;
    let mut xy = [0; 8];
    mem.read(address, &mut xy, xy_rva)?;
    Ok([
        u32::from_le_bytes(z),
        0,
        u32::from_le_bytes(xy[..4].try_into().unwrap()),
        u32::from_le_bytes(xy[4..].try_into().unwrap()),
    ])
}

fn read_row<M: FastMemory + ?Sized>(mem: &mut M, address: u32, rva: u32) -> Result<Xmm, M::Error> {
    let mut bytes = [0; 16];
    mem.read_aligned_16(address, &mut bytes, rva)?;
    Ok(std::array::from_fn(|i| {
        u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap())
    }))
}

fn write_point<M: FastMemory + ?Sized>(
    mem: &mut M,
    address: u32,
    value: Xmm,
    xy_rva: u32,
    z_rva: u32,
) -> Result<(), M::Error> {
    let mut xy = [0; 8];
    xy[..4].copy_from_slice(&value[0].to_le_bytes());
    xy[4..].copy_from_slice(&value[1].to_le_bytes());
    mem.write(address, &xy, xy_rva)?;
    mem.write(
        address.wrapping_add(8),
        &unpckhps(value, value)[0].to_le_bytes(),
        z_rva,
    )
}

/// Ngi32.dll RVA 0x1ca00, using the caller's address space.
pub fn rotate_1ca00_in<M: FastMemory + ?Sized>(
    mem: &mut M,
    ecx: u32,
    edx: u32,
    mxcsr: &mut u32,
) -> Result<(), M::Error> {
    let mut xmm0 = read_point(mem, edx, 0x1ca00, 0x1ca05)?;
    let xmm3 = read_row(mem, ecx, 0x1ca08)?;
    let mut xmm1 = xmm0;
    xmm0 = shufps(xmm0, xmm0, 0xaa);
    xmm0 = mulps(xmm0, xmm3, mxcsr);
    let mut xmm4 = read_row(mem, ecx.wrapping_add(0x10), 0x1ca15)?;
    xmm1 = shufps(xmm1, xmm1, 0x3f);
    xmm4 = mulps(xmm4, xmm1, mxcsr);
    let xmm5 = read_row(mem, ecx.wrapping_add(0x20), 0x1ca20)?;
    xmm1 = shufps(xmm1, xmm1, 0xff);
    xmm1 = mulps(xmm1, xmm5, mxcsr);
    xmm0 = addps(xmm0, xmm4, mxcsr);
    xmm0 = addps(xmm0, xmm1, mxcsr);
    write_point(mem, edx, xmm0, 0x1ca31, 0x1ca37)
}

/// Ngi32.dll RVA 0x1cad0, using the caller's address space.
pub fn rotate_scale_1cad0_in<M: FastMemory + ?Sized>(
    mem: &mut M,
    ecx: u32,
    edx: u32,
    v: u32,
    mxcsr: &mut u32,
) -> Result<(), M::Error> {
    let mut xmm7 = read_point(mem, edx, 0x1cad0, 0x1cad5)?;
    xmm7 = shufps(xmm7, xmm7, 0x4e);
    let mut xmm0 = read_point(mem, v, 0x1cae0, 0x1cae5)?;
    let mut xmm1 = xmm0;
    xmm0 = shufps(xmm0, xmm0, 0xaa);
    xmm0 = mulps(xmm0, read_row(mem, ecx, 0x1caef)?, mxcsr);
    let mut xmm4 = read_row(mem, ecx.wrapping_add(0x10), 0x1caf2)?;
    xmm1 = shufps(xmm1, xmm1, 0x3f);
    xmm4 = mulps(xmm4, xmm1, mxcsr);
    let xmm5 = read_row(mem, ecx.wrapping_add(0x20), 0x1cafd)?;
    xmm1 = shufps(xmm1, xmm1, 0xff);
    xmm1 = mulps(xmm1, xmm5, mxcsr);
    xmm0 = addps(xmm0, xmm4, mxcsr);
    xmm0 = addps(xmm0, xmm1, mxcsr);
    xmm0 = mulps(xmm0, xmm7, mxcsr);
    write_point(mem, v, xmm0, 0x1cb11, 0x1cb17)
}

/// Ngi32.dll RVA 0x1d6f0, using the caller's address space.
pub fn normalize_1d6f0_in<M: FastMemory + ?Sized>(
    mem: &mut M,
    ecx: u32,
    mxcsr: &mut u32,
) -> Result<(), M::Error> {
    let mut xmm0 = read_point(mem, ecx, 0x1d6f0, 0x1d6f5)?;
    let mut xmm7 = xmm0;
    xmm0 = mulps(xmm0, xmm0, mxcsr);
    let mut xmm3 = xmm0;
    xmm0 = shufps(xmm0, xmm0, 0x56);
    xmm0 = addss(xmm0, xmm3, mxcsr);
    xmm3 = shufps(xmm3, xmm3, 0x57);
    xmm3 = addss(xmm3, xmm0, mxcsr);
    xmm3 = maxss(xmm3, movss_load(LENGTH_FLOOR), mxcsr);
    let mut xmm1 = super::rsqrtss([0; 4], xmm3, mxcsr);
    xmm3 = mulss(xmm3, xmm1, mxcsr);
    xmm0 = movss_load(THREE);
    xmm3 = mulss(xmm3, xmm1, mxcsr);
    xmm1 = mulss(xmm1, movss_load(HALF), mxcsr);
    xmm0 = subss(xmm0, xmm3, mxcsr);
    xmm1 = mulss(xmm1, xmm0, mxcsr);
    xmm1 = shufps(xmm1, xmm1, 0x00);
    xmm7 = mulps(xmm7, xmm1, mxcsr);
    let mut xy = [0; 8];
    xy[..4].copy_from_slice(&xmm7[2].to_le_bytes());
    xy[4..].copy_from_slice(&xmm7[3].to_le_bytes());
    mem.write(ecx, &xy, 0x1d744)?;
    mem.write(ecx.wrapping_add(8), &xmm7[0].to_le_bytes(), 0x1d747)
}

#[cfg(test)]
mod tests;
