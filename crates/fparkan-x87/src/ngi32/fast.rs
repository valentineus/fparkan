//! Ngi32.dll g_FastProc entries selected on an SSE (Katmai) processor.
//!
//! `mem` is the address space: operands are byte addresses into it. MOVAPS
//! and MULPS with a memory operand fault in the original on an address that
//! is not 16-byte aligned; here they panic with the function RVA.

use crate::sse::{
    addps, addss, cmpneqps, maxss, movmskps, movss_load, mulps, mulss, rcpps, rsqrtss, shufps,
    subps, subss, unpckhps, unpcklps, Xmm,
};
use crate::X87Stack;

mod local_array;
pub use local_array::local_array_1cbf0;

// Ngi32.dll .data 0x37200: 1.0
const ONE: u32 = 0x3f80_0000;
// Ngi32.dll .data 0x37214: smallest squared length
const LENGTH_FLOOR: u32 = 0x0220_0000;
// Ngi32.dll .data 0x37224: 0.0
const ZERO: u32 = 0;
// Ngi32.dll .data 0x37228: 3.0
const THREE: u32 = 0x4040_0000;
// Ngi32.dll .data 0x37230..0x3723f: 255.0 x4
const COLOR_SCALE: Xmm = [0x437f_0000; 4];
// Ngi32.dll .rdata 0x31214: 0.5
const HALF: u32 = 0x3f00_0000;

fn bytes(mem: &[u8], addr: u32, len: usize, rva: u32) -> &[u8] {
    mem.get(addr as usize..)
        .and_then(|m| m.get(..len))
        .unwrap_or_else(|| panic!("Ngi32.dll RVA {rva:#x}: read outside memory at {addr:#x}"))
}

fn bytes_mut(mem: &mut [u8], addr: u32, len: usize, rva: u32) -> &mut [u8] {
    mem.get_mut(addr as usize..)
        .and_then(|m| m.get_mut(..len))
        .unwrap_or_else(|| panic!("Ngi32.dll RVA {rva:#x}: write outside memory at {addr:#x}"))
}

fn check_aligned(addr: u32, rva: u32) {
    assert_eq!(
        addr & 15,
        0,
        "Ngi32.dll RVA {rva:#x}: unaligned 16-byte operand at {addr:#x}"
    );
}

// MOV r32, m32 / FLD m32 / MOVSS xmm, m32 source bits.
fn word(mem: &[u8], addr: u32, rva: u32) -> u32 {
    u32::from_le_bytes(bytes(mem, addr, 4, rva).try_into().unwrap())
}

// MOV m32, r32 / FSTP m32 / MOVSS m32, xmm.
fn put(mem: &mut [u8], addr: u32, value: u32, rva: u32) {
    bytes_mut(mem, addr, 4, rva).copy_from_slice(&value.to_le_bytes());
}

fn movups(mem: &[u8], addr: u32, rva: u32) -> Xmm {
    let (words, _) = bytes(mem, addr, 16, rva).as_chunks::<4>();
    std::array::from_fn(|i| u32::from_le_bytes(words[i]))
}

// MOVAPS xmm, m128 and the m128 operand of MULPS.
fn movaps(mem: &[u8], addr: u32, rva: u32) -> Xmm {
    check_aligned(addr, rva);
    movups(mem, addr, rva)
}

fn movups_store(mem: &mut [u8], addr: u32, x: Xmm, rva: u32) {
    let dst = bytes_mut(mem, addr, 16, rva);
    for (slot, lane) in dst.as_chunks_mut::<4>().0.iter_mut().zip(x) {
        *slot = lane.to_le_bytes();
    }
}

fn movaps_store(mem: &mut [u8], addr: u32, x: Xmm, rva: u32) {
    check_aligned(addr, rva);
    movups_store(mem, addr, x, rva);
}

// MOVSS xmm, m32
fn movss(mem: &[u8], addr: u32, rva: u32) -> Xmm {
    movss_load(word(mem, addr, rva))
}

// MOVHPS xmm, m64: lanes 2 and 3 from memory.
fn movhps(x: Xmm, mem: &[u8], addr: u32, rva: u32) -> Xmm {
    let low = word(mem, addr, rva);
    let high = word(mem, addr.wrapping_add(4), rva);
    [x[0], x[1], low, high]
}

// MOVLPS xmm, m64: lanes 0 and 1 from memory.
fn movlps(x: Xmm, mem: &[u8], addr: u32, rva: u32) -> Xmm {
    [
        word(mem, addr, rva),
        word(mem, addr.wrapping_add(4), rva),
        x[2],
        x[3],
    ]
}

// MOVLPS m64, xmm
fn movlps_store(mem: &mut [u8], addr: u32, x: Xmm, rva: u32) {
    let dst = bytes_mut(mem, addr, 8, rva);
    dst[..4].copy_from_slice(&x[0].to_le_bytes());
    dst[4..].copy_from_slice(&x[1].to_le_bytes());
}

// MOVHPS m64, xmm
fn movhps_store(mem: &mut [u8], addr: u32, x: Xmm, rva: u32) {
    let dst = bytes_mut(mem, addr, 8, rva);
    dst[..4].copy_from_slice(&x[2].to_le_bytes());
    dst[4..].copy_from_slice(&x[3].to_le_bytes());
}

// MOVSS m32, xmm
fn movss_store(mem: &mut [u8], addr: u32, x: Xmm, rva: u32) {
    put(mem, addr, x[0], rva);
}

// Ngi32.dll RVA 0x1c540
pub fn matrix_product_1c540(
    mem: &mut [u8],
    ecx: u32,
    edx: u32,
    b: u32,
    mxcsr: &mut u32,
    x87: &mut X87Stack,
) -> u32 {
    if (b | ecx | edx) & 15 == 0 {
        return matrix_product_1c620(mem, ecx, edx, b, mxcsr, x87);
    }
    const RVA: u32 = 0x1c540;
    let eax = b;
    let mut xmm0 = movss(mem, edx, RVA);
    let xmm4 = movups(mem, eax, RVA);
    xmm0 = shufps(xmm0, xmm0, 0x00);
    let mut xmm1 = movss(mem, edx.wrapping_add(0x04), RVA);
    xmm0 = mulps(xmm0, xmm4, mxcsr);
    let xmm5 = movups(mem, eax.wrapping_add(0x10), RVA);
    xmm1 = shufps(xmm1, xmm1, 0x00);
    let mut xmm2 = movss(mem, edx.wrapping_add(0x08), RVA);
    xmm1 = mulps(xmm1, xmm5, mxcsr);
    let xmm6 = movups(mem, eax.wrapping_add(0x20), RVA);
    xmm2 = shufps(xmm2, xmm2, 0x00);
    x87.fld_m32(word(mem, edx.wrapping_add(0x0c), RVA));
    xmm1 = addps(xmm1, xmm0, mxcsr);
    xmm0 = movss(mem, edx.wrapping_add(0x10), RVA);
    xmm2 = mulps(xmm2, xmm6, mxcsr);
    xmm0 = shufps(xmm0, xmm0, 0x00);
    xmm2 = addps(xmm2, xmm1, mxcsr);
    xmm1 = movss(mem, edx.wrapping_add(0x14), RVA);
    xmm0 = mulps(xmm0, xmm4, mxcsr);
    xmm1 = shufps(xmm1, xmm1, 0x00);
    movups_store(mem, ecx, xmm2, RVA);
    xmm1 = mulps(xmm1, xmm5, mxcsr);
    x87.fadd_m32(word(mem, ecx.wrapping_add(0x0c), RVA));
    xmm2 = movss(mem, edx.wrapping_add(0x18), RVA);
    xmm1 = addps(xmm1, xmm0, mxcsr);
    xmm2 = shufps(xmm2, xmm2, 0x00);
    put(mem, ecx.wrapping_add(0x0c), x87.fstp_m32(), RVA);
    xmm2 = mulps(xmm2, xmm6, mxcsr);
    x87.fld_m32(word(mem, edx.wrapping_add(0x1c), RVA));
    xmm0 = movss(mem, edx.wrapping_add(0x20), RVA);
    xmm2 = addps(xmm2, xmm1, mxcsr);
    xmm0 = shufps(xmm0, xmm0, 0x00);
    xmm1 = movss(mem, edx.wrapping_add(0x24), RVA);
    xmm0 = mulps(xmm0, xmm4, mxcsr);
    xmm1 = shufps(xmm1, xmm1, 0x00);
    movups_store(mem, ecx.wrapping_add(0x10), xmm2, RVA);
    xmm1 = mulps(xmm1, xmm5, mxcsr);
    x87.fadd_m32(word(mem, ecx.wrapping_add(0x1c), RVA));
    xmm2 = movss(mem, edx.wrapping_add(0x28), RVA);
    xmm0 = addps(xmm0, xmm1, mxcsr);
    xmm2 = shufps(xmm2, xmm2, 0x00);
    put(mem, ecx.wrapping_add(0x1c), x87.fstp_m32(), RVA);
    xmm2 = mulps(xmm2, xmm6, mxcsr);
    x87.fld_m32(word(mem, edx.wrapping_add(0x2c), RVA));
    let eax = ZERO;
    let edx = ONE;
    xmm0 = addps(xmm0, xmm2, mxcsr);
    put(mem, ecx.wrapping_add(0x30), eax, RVA);
    put(mem, ecx.wrapping_add(0x34), eax, RVA);
    put(mem, ecx.wrapping_add(0x38), eax, RVA);
    movups_store(mem, ecx.wrapping_add(0x20), xmm0, RVA);
    put(mem, ecx.wrapping_add(0x3c), edx, RVA);
    x87.fadd_m32(word(mem, ecx.wrapping_add(0x2c), RVA));
    put(mem, ecx.wrapping_add(0x2c), x87.fstp_m32(), RVA);
    eax
}

