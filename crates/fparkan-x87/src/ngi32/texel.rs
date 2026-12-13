//! Ngi32.dll texel converters reached through the texture-format table.
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//! The table at .data 0x34478 holds nine 0x44-byte entries; word +0x1c of
//! an entry is a palette converter (fastcall, ECX = PALETTEENTRY as a dword,
//! result in EAX) and word +0x20 a row converter (fastcall, ECX = destination
//! texels, EDX = A8R8G8B8 source pixels, stack: source length in bytes and a
//! signed repeat count, `RET 8`).
//!
//! The row destination is a slice of 16-bit texels and the source a slice of
//! pixels, indexed with the original 32-bit counters. An index outside either
//! slice is a write or read outside the original buffers and panics with the
//! RVA of the reading or writing instruction.

fn source(src: &[u32], index: u32, rva: u32) -> u32 {
    *src.get(index as usize)
        .unwrap_or_else(|| panic!("Ngi32.dll RVA {rva:#x}: source read at pixel {index}"))
}

// MOV word ptr [EDI + ECX*2], BX / STOSW.
fn store(dst: &mut [u16], index: u32, texel: u16, rva: u32) {
    *dst.get_mut(index as usize)
        .unwrap_or_else(|| panic!("Ngi32.dll RVA {rva:#x}: texel write at {index}")) = texel;
}

// Ngi32.dll RVA 0x5900, format entry 4 (A4R4G4B4) +0x1c
pub fn pal_4444_5900(c: u32) -> u32 {
    let mut eax = (c >> 4) & 0xf_0000;
    eax |= c & 0xf000_ffff;
    eax >>= 8;
    eax |= c & 0xf000;
    eax >>= 8;
    eax | ((c & 0xf0) << 4)
}

// Ngi32.dll RVA 0x5930, format entry 4 (A4R4G4B4) +0x20
pub fn rows_4444_5930(dst: &mut [u16], src: &[u32], bytes: u32, repeat: i32) {
    // The faulting instructions: the source read and the store of the
    // repeat-0 loop, the source read, REP STOSD and REP STOSW of the other.
    const READ0: u32 = 0x5956;
    const STORE0: u32 = 0x5986;
    const READ: u32 = 0x59b2;
    const STOSD: u32 = 0x5a01;
    const STOSW: u32 = 0x5a05;
    if repeat == 0 {
        let n = bytes >> 2;
        let mut i = 0u32;
        while i < n {
            let s = source(src, i, READ0);
            let texel =
                ((s >> 16) & 0xf000) | ((s >> 12) & 0xf00) | ((s >> 8) & 0xf0) | ((s >> 4) & 0xf);
            store(dst, i, texel as u16, STORE0);
            i += 1;
        }
    } else {
        let n = bytes >> 2;
        let mut out = 0u32;
        let mut i = 0u32;
        while i < n {
            let s = source(src, i, READ);
            let mut eax = (s >> 4) & 0xf00_0000;
            eax |= s & 0xf0_0000;
            eax >>= 4;
            eax |= s & 0xf000;
            eax >>= 4;
            eax |= s & 0xf0;
            eax >>= 4;
            if repeat >= 0 {
                let mut edi = out;
                let k = (repeat as u32).wrapping_add(1);
                // REP STOSD of (ax << 16 | ax), k >> 1 times.
                for _ in 0..k >> 1 {
                    store(dst, edi, eax as u16, STOSD);
                    store(dst, edi.wrapping_add(1), eax as u16, STOSD);
                    edi = edi.wrapping_add(2);
                }
                // ADC ECX, ECX takes the bit SHR shifted out: REP STOSW k & 1 times.
                for _ in 0..k & 1 {
                    store(dst, edi, eax as u16, STOSW);
                }
                out = out.wrapping_add(k);
            }
            i += 1;
        }
    }
}

