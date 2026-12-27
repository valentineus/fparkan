//! Ngi32.dll SSE FastProc array entries +0x1cbf0 and +0x1cd70.

use super::memory::{FastMemory, SliceMemory};
use crate::sse::{addps, mulps, shufps, subps, unpckhps, Xmm};

fn read<const N: usize, M: FastMemory + ?Sized>(
    mem: &mut M,
    address: u32,
    rva: u32,
) -> Result<[u8; N], M::Error> {
    let mut bytes = [0; N];
    mem.read(address, &mut bytes, rva)?;
    Ok(bytes)
}

fn lanes(bytes: [u8; 16]) -> Xmm {
    std::array::from_fn(|i| u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap()))
}

fn point<M: FastMemory + ?Sized>(
    mem: &mut M,
    address: u32,
    z_rva: u32,
    xy_rva: u32,
) -> Result<Xmm, M::Error> {
    // MOVSS precedes MOVHPS, even if the two operands fault independently.
    let z = u32::from_le_bytes(read(mem, address.wrapping_add(8), z_rva)?);
    let xy: [u8; 8] = read(mem, address, xy_rva)?;
    Ok([
        z,
        0,
        u32::from_le_bytes(xy[..4].try_into().unwrap()),
        u32::from_le_bytes(xy[4..].try_into().unwrap()),
    ])
}

#[allow(clippy::too_many_arguments)]
fn local_array<M: FastMemory + ?Sized>(
    mem: &mut M,
    mut dst: u32,
    matrix: u32,
    scale: Option<u32>,
    mut src: u32,
    stride: u32,
    count: u32,
    mxcsr: &mut u32,
) -> Result<u32, M::Error> {
    let mut eax = count;
    if eax == 0 {
        return Ok(eax);
    }
    let (rows, scale_rvas, src_rvas, dst_rvas) = if scale.is_some() {
        (
            [0x1cd79, 0x1cd7c, 0x1cd83],
            [0x1cd8e, 0x1cd96],
            [0x1cda9, 0x1cdae],
            [0x1cde0, 0x1cde6],
        )
    } else {
        (
            [0x1cbf9, 0x1cbfc, 0x1cc03],
            [0, 0],
            [0x1cc19, 0x1cc1e],
            [0x1cc4d, 0x1cc53],
        )
    };
    let mut load_row = |address, rva| {
        let mut bytes = [0; 16];
        mem.read_aligned_16(address, &mut bytes, rva)?;
        Ok(lanes(bytes))
    };
    let xmm5 = load_row(matrix, rows[0])?;
    let xmm6 = load_row(matrix.wrapping_add(0x10), rows[1])?;
    let xmm7 = load_row(matrix.wrapping_add(0x20), rows[2])?;
    let scale = match scale {
        Some(address) => {
            let scale = point(mem, address, scale_rvas[0], scale_rvas[1])?;
            Some(shufps(scale, scale, 0x4e))
        }
        None => None,
    };
    let xmm4 = shufps(xmm7, unpckhps(xmm5, xmm6), 0xef);
    loop {
        let v = point(mem, src, src_rvas[0], src_rvas[1])?;
        let v = subps(v, xmm4, mxcsr);
        let x = mulps(shufps(v, v, 0xaa), xmm5, mxcsr);
        let y = mulps(shufps(v, v, 0xff), xmm6, mxcsr);
        let xy = if scale.is_some() {
            Some(addps(x, y, mxcsr))
        } else {
            None
        };
        let z = mulps(shufps(v, v, 0), xmm7, mxcsr);
        let xy = xy.unwrap_or_else(|| addps(x, y, mxcsr));
        let result = addps(xy, z, mxcsr);
        let result = if let Some(scale) = scale {
            mulps(result, scale, mxcsr)
        } else {
            result
        };
        let mut xy = [0; 8];
        xy[..4].copy_from_slice(&result[0].to_le_bytes());
        xy[4..].copy_from_slice(&result[1].to_le_bytes());
        mem.write(dst, &xy, dst_rvas[0])?;
        let z = unpckhps(result, result)[0].to_le_bytes();
        mem.write(dst.wrapping_add(8), &z, dst_rvas[1])?;
        src = src.wrapping_add(stride);
        dst = dst.wrapping_add(stride);
        eax = eax.wrapping_sub(1);
        if eax == 0 {
            return Ok(eax);
        }
    }
}

/// Addressed form of Ngi32.dll RVA 0x1cbf0.
pub fn local_array_1cbf0_in<M: FastMemory + ?Sized>(
    mem: &mut M,
    ecx: u32,
    edx: u32,
    src: u32,
    stride: u32,
    count: u32,
    mxcsr: &mut u32,
) -> Result<u32, M::Error> {
    local_array(mem, ecx, edx, None, src, stride, count, mxcsr)
}

/// Addressed form of Ngi32.dll RVA 0x1cd70.
#[allow(clippy::too_many_arguments)]
pub fn local_array_1cd70_in<M: FastMemory + ?Sized>(
    mem: &mut M,
    ecx: u32,
    edx: u32,
    scale: u32,
    src: u32,
    stride: u32,
    count: u32,
    mxcsr: &mut u32,
) -> Result<u32, M::Error> {
    local_array(mem, ecx, edx, Some(scale), src, stride, count, mxcsr)
}

/// Slice form of Ngi32.dll RVA 0x1cbf0.
pub fn local_array_1cbf0(
    mem: &mut [u8],
    ecx: u32,
    edx: u32,
    src: u32,
    stride: u32,
    count: u32,
    mxcsr: &mut u32,
) -> u32 {
    let mut mem = SliceMemory {
        bytes: mem,
        entry: 0x1cbf0,
    };
    local_array_1cbf0_in(&mut mem, ecx, edx, src, stride, count, mxcsr)
        .unwrap_or_else(|never| match never {})
}

/// Slice form of Ngi32.dll RVA 0x1cd70.
#[allow(clippy::too_many_arguments)]
pub fn local_array_1cd70(
    mem: &mut [u8],
    ecx: u32,
    edx: u32,
    scale: u32,
    src: u32,
    stride: u32,
    count: u32,
    mxcsr: &mut u32,
) -> u32 {
    let mut mem = SliceMemory {
        bytes: mem,
        entry: 0x1cd70,
    };
    local_array_1cd70_in(&mut mem, ecx, edx, scale, src, stride, count, mxcsr)
        .unwrap_or_else(|never| match never {})
}

#[cfg(test)]
mod tests;