// Ngi32.dll RVA 0x1c620
pub fn matrix_product_1c620(
    mem: &mut [u8],
    ecx: u32,
    edx: u32,
    b: u32,
    mxcsr: &mut u32,
    x87: &mut X87Stack,
) -> u32 {
    const RVA: u32 = 0x1c620;
    let eax = b;
    let mut xmm0 = movss(mem, edx, RVA);
    let xmm4 = movaps(mem, eax, RVA);
    xmm0 = shufps(xmm0, xmm0, 0x00);
    let mut xmm1 = movss(mem, edx.wrapping_add(0x04), RVA);
    xmm0 = mulps(xmm0, xmm4, mxcsr);
    let xmm5 = movaps(mem, eax.wrapping_add(0x10), RVA);
    xmm1 = shufps(xmm1, xmm1, 0x00);
    let mut xmm2 = movss(mem, edx.wrapping_add(0x08), RVA);
    xmm1 = mulps(xmm1, xmm5, mxcsr);
    let xmm6 = movaps(mem, eax.wrapping_add(0x20), RVA);
    xmm2 = shufps(xmm2, xmm2, 0x00);
    x87.fld_m32(word(mem, edx.wrapping_add(0x0c), RVA));
    xmm1 = addps(xmm1, xmm0, mxcsr);
    xmm0 = movss(mem, edx.wrapping_add(0x10), RVA);
    xmm2 = mulps(xmm2, xmm6, mxcsr);
    xmm0 = shufps(xmm0, xmm0, 0x00);
    xmm2 = addps(xmm2, xmm1, mxcsr);
    xmm1 = movss(mem, edx.wrapping_add(0x14), RVA);
    xmm0 = mulps(xmm0, xmm4, mxcsr);
    xmm1 = shufps(xmm1, xmm1, 0x00);
    movaps_store(mem, ecx, xmm2, RVA);
    xmm1 = mulps(xmm1, xmm5, mxcsr);
    x87.fadd_m32(word(mem, ecx.wrapping_add(0x0c), RVA));
    xmm2 = movss(mem, edx.wrapping_add(0x18), RVA);
    xmm1 = addps(xmm1, xmm0, mxcsr);
    xmm2 = shufps(xmm2, xmm2, 0x00);
    put(mem, ecx.wrapping_add(0x0c), x87.fstp_m32(), RVA);
    xmm2 = mulps(xmm2, xmm6, mxcsr);
    x87.fld_m32(word(mem, edx.wrapping_add(0x1c), RVA));
    xmm0 = movss(mem, edx.wrapping_add(0x20), RVA);
    xmm2 = addps(xmm2, xmm1, mxcsr);
    xmm0 = shufps(xmm0, xmm0, 0x00);
    xmm1 = movss(mem, edx.wrapping_add(0x24), RVA);
    xmm0 = mulps(xmm0, xmm4, mxcsr);
    xmm1 = shufps(xmm1, xmm1, 0x00);
    movaps_store(mem, ecx.wrapping_add(0x10), xmm2, RVA);
    xmm1 = mulps(xmm1, xmm5, mxcsr);
    x87.fadd_m32(word(mem, ecx.wrapping_add(0x1c), RVA));
    xmm2 = movss(mem, edx.wrapping_add(0x28), RVA);
    xmm0 = addps(xmm0, xmm1, mxcsr);
    xmm2 = shufps(xmm2, xmm2, 0x00);
    put(mem, ecx.wrapping_add(0x1c), x87.fstp_m32(), RVA);
    xmm2 = mulps(xmm2, xmm6, mxcsr);
    x87.fld_m32(word(mem, edx.wrapping_add(0x2c), RVA));
    let eax = ZERO;
    let edx = ONE;
    xmm0 = addps(xmm0, xmm2, mxcsr);
    put(mem, ecx.wrapping_add(0x30), eax, RVA);
    put(mem, ecx.wrapping_add(0x34), eax, RVA);
    put(mem, ecx.wrapping_add(0x38), eax, RVA);
    movaps_store(mem, ecx.wrapping_add(0x20), xmm0, RVA);
    put(mem, ecx.wrapping_add(0x3c), edx, RVA);
    x87.fadd_m32(word(mem, ecx.wrapping_add(0x2c), RVA));
    put(mem, ecx.wrapping_add(0x2c), x87.fstp_m32(), RVA);
    eax
}

// The two bodies differ only in MOVUPS/MOVAPS. Row stores precede the

// Ngi32.dll RVA 0x1ca00
pub fn rotate_1ca00(mem: &mut [u8], ecx: u32, edx: u32, mxcsr: &mut u32) {
    const RVA: u32 = 0x1ca00;
    let mut xmm0 = movss(mem, edx.wrapping_add(0x08), RVA);
    xmm0 = movhps(xmm0, mem, edx, RVA);
    let xmm3 = movaps(mem, ecx, RVA);
    let mut xmm1 = xmm0;
    xmm0 = shufps(xmm0, xmm0, 0xaa);
    xmm0 = mulps(xmm0, xmm3, mxcsr);
    let mut xmm4 = movaps(mem, ecx.wrapping_add(0x10), RVA);
    xmm1 = shufps(xmm1, xmm1, 0x3f);
    xmm4 = mulps(xmm4, xmm1, mxcsr);
    let xmm5 = movaps(mem, ecx.wrapping_add(0x20), RVA);
    xmm1 = shufps(xmm1, xmm1, 0xff);
    xmm1 = mulps(xmm1, xmm5, mxcsr);
    xmm0 = addps(xmm0, xmm4, mxcsr);
    xmm0 = addps(xmm0, xmm1, mxcsr);
    movlps_store(mem, edx, xmm0, RVA);
    xmm0 = unpckhps(xmm0, xmm0);
    movss_store(mem, edx.wrapping_add(0x08), xmm0, RVA);
}

/// Ngi32.dll RVA 0x1ca00, with an aligned matrix and a copied vector.
/// The fourth SIMD lane participates in the operations and updates MXCSR.
pub fn rotate_vector_1ca00(matrix: &[u32; 16], mut vector: [u32; 3], mxcsr: &mut u32) -> [u32; 3] {
    let mut memory = [0_u8; 80];
    for (slot, value) in memory[..64].chunks_exact_mut(4).zip(*matrix) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
    for (slot, value) in memory[64..76].chunks_exact_mut(4).zip(vector) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
    rotate_1ca00(&mut memory, 0, 64, mxcsr);
    for (value, slot) in vector.iter_mut().zip(memory[64..76].chunks_exact(4)) {
        *value = u32::from_le_bytes(slot.try_into().unwrap());
    }
    vector
}