// Ngi32.dll RVA 0x5a40, format entry 3 (A1R5G5B5) +0x1c
pub fn pal_1555_5a40(c: u32) -> u32 {
    let mut eax = (c >> 3) & 0x1f_0000;
    eax |= c & 0x8000_ffff;
    eax >>= 10;
    eax |= c & 0xf800;
    eax >>= 6;
    eax | ((c & 0xf8) << 7)
}

// Ngi32.dll RVA 0x5a70, format entry 3 (A1R5G5B5) +0x20
pub fn rows_1555_5a70(dst: &mut [u16], src: &[u32], bytes: u32, repeat: i32) {
    // The faulting instructions: the source read and the store of the
    // repeat-0 loop, the source read, REP STOSD and REP STOSW of the other.
    const READ0: u32 = 0x5a96;
    const STORE0: u32 = 0x5ac5;
    const READ: u32 = 0x5af1;
    const STOSD: u32 = 0x5b40;
    const STOSW: u32 = 0x5b44;
    if repeat == 0 {
        let n = bytes >> 2;
        let mut i = 0u32;
        while i < n {
            let s = source(src, i, READ0);
            let texel =
                ((s >> 9) & 0x7c00) | ((s >> 6) & 0x3e0) | ((s >> 3) & 0x1f) | ((s >> 16) & 0x8000);
            store(dst, i, texel as u16, STORE0);
            i += 1;
        }
    } else {
        let n = bytes >> 2;
        let mut out = 0u32;
        let mut i = 0u32;
        while i < n {
            let s = source(src, i, READ);
            let mut eax = (s >> 7) & 0x100_0000;
            eax |= s & 0xf8_0000;
            eax >>= 3;
            eax |= s & 0xf800;
            eax >>= 3;
            eax |= s & 0xf8;
            eax >>= 3;
            if repeat >= 0 {
                let mut edi = out;
                let k = (repeat as u32).wrapping_add(1);
                // REP STOSD of (ax << 16 | ax), k >> 1 times.
                for _ in 0..k >> 1 {
                    store(dst, edi, eax as u16, STOSD);
                    store(dst, edi.wrapping_add(1), eax as u16, STOSD);
                    edi = edi.wrapping_add(2);
                }
                // ADC ECX, ECX takes the bit SHR shifted out: REP STOSW k & 1 times.
                for _ in 0..k & 1 {
                    store(dst, edi, eax as u16, STOSW);
                }
                out = out.wrapping_add(k);
            }
            i += 1;
        }
    }
}

// Ngi32.dll RVA 0x5b70, format entry 1 (X1R5G5B5) +0x1c
pub fn pal_555_5b70(c: u32) -> u32 {
    let mut eax = (c >> 13) & 0x7c0;
    eax |= c & 0xf800;
    eax >>= 6;
    eax | ((c & 0xf8) << 7)
}

// Ngi32.dll RVA 0x5ba0, format entry 1 (X1R5G5B5) +0x20
pub fn rows_555_5ba0(dst: &mut [u16], src: &[u32], bytes: u32, repeat: i32) {
    // The faulting instructions: the source read and the store of the
    // repeat-0 loop, the source read, REP STOSD and REP STOSW of the other.
    const READ0: u32 = 0x5bc6;
    const STORE0: u32 = 0x5be9;
    const READ: u32 = 0x5c15;
    const STOSD: u32 = 0x5c57;
    const STOSW: u32 = 0x5c5b;
    if repeat == 0 {
        let n = bytes >> 2;
        let mut i = 0u32;
        while i < n {
            let s = source(src, i, READ0);
            let texel = ((s >> 9) & 0x7c00) | ((s >> 6) & 0x3e0) | ((s >> 3) & 0x1f);
            store(dst, i, texel as u16, STORE0);
            i += 1;
        }
    } else {
        let n = bytes >> 2;
        let mut out = 0u32;
        let mut i = 0u32;
        while i < n {
            let s = source(src, i, READ);
            let mut eax = (s >> 3) & 0x1f_0000;
            eax |= s & 0xf800;
            eax >>= 3;
            eax |= s & 0xf8;
            eax >>= 3;
            if repeat >= 0 {
                let mut edi = out;
                let k = (repeat as u32).wrapping_add(1);
                // REP STOSD of (ax << 16 | ax), k >> 1 times.
                for _ in 0..k >> 1 {
                    store(dst, edi, eax as u16, STOSD);
                    store(dst, edi.wrapping_add(1), eax as u16, STOSD);
                    edi = edi.wrapping_add(2);
                }
                // ADC ECX, ECX takes the bit SHR shifted out: REP STOSW k & 1 times.
                for _ in 0..k & 1 {
                    store(dst, edi, eax as u16, STOSW);
                }
                out = out.wrapping_add(k);
            }
            i += 1;
        }
    }
}