// Ngi32.dll RVA 0x1cad0
pub fn rotate_scale_1cad0(mem: &mut [u8], ecx: u32, edx: u32, v: u32, mxcsr: &mut u32) {
    const RVA: u32 = 0x1cad0;
    let mut xmm7 = movss(mem, edx.wrapping_add(0x08), RVA);
    xmm7 = movhps(xmm7, mem, edx, RVA);
    let edx = v;
    xmm7 = shufps(xmm7, xmm7, 0x4e);
    let mut xmm0 = movss(mem, edx.wrapping_add(0x08), RVA);
    xmm0 = movhps(xmm0, mem, edx, RVA);
    let mut xmm1 = xmm0;
    xmm0 = shufps(xmm0, xmm0, 0xaa);
    xmm0 = mulps(xmm0, movaps(mem, ecx, RVA), mxcsr);
    let mut xmm4 = movaps(mem, ecx.wrapping_add(0x10), RVA);
    xmm1 = shufps(xmm1, xmm1, 0x3f);
    xmm4 = mulps(xmm4, xmm1, mxcsr);
    let xmm5 = movaps(mem, ecx.wrapping_add(0x20), RVA);
    xmm1 = shufps(xmm1, xmm1, 0xff);
    xmm1 = mulps(xmm1, xmm5, mxcsr);
    xmm0 = addps(xmm0, xmm4, mxcsr);
    xmm0 = addps(xmm0, xmm1, mxcsr);
    xmm0 = mulps(xmm0, xmm7, mxcsr);
    movlps_store(mem, edx, xmm0, RVA);
    xmm0 = unpckhps(xmm0, xmm0);
    movss_store(mem, edx.wrapping_add(0x08), xmm0, RVA);
}

// Ngi32.dll RVA 0x1cd70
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
    const RVA: u32 = 0x1cd70;
    let mut ecx = ecx;
    let mut eax = count;
    if eax == 0 {
        return eax;
    }
    let xmm5 = movaps(mem, edx, RVA);
    let xmm6 = movaps(mem, edx.wrapping_add(0x10), RVA);
    let mut xmm0 = xmm5;
    let xmm7 = movaps(mem, edx.wrapping_add(0x20), RVA);
    let edx = scale;
    let mut xmm4 = xmm7;
    let mut xmm3 = movss(mem, edx.wrapping_add(0x08), RVA);
    xmm0 = unpckhps(xmm0, xmm6);
    xmm3 = movhps(xmm3, mem, edx, RVA);
    xmm4 = shufps(xmm4, xmm0, 0xef);
    let mut edx = src;
    let ebx = stride;
    xmm3 = shufps(xmm3, xmm3, 0x4e);
    loop {
        xmm0 = movss(mem, edx.wrapping_add(0x08), RVA);
        xmm0 = movhps(xmm0, mem, edx, RVA);
        xmm0 = subps(xmm0, xmm4, mxcsr);
        let mut xmm1 = xmm0;
        xmm0 = shufps(xmm0, xmm0, 0xaa);
        xmm0 = mulps(xmm0, xmm5, mxcsr);
        let mut xmm2 = xmm1;
        xmm1 = shufps(xmm1, xmm1, 0xff);
        xmm1 = mulps(xmm1, xmm6, mxcsr);
        xmm2 = shufps(xmm2, xmm2, 0x00);
        xmm0 = addps(xmm0, xmm1, mxcsr);
        xmm2 = mulps(xmm2, xmm7, mxcsr);
        xmm0 = addps(xmm0, xmm2, mxcsr);
        xmm0 = mulps(xmm0, xmm3, mxcsr);
        movlps_store(mem, ecx, xmm0, RVA);
        xmm0 = unpckhps(xmm0, xmm0);
        movss_store(mem, ecx.wrapping_add(0x08), xmm0, RVA);
        edx = edx.wrapping_add(ebx);
        ecx = ecx.wrapping_add(ebx);
        eax = eax.wrapping_sub(1);
        if eax == 0 {
            return eax;
        }
    }
}

// Ngi32.dll RVA 0x1cf50
pub fn local_point_1cf50(mem: &mut [u8], ecx: u32, edx: u32, v: u32, mxcsr: &mut u32) {
    const RVA: u32 = 0x1cf50;
    let xmm5 = movaps(mem, ecx, RVA);
    let xmm6 = movaps(mem, ecx.wrapping_add(0x10), RVA);
    let mut xmm1 = xmm5;
    let xmm7 = movaps(mem, ecx.wrapping_add(0x20), RVA);
    let ecx = v;
    xmm1 = shufps(xmm1, xmm6, 0xee);
    let mut xmm0 = movss(mem, ecx.wrapping_add(0x08), RVA);
    let mut xmm3 = xmm7;
    xmm0 = movhps(xmm0, mem, ecx, RVA);
    xmm3 = shufps(xmm3, xmm1, 0xdf);
    let mut xmm4 = movss(mem, edx.wrapping_add(0x08), RVA);
    xmm0 = subps(xmm0, xmm3, mxcsr);
    xmm4 = movhps(xmm4, mem, edx, RVA);
    xmm1 = xmm0;
    xmm0 = shufps(xmm0, xmm0, 0xaa);
    xmm0 = mulps(xmm0, xmm5, mxcsr);
    let mut xmm2 = xmm1;
    xmm1 = shufps(xmm1, xmm1, 0xff);
    xmm1 = mulps(xmm1, xmm6, mxcsr);
    xmm2 = shufps(xmm2, xmm2, 0x00);
    xmm2 = mulps(xmm2, xmm7, mxcsr);
    xmm0 = addps(xmm0, xmm1, mxcsr);
    xmm4 = shufps(xmm4, xmm4, 0x4e);
    xmm0 = addps(xmm0, xmm2, mxcsr);
    xmm0 = mulps(xmm0, xmm4, mxcsr);
    movlps_store(mem, ecx, xmm0, RVA);
    xmm0 = unpckhps(xmm0, xmm0);
    movss_store(mem, ecx.wrapping_add(0x08), xmm0, RVA);
}

// Ngi32.dll RVA 0x1d280. The fourth lane also participates in arithmetic.
struct TransformColumns1d280 {
    x: Xmm,
    y: Xmm,
    z: Xmm,
    translation: Xmm,
}

impl TransformColumns1d280 {
    fn from_rows(row0: Xmm, row1: Xmm, row2: Xmm) -> Self {
        let low = unpcklps(row0, row1);
        let high = unpckhps(row0, row1);
        Self {
            x: shufps(low, row2, 0xc4),
            y: shufps(low, row2, 0xde),
            z: shufps(high, row2, 0xe4),
            translation: shufps(high, row2, 0xfe),
        }
    }

    fn transform(&self, xy: Xmm, z: Xmm, mxcsr: &mut u32) -> Xmm {
        let mut x = shufps(xy, xy, 0x00);
        x = mulps(x, self.x, mxcsr);
        let y = shufps(xy, xy, 0x55);
        let y = mulps(y, self.y, mxcsr);
        x = addps(x, self.translation, mxcsr);
        let z = shufps(z, z, 0x00);
        let z = mulps(z, self.z, mxcsr);
        x = addps(x, y, mxcsr);
        addps(x, z, mxcsr)
    }
}

/// Ngi32.dll RVA 0x1d280. Matrix, source and destination may overlap.
pub fn transform_array_1d280(
    mem: &mut [u8],
    ecx: u32,
    edx: u32,
    src: u32,
    stride: u32,
    count: u32,
    mxcsr: &mut u32,
) -> u32 {
    const RVA: u32 = 0x1d280;
    let mut ecx = ecx;
    let mut eax = count;
    if eax == 0 {
        return eax;
    }
    let row0 = movaps(mem, edx, RVA);
    let row1 = movaps(mem, edx.wrapping_add(0x10), RVA);
    let row2 = movaps(mem, edx.wrapping_add(0x20), RVA);
    let columns = TransformColumns1d280::from_rows(row0, row1, row2);
    let mut edx = src;
    let ebx = stride;
    loop {
        // Both source loads precede the two separate destination stores.
        let xy = movlps([0; 4], mem, edx, RVA);
        let z = movss(mem, edx.wrapping_add(0x08), RVA);
        let result = columns.transform(xy, z, mxcsr);
        movlps_store(mem, ecx, result, RVA);
        movss_store(mem, ecx.wrapping_add(0x08), unpckhps(result, result), RVA);
        edx = edx.wrapping_add(ebx);
        ecx = ecx.wrapping_add(ebx);
        eax = eax.wrapping_sub(1);
        if eax == 0 {
            return eax;
        }
    }
}

/// The same entry over an in-place array of three-component points.
pub fn transform_points_1d280(matrix: &[u32; 12], points: &mut [[u32; 3]], mxcsr: &mut u32) {
    if points.is_empty() {
        return;
    }
    let columns = TransformColumns1d280::from_rows(
        matrix[0..4].try_into().unwrap(),
        matrix[4..8].try_into().unwrap(),
        matrix[8..12].try_into().unwrap(),
    );
    for point in points {
        let [x, y, z] = *point;
        let result = columns.transform([x, y, 0, 0], movss_load(z), mxcsr);
        point[..2].copy_from_slice(&result[..2]);
        point[2] = result[2];
    }
}

// Ngi32.dll RVA 0x1d6f0
pub fn normalize_1d6f0(mem: &mut [u8], ecx: u32, mxcsr: &mut u32) {
    const RVA: u32 = 0x1d6f0;
    let mut xmm0 = movss(mem, ecx.wrapping_add(0x08), RVA);
    xmm0 = movhps(xmm0, mem, ecx, RVA);
    let mut xmm7 = xmm0;
    xmm0 = mulps(xmm0, xmm0, mxcsr);
    let mut xmm3 = xmm0;
    xmm0 = shufps(xmm0, xmm0, 0x56);
    xmm0 = addss(xmm0, xmm3, mxcsr);
    xmm3 = shufps(xmm3, xmm3, 0x57);
    xmm3 = addss(xmm3, xmm0, mxcsr);
    xmm3 = maxss(xmm3, movss_load(LENGTH_FLOOR), mxcsr);
    // Lanes 1..3 of the caller's XMM1 are never read back.
    let mut xmm1 = rsqrtss([0; 4], xmm3, mxcsr);
    xmm3 = mulss(xmm3, xmm1, mxcsr);
    xmm0 = movss_load(THREE);
    xmm3 = mulss(xmm3, xmm1, mxcsr);
    xmm1 = mulss(xmm1, movss_load(HALF), mxcsr);
    xmm0 = subss(xmm0, xmm3, mxcsr);
    xmm1 = mulss(xmm1, xmm0, mxcsr);
    xmm1 = shufps(xmm1, xmm1, 0x00);
    xmm7 = mulps(xmm7, xmm1, mxcsr);
    movhps_store(mem, ecx, xmm7, RVA);
    movss_store(mem, ecx.wrapping_add(0x08), xmm7, RVA);
}

/// Ngi32.dll RVA 0x15d80. Interpolate two quaternions into `out`.
pub fn quaternion_slerp_15d80(
    mem: &mut [u8],
    ecx: u32,
    edx: u32,
    out: u32,
    t_bits: u32,
    cell: &mut u32,
    mxcsr: &mut u32,
    stack: &mut X87Stack,
) -> u32 {
    const RVA: u32 = 0x15d80;
    const ARC_THRESHOLD: u32 = 0x3727_c5ac;

    // X87 accumulates products in descending order of their byte offsets.
    for i in (0..4).rev() {
        stack.fld_m32(word(mem, ecx.wrapping_add(4 * i), RVA));
        stack.fmul_m32(word(mem, edx.wrapping_add(4 * i), RVA));
        if i != 3 {
            stack.faddp_st1();
        }
    }
    let mut dot = stack.fstp_m32();
    stack.fld_m32(dot);
    let sign_test = stack.fcomp_m32(ZERO);
    let sign = if sign_test & 0x0500 == 0x0100 {
        stack.fld_m32(dot);
        stack.fchs();
        dot = stack.fstp_m32();
        0xbf80_0000
    } else {
        ONE
    };

    stack.fld_m32(ONE);
    stack.fsub_m32(dot);
    let arc_test = stack.fcomp_m32(ARC_THRESHOLD);
    if arc_test & 0x4100 == 0 {
        stack.fld_m32(dot);
        let mut errno = 0;
        crate::crt::ci_acos(stack, &mut errno);
        let angle = stack.fstp_m32();
        stack.fld_m32(dot);
        stack.fmul_m32(dot);
        stack.fsubr_m32(ONE);
        let sine_squared = stack.fstp_m32();
        crate::ngi32::normal::rsqrt_1d6d0_stack(stack, sine_squared, cell, mxcsr);
        let inverse = stack.fstp_m32();

        stack.fld_m32(angle);
        stack.fmul_m32(t_bits);
        stack.fsincos();
        stack.fxch(1);
        stack.fmul_m32(inverse);
        let b = stack.fst_m32();
        stack.fmul_m32(dot);
        stack.fsubp_st1();
        let a = stack.fstp_m32();
        stack.fld_m32(a);
        stack.fld_m32(b);
    } else {
        stack.fld_m32(ONE);
        stack.fsub_m32(t_bits);
        stack.fld_m32(t_bits);
    }
    stack.fmul_m32(sign);
    // MOVUPS reads both inputs before the single output store, including aliases.
    let second = movups(mem, edx, RVA);
    let first = movups(mem, ecx, RVA);
    let b = stack.fstp_m32();
    let second = mulps(second, [b; 4], mxcsr);
    let a = stack.fstp_m32();
    let first = mulps(first, [a; 4], mxcsr);
    let result = crate::sse::addps(first, second, mxcsr);
    movups_store(mem, out, result, RVA);
    out
}

/// Ngi32.dll RVA 0x17d70. Convert a quaternion to a matrix.
pub fn quaternion_matrix_17d70(mem: &mut [u8], ecx: u32, edx: u32, x87: &mut X87Stack) {
    let q = |mem: &[u8], offset: u32, rva| word(mem, ecx.wrapping_add(offset), rva);
    let dst = |offset: u32| edx.wrapping_add(offset);

    // Early matrix stores may overwrite the quaternion before later reads.
    x87.fld_m32(q(mem, 4, 0x17d73));
    x87.fld_st(0);
    x87.fmulp_st(1);
    put(mem, dst(0x3c), ONE, 0x17d7c);
    put(mem, dst(0x0c), ZERO, 0x17d83);
    put(mem, dst(0x1c), ZERO, 0x17d86);
    x87.fadd_st0_st(0);
    x87.fld_m32(q(mem, 8, 0x17d8b));
    x87.fmul_m32(q(mem, 4, 0x17d8e));
    put(mem, dst(0x2c), ZERO, 0x17d91);
    put(mem, dst(0x38), ZERO, 0x17d94);
    put(mem, dst(0x34), ZERO, 0x17d97);
    put(mem, dst(0x30), ZERO, 0x17d9a);
    x87.fadd_st0_st(0);
    x87.fld_m32(q(mem, 12, 0x17d9f));
    x87.fmul_m32(q(mem, 4, 0x17da2));
    x87.fadd_st0_st(0);
    let twice_xz = x87.fstp_m32();

    x87.fld_m32(q(mem, 8, 0x17dab));
    x87.fld_st(0);
    x87.fmul_st0_st1();
    x87.fadd_st0_st(0);
    let twice_yy = x87.fstp_m32();
    x87.fstp_st0();
    x87.fld_m32(q(mem, 12, 0x17dba));
    x87.fmul_m32(q(mem, 8, 0x17dbd));
    x87.fadd_st0_st(0);
    let twice_yz = x87.fstp_m32();
    x87.fld_m32(q(mem, 12, 0x17dc6));
    x87.fld_st(0);
    x87.fmul_st0_st1();
    x87.fadd_st0_st(0);
    let twice_zz = x87.fstp_m32();
    x87.fstp_st0();
    x87.fld_m32(q(mem, 0, 0x17dd5));
    x87.fmul_m32(q(mem, 4, 0x17dd7));
    x87.fadd_st0_st(0);
    let twice_wx = x87.fstp_m32();
    x87.fld_m32(q(mem, 8, 0x17de0));
    x87.fmul_m32(q(mem, 0, 0x17de3));
    x87.fadd_st0_st(0);
    let twice_wy = x87.fstp_m32();
    x87.fld_m32(q(mem, 12, 0x17deb));
    x87.fmul_m32(q(mem, 0, 0x17dee));
    x87.fadd_st0_st(0);
    x87.fld_m32(ONE);
    x87.fsub_m32(twice_yy);
    x87.fsub_m32(twice_zz);
    put(mem, dst(0), x87.fstp_m32(), 0x17e00);
    x87.fld_st(1);
    x87.fsub_st0_st(1);
    put(mem, dst(4), x87.fstp_m32(), 0x17e06);
    x87.fld_m32(twice_xz);
    x87.fchs();
    x87.fsub_m32(twice_wy);
    put(mem, dst(8), x87.fstp_m32(), 0x17e13);
    x87.fadd_st0_st(1);
    put(mem, dst(0x10), x87.fstp_m32(), 0x17e18);
    x87.fstp_st0();
    x87.fsubr_m32(ONE);
    x87.fld_m32(twice_zz);
    x87!(@stack x87; "fsubr st(0), st(1)";);
    put(mem, dst(0x14), x87.fstp_m32(), 0x17e29);
    x87.fld_m32(twice_wx);
    x87.fsub_m32(twice_yz);
    put(mem, dst(0x18), x87.fstp_m32(), 0x17e34);
    x87.fld_m32(twice_wy);
    x87.fsub_m32(twice_xz);
    put(mem, dst(0x20), x87.fstp_m32(), 0x17e3f);
    x87.fld_m32(twice_yz);
    x87.fchs();
    x87.fsub_m32(twice_wx);
    put(mem, dst(0x24), x87.fstp_m32(), 0x17e4c);
    x87.fsub_m32(twice_yy);
    put(mem, dst(0x28), x87.fstp_m32(), 0x17e53);
}