// Ngi32.dll RVA 0x5c90, format entry 2 (R5G6B5) +0x1c
pub fn pal_565_5c90(c: u32) -> u32 {
    let mut eax = (c >> 14) & 0x3e0;
    eax |= c & 0xfc00;
    eax >>= 5;
    eax | ((c & 0xf8) << 8)
}

// Ngi32.dll RVA 0x5cc0, format entry 2 (R5G6B5) +0x20
pub fn rows_565_5cc0(dst: &mut [u16], src: &[u32], bytes: u32, repeat: i32) {
    // The faulting instructions: the source read and the store of the
    // repeat-0 loop, the source read, REP STOSD and REP STOSW of the other.
    const READ0: u32 = 0x5ce6;
    const STORE0: u32 = 0x5d09;
    const READ: u32 = 0x5d35;
    const STOSD: u32 = 0x5d77;
    const STOSW: u32 = 0x5d7b;
    if repeat == 0 {
        let n = bytes >> 2;
        let mut i = 0u32;
        while i < n {
            let s = source(src, i, READ0);
            let texel = ((s >> 8) & 0xf800) | ((s >> 5) & 0x7e0) | ((s >> 3) & 0x1f);
            store(dst, i, texel as u16, STORE0);
            i += 1;
        }
    } else {
        let n = bytes >> 2;
        let mut out = 0u32;
        let mut i = 0u32;
        while i < n {
            let s = source(src, i, READ);
            let mut eax = (s >> 3) & 0x1f_0000;
            eax |= s & 0xfc00;
            eax >>= 2;
            eax |= s & 0xf8;
            eax >>= 3;
            if repeat >= 0 {
                let mut edi = out;
                let k = (repeat as u32).wrapping_add(1);
                // REP STOSD of (ax << 16 | ax), k >> 1 times.
                for _ in 0..k >> 1 {
                    store(dst, edi, eax as u16, STOSD);
                    store(dst, edi.wrapping_add(1), eax as u16, STOSD);
                    edi = edi.wrapping_add(2);
                }
                // ADC ECX, ECX takes the bit SHR shifted out: REP STOSW k & 1 times.
                for _ in 0..k & 1 {
                    store(dst, edi, eax as u16, STOSW);
                }
                out = out.wrapping_add(k);
            }
            i += 1;
        }
    }
}

// Ngi32.dll RVA 0x5db0, format entry 5 (X8R8G8B8) +0x1c
pub fn pal_x888_5db0(c: u32) -> u32 {
    // XOR EAX, EAX; MOV AL, [ESP + 2] reads peBlue from the spilled ECX.
    let mut eax = (c >> 16) & 0xff;
    let edx = (c & 0xff) << 16;
    let ecx = c & 0xff00;
    eax |= edx;
    eax | ecx
}

// Ngi32.dll RVA 0x5de0, format entry 6 (A8R8G8B8) +0x1c
pub fn pal_8888_5de0(c: u32) -> u32 {
    // XOR EAX, EAX; MOV AL, [ESP + 2] reads peBlue from the spilled ECX.
    let mut eax = (c >> 16) & 0xff;
    let edx = (c & 0xff) << 16;
    let ecx = c & 0xff00_ff00;
    eax |= edx;
    eax | ecx
}