// Ngi32.dll RVA 0x1d830. The 16-aligned stack temporary is `t`.
pub fn quaternion_matrix_1d830(
    mem: &mut [u8],
    ecx: u32,
    edx: u32,
    mxcsr: &mut u32,
    x87: &mut X87Stack,
) {
    const RVA: u32 = 0x1d830;
    let mut t = [0_u32; 8];
    let mut xmm0 = movups(mem, ecx, RVA);
    x87.fld_m32(word(mem, ecx, RVA));
    let mut xmm1 = xmm0;
    x87.fadd_st0_st(0);
    xmm0 = addps(xmm0, xmm0, mxcsr);
    let mut xmm2 = xmm1;
    x87.fld_st(0);
    xmm1 = mulps(xmm1, xmm0, mxcsr);
    x87.fmul_m32(word(mem, ecx.wrapping_add(0x08), RVA));
    x87.fld_m32(ONE);
    t[..4].copy_from_slice(&xmm1);
    x87.fld_st(0);
    x87.fsub_m32(t[2]);
    xmm2 = shufps(xmm2, xmm2, 0x79);
    x87.fld_st(0);
    x87.fsub_m32(t[3]);
    xmm2 = mulps(xmm2, xmm0, mxcsr);
    put(mem, edx, x87.fstp_m32(), RVA);
    x87.fld_m32(word(mem, ecx.wrapping_add(0x0c), RVA));
    x87.fmulp_st(4);
    t[4..].copy_from_slice(&xmm2);
    x87.fld_m32(t[5]);
    x87.fadd_st0_st(4);
    put(mem, edx.wrapping_add(0x04), x87.fstp_m32(), RVA);
    x87.fld_m32(t[7]);
    x87.fsub_st0_st(3);
    let ecx = ZERO;
    put(mem, edx.wrapping_add(0x08), x87.fstp_m32(), RVA);
    put(mem, edx.wrapping_add(0x0c), ecx, RVA);
    x87.fxch(3);
    x87.fsubr_m32(t[5]);
    put(mem, edx.wrapping_add(0x10), x87.fstp_m32(), RVA);
    x87.fsub_m32(t[1]);
    x87.fsub_m32(t[3]);
    put(mem, edx.wrapping_add(0x14), x87.fstp_m32(), RVA);
    x87.fld_m32(t[4]);
    x87.fadd_m32(t[6]);
    put(mem, edx.wrapping_add(0x18), x87.fstp_m32(), RVA);
    put(mem, edx.wrapping_add(0x1c), ecx, RVA);
    x87.fadd_m32(t[7]);
    put(mem, edx.wrapping_add(0x20), x87.fstp_m32(), RVA);
    x87.fld_m32(t[6]);
    x87.fsub_m32(t[4]);
    put(mem, edx.wrapping_add(0x24), x87.fstp_m32(), RVA);
    x87.fsub_m32(t[1]);
    put(mem, edx.wrapping_add(0x28), x87.fstp_m32(), RVA);
    put(mem, edx.wrapping_add(0x2c), ecx, RVA);
    put(mem, edx.wrapping_add(0x30), ecx, RVA);
    put(mem, edx.wrapping_add(0x34), ecx, RVA);
    put(mem, edx.wrapping_add(0x38), ecx, RVA);
    let ecx = ONE;
    put(mem, edx.wrapping_add(0x3c), ecx, RVA);
}

// Ngi32.dll RVA 0x1d8f0
pub fn pack_colors_1d8f0(
    mem: &mut [u8],
    ecx: u32,
    edx: u32,
    b: u32,
    mxcsr: &mut u32,
    x87: &mut X87Stack,
) -> u32 {
    const RVA: u32 = 0x1d8f0;
    let mut xmm0 = movaps(mem, edx, RVA);
    let mut xmm1 = COLOR_SCALE;
    xmm0 = mulps(xmm0, xmm1, mxcsr);
    let eax = b;
    xmm1 = mulps(xmm1, movaps(mem, eax, RVA), mxcsr);
    x87.cvtps2pi(0, xmm0, mxcsr);
    x87.cvtps2pi(2, xmm1, mxcsr);
    xmm0 = shufps(xmm0, xmm0, 0x4e);
    xmm1 = shufps(xmm1, xmm1, 0x4e);
    x87.cvtps2pi(1, xmm0, mxcsr);
    x87.cvtps2pi(3, xmm1, mxcsr);
    x87.packssdw(0, 1);
    x87.pshufw(0, 0, 0xc6);
    x87.packssdw(2, 3);
    x87.pshufw(2, 2, 0xc6);
    x87.packuswb(0, 2);
    let value = x87.movq_from(0);
    bytes_mut(mem, ecx, 8, RVA).copy_from_slice(&value.to_le_bytes());
    x87.emms();
    eax
}

// Ngi32.dll RVA 0x1dbf0
pub fn scaled_local_1dbf0(mem: &mut [u8], ecx: u32, edx: u32, mxcsr: &mut u32) {
    if ecx & 15 == 0 {
        return scaled_local_1dc70(mem, ecx, edx, mxcsr);
    }
    const RVA: u32 = 0x1dbf0;
    let mut xmm5 = movups(mem, ecx, RVA);
    let mut xmm6 = movups(mem, ecx.wrapping_add(0x10), RVA);
    let mut xmm3 = xmm5;
    let mut xmm7 = movups(mem, ecx.wrapping_add(0x20), RVA);
    xmm3 = unpckhps(xmm3, xmm6);
    let mut xmm0 = movss(mem, edx.wrapping_add(0x08), RVA);
    let mut xmm4 = xmm7;
    xmm0 = movhps(xmm0, mem, edx, RVA);
    xmm4 = shufps(xmm4, xmm3, 0xef);
    xmm0 = subps(xmm0, xmm4, mxcsr);
    let mut xmm1 = xmm0;
    xmm0 = shufps(xmm0, xmm0, 0xaa);
    xmm0 = mulps(xmm0, xmm5, mxcsr);
    let mut xmm2 = xmm1;
    xmm5 = mulps(xmm5, xmm5, mxcsr);
    xmm1 = shufps(xmm1, xmm1, 0xff);
    xmm1 = mulps(xmm1, xmm6, mxcsr);
    xmm6 = mulps(xmm6, xmm6, mxcsr);
    xmm2 = shufps(xmm2, xmm2, 0x00);
    xmm2 = mulps(xmm2, xmm7, mxcsr);
    xmm5 = addps(xmm5, xmm6, mxcsr);
    xmm7 = mulps(xmm7, xmm7, mxcsr);
    xmm0 = addps(xmm0, xmm1, mxcsr);
    xmm5 = addps(xmm5, xmm7, mxcsr);
    xmm4 = rcpps(xmm5, mxcsr);
    xmm0 = addps(xmm0, xmm2, mxcsr);
    xmm3 = xmm4;
    xmm4 = mulps(xmm4, xmm4, mxcsr);
    xmm3 = addps(xmm3, xmm3, mxcsr);
    xmm4 = mulps(xmm4, xmm5, mxcsr);
    xmm3 = subps(xmm3, xmm4, mxcsr);
    xmm0 = mulps(xmm0, xmm3, mxcsr);
    movlps_store(mem, edx, xmm0, RVA);
    xmm0 = unpckhps(xmm0, xmm0);
    movss_store(mem, edx.wrapping_add(0x08), xmm0, RVA);
}

// Ngi32.dll RVA 0x1dc70
pub fn scaled_local_1dc70(mem: &mut [u8], ecx: u32, edx: u32, mxcsr: &mut u32) {
    const RVA: u32 = 0x1dc70;
    let mut xmm5 = movaps(mem, ecx, RVA);
    let mut xmm6 = movaps(mem, ecx.wrapping_add(0x10), RVA);
    let mut xmm3 = xmm5;
    let mut xmm7 = movaps(mem, ecx.wrapping_add(0x20), RVA);
    xmm3 = unpckhps(xmm3, xmm6);
    let mut xmm0 = movss(mem, edx.wrapping_add(0x08), RVA);
    let mut xmm4 = xmm7;
    xmm0 = movhps(xmm0, mem, edx, RVA);
    xmm4 = shufps(xmm4, xmm3, 0xef);
    xmm0 = subps(xmm0, xmm4, mxcsr);
    let mut xmm1 = xmm0;
    xmm0 = shufps(xmm0, xmm0, 0xaa);
    xmm0 = mulps(xmm0, xmm5, mxcsr);
    let mut xmm2 = xmm1;
    xmm5 = mulps(xmm5, xmm5, mxcsr);
    xmm1 = shufps(xmm1, xmm1, 0xff);
    xmm1 = mulps(xmm1, xmm6, mxcsr);
    xmm6 = mulps(xmm6, xmm6, mxcsr);
    xmm2 = shufps(xmm2, xmm2, 0x00);
    xmm2 = mulps(xmm2, xmm7, mxcsr);
    xmm5 = addps(xmm5, xmm6, mxcsr);
    xmm7 = mulps(xmm7, xmm7, mxcsr);
    xmm0 = addps(xmm0, xmm1, mxcsr);
    xmm5 = addps(xmm5, xmm7, mxcsr);
    xmm4 = rcpps(xmm5, mxcsr);
    xmm0 = addps(xmm0, xmm2, mxcsr);
    xmm3 = xmm4;
    xmm4 = mulps(xmm4, xmm4, mxcsr);
    xmm3 = addps(xmm3, xmm3, mxcsr);
    xmm4 = mulps(xmm4, xmm5, mxcsr);
    xmm3 = subps(xmm3, xmm4, mxcsr);
    xmm0 = mulps(xmm0, xmm3, mxcsr);
    movlps_store(mem, edx, xmm0, RVA);
    xmm0 = unpckhps(xmm0, xmm0);
    movss_store(mem, edx.wrapping_add(0x08), xmm0, RVA);
}

// Ngi32.dll RVA 0x1df50. `cell` is the word at Ngi32.dll .data 0x3722c.
pub fn normalize_length_1df50(
    mem: &mut [u8],
    ecx: u32,
    cell: &mut u32,
    mxcsr: &mut u32,
    x87: &mut X87Stack,
) {
    const RVA: u32 = 0x1df50;
    let mut xmm0 = movss(mem, ecx.wrapping_add(0x08), RVA);
    xmm0 = movhps(xmm0, mem, ecx, RVA);
    let mut xmm7 = xmm0;
    xmm0 = mulps(xmm0, xmm0, mxcsr);
    let mut xmm3 = xmm0;
    xmm0 = shufps(xmm0, xmm0, 0x56);
    xmm0 = addss(xmm0, xmm3, mxcsr);
    xmm3 = shufps(xmm3, xmm3, 0x57);
    xmm3 = addss(xmm3, xmm0, mxcsr);
    xmm3 = maxss(xmm3, movss_load(LENGTH_FLOOR), mxcsr);
    // Lanes 1..3 of the caller's XMM1 are discarded by the SHUFPS.
    let mut xmm1 = rsqrtss([0; 4], xmm3, mxcsr);
    xmm1 = shufps(xmm1, xmm1, 0x00);
    xmm7 = mulps(xmm7, xmm1, mxcsr);
    movhps_store(mem, ecx, xmm7, RVA);
    xmm3 = mulss(xmm3, xmm1, mxcsr);
    movss_store(mem, ecx.wrapping_add(0x08), xmm7, RVA);
    *cell = xmm3[0];
    x87.fld_m32(*cell);
}

// Ngi32.dll RVA 0x1dff0
pub fn matrix_differs_1dff0(mem: &mut [u8], ecx: u32, edx: u32, mxcsr: &mut u32) -> u32 {
    const RVA: u32 = 0x1dff0;
    // Original bug: the aligned entry is taken only when both pointers are
    // null, and its first MOVAPS then faults on address 0.
    if ecx | edx == 0 {
        panic!("Ngi32.dll RVA 0x1e040: null matrix");
    }
    let xmm0 = movups(mem, edx, RVA);
    let mut xmm1 = movups(mem, ecx, RVA);
    xmm1 = cmpneqps(xmm1, xmm0, mxcsr);
    let eax = movmskps(xmm1);
    if eax != 0 {
        return eax;
    }
    let xmm2 = movups(mem, edx.wrapping_add(0x10), RVA);
    let mut xmm3 = movups(mem, ecx.wrapping_add(0x10), RVA);
    xmm3 = cmpneqps(xmm3, xmm2, mxcsr);
    let eax = movmskps(xmm3);
    if eax != 0 {
        return eax;
    }
    let xmm0 = movups(mem, edx.wrapping_add(0x20), RVA);
    let mut xmm1 = movups(mem, ecx.wrapping_add(0x20), RVA);
    xmm1 = cmpneqps(xmm1, xmm0, mxcsr);
    let eax = movmskps(xmm1);
    if eax != 0 {
        return eax;
    }
    let xmm2 = movups(mem, edx.wrapping_add(0x30), RVA);
    let mut xmm3 = movups(mem, ecx.wrapping_add(0x30), RVA);
    xmm3 = cmpneqps(xmm3, xmm2, mxcsr);
    movmskps(xmm3)
}

// The copy instructions operate on either a contiguous buffer or the Ngi32
// address space, which can contain a read-only mapped resource view.
pub(super) trait CopyMemory {
    fn read<const N: usize>(&self, address: u32, rva: u32) -> [u8; N];
    fn write<const N: usize>(&mut self, address: u32, value: [u8; N], rva: u32);
}

impl CopyMemory for [u8] {
    fn read<const N: usize>(&self, address: u32, rva: u32) -> [u8; N] {
        bytes(self, address, N, rva).try_into().unwrap()
    }

    fn write<const N: usize>(&mut self, address: u32, value: [u8; N], rva: u32) {
        bytes_mut(self, address, N, rva).copy_from_slice(&value);
    }
}

impl CopyMemory for super::driver::Heap {
    fn read<const N: usize>(&self, address: u32, rva: u32) -> [u8; N] {
        self.bytes(address, rva)
            .get(..N)
            .expect("Ngi32 copy: read crosses block boundary")
            .try_into()
            .unwrap()
    }

    fn write<const N: usize>(&mut self, address: u32, value: [u8; N], rva: u32) {
        self.bytes_mut(address, rva)
            .get_mut(..N)
            .expect("Ngi32 copy: write crosses block boundary")
            .copy_from_slice(&value);
    }
}

// Ngi32.dll RVA 0x26070, __stdcall. MOVSD reads each DWORD before its store.
pub(super) fn copy_offset_26070<M: CopyMemory + ?Sized>(
    mem: &mut M,
    dst: u32,
    offset: u32,
    src: u32,
    count: u32,
) -> u32 {
    const RVA: u32 = 0x26070;
    let mut esi = src;
    let mut edi = dst.wrapping_add(offset);
    let mut edx = count;
    let mut eax = offset;
    while edi & 3 != 0 {
        eax = (eax & !0xff) | u32::from(mem.read::<1>(esi, RVA)[0]);
        esi = esi.wrapping_add(1);
        mem.write(edi, [eax as u8], RVA);
        edi = edi.wrapping_add(1);
        edx = edx.wrapping_sub(1);
        if edx == 0 {
            return eax;
        }
    }
    if edx >= 4 {
        let mut ecx = edx >> 2;
        edx &= 3;
        while ecx != 0 {
            let value = mem.read::<4>(esi, RVA);
            mem.write(edi, value, RVA);
            esi = esi.wrapping_add(4);
            edi = edi.wrapping_add(4);
            ecx -= 1;
        }
    }
    while edx != 0 {
        eax = (eax & !0xff) | u32::from(mem.read::<1>(esi, RVA)[0]);
        esi = esi.wrapping_add(1);
        mem.write(edi, [eax as u8], RVA);
        edi = edi.wrapping_add(1);
        edx -= 1;
    }
    eax
}

// Ngi32.dll RVA 0x1e5d0, __stdcall. Original bug: `count == 0` with an
// unaligned destination wraps EDX and copies until it faults; here the
// copy runs into the end of `mem` and panics. MOVQ leaves MMX state
// without EMMS.
pub fn copy_offset_1e5d0(
    mem: &mut [u8],
    dst: u32,
    offset: u32,
    src: u32,
    count: u32,
    x87: &mut X87Stack,
) -> u32 {
    copy_offset_1e5d0_memory(mem, dst, offset, src, count, x87)
}

pub(super) fn copy_offset_1e5d0_memory<M: CopyMemory + ?Sized>(
    mem: &mut M,
    dst: u32,
    offset: u32,
    src: u32,
    count: u32,
    x87: &mut X87Stack,
) -> u32 {
    const RVA: u32 = 0x1e5d0;
    let mut esi = src;
    let mut edi = dst;
    let mut edx = count;
    let eax = offset;
    edi = edi.wrapping_add(eax);
    let mut eax = 0_u32;
    while edi & 7 != 0 {
        eax = (eax & !0xff) | u32::from(mem.read::<1>(esi, RVA)[0]);
        esi = esi.wrapping_add(1);
        mem.write(edi, [eax as u8], RVA);
        edi = edi.wrapping_add(1);
        edx = edx.wrapping_sub(1);
        if edx == 0 {
            return eax;
        }
    }
    if edx >= 8 {
        let mut ecx = edx;
        edx &= 7;
        ecx &= 0xffff_fff8;
        loop {
            let qword = u64::from_le_bytes(mem.read::<8>(esi, RVA));
            x87.movq_to(0, qword);
            esi = esi.wrapping_add(8);
            ecx = ecx.wrapping_sub(8);
            let value = x87.movq_from(0);
            mem.write(edi, value.to_le_bytes(), RVA);
            edi = edi.wrapping_add(8);
            if ecx == 0 {
                break;
            }
        }
    }
    if edx == 0 {
        return eax;
    }
    loop {
        eax = (eax & !0xff) | u32::from(mem.read::<1>(esi, RVA)[0]);
        esi = esi.wrapping_add(1);
        mem.write(edi, [eax as u8], RVA);
        edi = edi.wrapping_add(1);
        edx = edx.wrapping_sub(1);
        if edx == 0 {
            return eax;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EMPTY: X87Stack = X87Stack {
        status: 0,
        tags: 0xffff,
        st: [[0; 10]; 8],
    };

    fn put_floats(mem: &mut [u8], addr: u32, values: &[f32]) {
        for (i, value) in values.iter().enumerate() {
            put(mem, addr + 4 * i as u32, value.to_bits(), 0);
        }
    }

    fn floats<const N: usize>(mem: &[u8], addr: u32) -> [f32; N] {
        std::array::from_fn(|i| f32::from_bits(word(mem, addr + 4 * i as u32, 0)))
    }

    const B: [f32; 12] = [
        1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0,
    ];

    #[test]
    fn matrix_product_identity_both_paths() {
        let a = [1.0, 0.0, 0.0, 0.5, 0.0, 1.0, 0.0, 0.25, 0.0, 0.0, 1.0, 2.0];
        for (dst, left, right) in [(0, 64, 128), (4, 64, 128), (0, 68, 128), (0, 64, 132)] {
            let mut mem = [0xcc_u8; 256];
            put_floats(&mut mem, left, &a);
            put_floats(&mut mem, right, &B);
            let mut csr = 0x1f80;
            let mut x87 = EMPTY;
            let eax = matrix_product_1c540(&mut mem, dst, left, right, &mut csr, &mut x87);
            assert_eq!(eax, 0);
            assert_eq!(x87.tags, 0xffff);
            assert_eq!(csr, 0x1f80);
            let out: [f32; 16] = floats(&mem, dst);
            assert_eq!(
                out,
                [
                    1.0, 2.0, 3.0, 4.5, 5.0, 6.0, 7.0, 8.25, 9.0, 10.0, 11.0, 14.0, 0.0, 0.0, 0.0,
                    1.0
                ]
            );
        }
    }

    #[test]
    fn matrix_product_store_feeds_later_loads() {
        // EDX = ECX - 16: row 0 lands on A's row 1, row 1 on A's row 2.
        // Their x, y are already loaded; z and t are read back after the store.
        let mut mem = [0_u8; 192];
        put_floats(
            &mut mem,
            0,
            &[1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 7.0, 7.0, 0.0, 0.0, 7.0, 7.0],
        );
        put_floats(&mut mem, 128, &B);
        let mut csr = 0x1f80;
        let mut x87 = EMPTY;
        matrix_product_1c540(&mut mem, 16, 0, 128, &mut csr, &mut x87);
        assert_eq!(
            floats::<16>(&mem, 16),
            [
                1.0, 2.0, 3.0, 5.0, 27.0, 30.0, 33.0, 41.0, 297.0, 330.0, 363.0, 437.0, 0.0, 0.0,
                0.0, 1.0
            ]
        );
        assert_eq!(x87.tags, 0xffff);
    }

    #[test]
    #[should_panic(expected = "RVA 0x1c620: unaligned")]
    fn matrix_product_aligned_entry_faults() {
        let mut mem = [0_u8; 256];
        let mut x87 = EMPTY;
        matrix_product_1c620(&mut mem, 4, 64, 128, &mut 0x1f80, &mut x87);
    }

    #[test]
    fn rotate_identity_and_scale() {
        let mut mem = [0_u8; 128];
        put_floats(
            &mut mem,
            0,
            &[1.0, 0.0, 0.0, 9.0, 0.0, 1.0, 0.0, 9.0, 0.0, 0.0, 1.0, 9.0],
        );
        put_floats(&mut mem, 68, &[3.0, -4.0, 5.0, 77.0]);
        put_floats(&mut mem, 100, &[2.0, 0.5, -1.0]);
        let mut csr = 0x1f80;
        rotate_1ca00(&mut mem, 0, 68, &mut csr);
        assert_eq!(floats::<4>(&mem, 68), [3.0, -4.0, 5.0, 77.0]);
        rotate_scale_1cad0(&mut mem, 0, 100, 68, &mut csr);
        assert_eq!(floats::<4>(&mem, 68), [6.0, -2.0, -5.0, 77.0]);
        assert_eq!(csr, 0x1f80);
    }

    #[test]
    fn local_point_and_array() {
        let mut mem = [0_u8; 256];
        put_floats(
            &mut mem,
            0,
            &[1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 2.0, 0.0, 0.0, 1.0, 3.0],
        );
        put_floats(&mut mem, 48, &[2.0, 2.0, 2.0]);
        put_floats(&mut mem, 64, &[5.0, 5.0, 5.0, 6.0, 7.0, 8.0]);
        let mut csr = 0x1f80;
        let eax = local_array_1cd70(&mut mem, 128, 0, 48, 64, 12, 2, &mut csr);
        assert_eq!(eax, 0);
        assert_eq!(floats::<6>(&mem, 128), [8.0, 6.0, 4.0, 10.0, 10.0, 10.0]);
        local_point_1cf50(&mut mem, 0, 48, 64, &mut csr);
        assert_eq!(floats::<3>(&mem, 64), [8.0, 6.0, 4.0]);
        // Count 0 touches nothing.
        let before = mem;
        assert_eq!(
            local_array_1cd70(&mut mem, 128, 0, 48, 64, 12, 0, &mut csr),
            0
        );
        assert_eq!(
            transform_array_1d280(&mut mem, 128, 0, 64, 12, 0, &mut csr),
            0
        );
        assert_eq!(mem, before);
    }

    #[test]
    fn transform_array_rows() {
        let mut mem = [0_u8; 256];
        put_floats(
            &mut mem,
            0,
            &[1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 2.0, 0.0, 0.0, 1.0, 3.0],
        );
        put_floats(&mut mem, 64, &[5.0, 6.0, 7.0, 0.0, 1.0, 1.0, 1.0]);
        let mut csr = 0x1f80;
        let eax = transform_array_1d280(&mut mem, 128, 0, 64, 16, 2, &mut csr);
        assert_eq!(eax, 0);
        assert_eq!(floats::<3>(&mem, 128), [6.0, 8.0, 10.0]);
        assert_eq!(floats::<3>(&mem, 144), [2.0, 3.0, 4.0]);
    }

    #[test]
    fn normalize_vectors() {
        let mut mem = [0_u8; 32];
        put_floats(&mut mem, 0, &[3.0, 4.0, 0.0, 1.0]);
        let mut csr = 0x1f80;
        normalize_1d6f0(&mut mem, 0, &mut csr);
        let [x, y, z, w] = floats::<4>(&mem, 0);
        assert!((x - 0.6).abs() < 1e-6 && (y - 0.8).abs() < 1e-6 && z == 0.0 && w == 1.0);
        put_floats(&mut mem, 16, &[0.0, 0.0, 2.0]);
        let mut cell = 0;
        let mut x87 = EMPTY;
        normalize_length_1df50(&mut mem, 16, &mut cell, &mut csr, &mut x87);
        assert!((f32::from_bits(cell) - 2.0).abs() < 2.0 / 2048.0);
        assert!((floats::<3>(&mem, 16)[2] - 1.0).abs() < 1.0 / 2048.0);
        // FLD from an empty stack: TOP = 7, physical R7 valid.
        assert_eq!(x87.tags >> 14, 0);
        assert_eq!(x87.status & 0x3800, 7 << 11);
        assert_eq!(crate::fst32(x87.st[0]).to_bits(), cell);
    }

    #[test]
    fn quaternion_identity() {
        let mut mem = [0xcc_u8; 128];
        put_floats(&mut mem, 0, &[1.0, 0.0, 0.0, 0.0]);
        let mut csr = 0x1f80;
        let mut x87 = EMPTY;
        quaternion_matrix_1d830(&mut mem, 0, 64, &mut csr, &mut x87);
        let mut identity = [0.0; 16];
        for i in 0..4 {
            identity[i * 5] = 1.0;
        }
        assert_eq!(floats::<16>(&mem, 64), identity);
        assert_eq!(x87.tags, 0xffff);
        assert_eq!(x87.status & 0x3800, 0);
    }

    #[test]
    fn quaternion_half_turn() {
        // Half turn about z: w = 0, z = 1.
        let mut mem = [0_u8; 128];
        put_floats(&mut mem, 0, &[0.0, 0.0, 0.0, 1.0]);
        let mut csr = 0x1f80;
        let mut x87 = EMPTY;
        quaternion_matrix_1d830(&mut mem, 0, 64, &mut csr, &mut x87);
        let out = floats::<16>(&mem, 64);
        assert_eq!(
            out,
            [-1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]
        );
    }

    #[test]
    fn pack_colors_bgra() {
        let mut mem = [0_u8; 64];
        put_floats(&mut mem, 16, &[1.0, 0.5, 0.0, 0.25]);
        put_floats(&mut mem, 32, &[0.0, 0.0, 1.0, 1.0]);
        let mut csr = 0x1f80;
        let mut x87 = EMPTY;
        assert_eq!(
            pack_colors_1d8f0(&mut mem, 4, 16, 32, &mut csr, &mut x87),
            32
        );
        assert_eq!(&mem[4..12], &[0, 128, 255, 64, 255, 0, 0, 255]);
        assert_eq!(x87.tags, 0xffff);
        // 63.75 is inexact after CVTPS2PI.
        assert_eq!(csr, 0x1fa0);
    }

    #[test]
    fn scaled_local_paths_agree() {
        let m = [2.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 2.0, 0.0, 0.0, 0.5, 3.0];
        let mut outs = Vec::new();
        for ecx in [0, 4] {
            let mut mem = [0_u8; 96];
            put_floats(&mut mem, ecx, &m);
            put_floats(&mut mem, 64, &[3.0, 4.0, 5.0]);
            let mut csr = 0x1f80;
            scaled_local_1dbf0(&mut mem, ecx, 64, &mut csr);
            outs.push(floats::<3>(&mem, 64).map(f32::to_bits));
        }
        assert_eq!(outs[0], outs[1]);
        let [x, y, z] = outs[0].map(f32::from_bits);
        // (p - t) * col / |col|^2 per column.
        assert!((x - 1.0).abs() < 1e-5 && (y - 2.0).abs() < 1e-5 && (z - 4.0).abs() < 1e-5);
    }

    #[test]
    #[should_panic(expected = "RVA 0x1dc70: unaligned")]
    fn scaled_local_aligned_entry_faults() {
        let mut mem = [0_u8; 96];
        scaled_local_1dc70(&mut mem, 4, 64, &mut 0x1f80);
    }

    #[test]
    fn matrix_differs_rows() {
        let mut mem = [0_u8; 192];
        for i in 0..16 {
            put(&mut mem, 4 * i, (i as f32).to_bits(), 0);
            put(&mut mem, 68 + 4 * i, (i as f32).to_bits(), 0);
        }
        let mut csr = 0x1f80;
        assert_eq!(matrix_differs_1dff0(&mut mem, 0, 68, &mut csr), 0);
        // -0 equals +0 (word 0 holds +0).
        put(&mut mem, 68, 0x8000_0000, 0);
        assert_eq!(matrix_differs_1dff0(&mut mem, 0, 68, &mut csr), 0);
        for (row, lane) in [(0, 3), (1, 0), (2, 1), (3, 2)] {
            let addr = 68 + 16 * row + 4 * lane;
            let old = word(&mem, addr, 0);
            put(&mut mem, addr, 0x4180_0001, 0);
            assert_eq!(matrix_differs_1dff0(&mut mem, 0, 68, &mut csr), 1 << lane);
            put(&mut mem, addr, old, 0);
        }
        // The same NaN never compares equal.
        put(&mut mem, 8, 0x7fc0_1234, 0);
        put(&mut mem, 76, 0x7fc0_1234, 0);
        assert_eq!(matrix_differs_1dff0(&mut mem, 0, 68, &mut csr), 0b0100);
        assert_eq!(csr, 0x1f80);
    }

    #[test]
    #[should_panic(expected = "Ngi32.dll RVA 0x1e040: null matrix")]
    fn matrix_differs_null_faults() {
        let mut mem = [0_u8; 128];
        matrix_differs_1dff0(&mut mem, 0, 0, &mut 0x1f80);
    }

    #[test]
    fn copy_head_body_tail() {
        let mut mem = [0_u8; 128];
        for i in 0..32 {
            mem[64 + i] = 0x80 + i as u8;
        }
        let mut x87 = EMPTY;
        let eax = copy_offset_1e5d0(&mut mem, 1, 2, 64, 20, &mut x87);
        assert_eq!(mem[3..23], mem[64..84]);
        assert_eq!((mem[2], mem[23]), (0, 0));
        // Last tail byte in AL; the upper bytes stay zero.
        assert_eq!(eax, 0x80 + 19);
        // MOVQ without EMMS: TOP = 0, all tags valid, R0 = last qword.
        assert_eq!(x87.status & 0x3800, 0);
        assert_eq!(x87.st[0][..8], mem[64 + 5..64 + 13]);
        assert_eq!(x87.st[0][8..], [0xff, 0xff]);
        assert_ne!(x87.tags & 3, 3);
    }

    #[test]
    fn copy_without_body() {
        let mut mem = [0_u8; 64];
        mem[40..43].copy_from_slice(&[7, 8, 9]);
        let mut x87 = EMPTY;
        // Aligned destination, short count: tail only, no MMX.
        assert_eq!(copy_offset_1e5d0(&mut mem, 8, 0, 40, 3, &mut x87), 9);
        assert_eq!(&mem[8..11], &[7, 8, 9]);
        assert_eq!(x87, EMPTY);
        // Aligned destination, count 0: nothing.
        assert_eq!(copy_offset_1e5d0(&mut mem, 16, 0, 40, 0, &mut x87), 0);
        assert_eq!(mem[16], 0);
        // Head ends the copy exactly.
        assert_eq!(copy_offset_1e5d0(&mut mem, 0, 21, 40, 3, &mut x87), 9);
        assert_eq!(&mem[21..24], &[7, 8, 9]);
        assert_eq!(x87, EMPTY);
    }

    #[test]
    #[should_panic(expected = "Ngi32.dll RVA 0x26070: read outside memory")]
    fn scalar_copy_zero_unaligned_runs_away() {
        let mut mem = [0_u8; 64];
        copy_offset_26070(&mut mem[..], 1, 0, 32, 0);
    }

    #[test]
    #[should_panic(expected = "Ngi32.dll RVA 0x1e5d0: read outside memory")]
    fn copy_zero_unaligned_runs_away() {
        let mut mem = [0_u8; 64];
        let mut x87 = EMPTY;
        copy_offset_1e5d0(&mut mem, 1, 0, 32, 0, &mut x87);
    }
}
