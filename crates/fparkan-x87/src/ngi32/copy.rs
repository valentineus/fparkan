//! Ngi32.dll pixel copiers of the texture upload: raw bytes 0xf730, 8-bit
//! palette indices to 16-bit texels 0xf800 and R5G6B5 to X1R5G5B5 0xf8c0.
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//! All three are __fastcall (ECX destination, EDX source; stack: source
//! length in bytes `n` and a signed `repeat`), `RET 8`. With `repeat == 0`
//! they convert `n` source bytes; otherwise each source pixel is written
//! `repeat + 1` times in a row, and a negative `repeat` writes nothing while
//! still reading every source pixel.
//!
//! Destination, source and table are byte slices that start at the
//! original's pointer. Every byte the original reads or writes is an index
//! into them, including the rounding of 0xf730 (`n >= 4` moves
//! `((n - 1) / 4 + 1) * 4` bytes, up to 3 bytes past `n` on both sides): the
//! caller passes slices long enough for it, and an index outside a slice is
//! a read or write outside the original buffers and panics with the RVA of
//! the reading or writing instruction.

fn read(src: &[u8], at: u32, rva: u32) -> u8 {
    *src.get(at as usize)
        .unwrap_or_else(|| panic!("Ngi32.dll RVA {rva:#x}: read at byte {at:#x}"))
}

fn write(dst: &mut [u8], at: u32, value: u8, rva: u32) {
    *dst.get_mut(at as usize)
        .unwrap_or_else(|| panic!("Ngi32.dll RVA {rva:#x}: write at byte {at:#x}")) = value;
}

// MOV r16, word ptr [src + at]
fn read16(src: &[u8], at: u32, rva: u32) -> u16 {
    u16::from_le_bytes([read(src, at, rva), read(src, at.wrapping_add(1), rva)])
}

// MOV dword ptr: the bytes in memory order.
fn read32(src: &[u8], at: u32, rva: u32) -> u32 {
    u32::from_le_bytes(std::array::from_fn(|k| {
        read(src, at.wrapping_add(k as u32), rva)
    }))
}

fn write16(dst: &mut [u8], at: u32, value: u16, rva: u32) {
    for (k, byte) in value.to_le_bytes().into_iter().enumerate() {
        write(dst, at.wrapping_add(k as u32), byte, rva);
    }
}

fn write32(dst: &mut [u8], at: u32, value: u32, rva: u32) {
    for (k, byte) in value.to_le_bytes().into_iter().enumerate() {
        write(dst, at.wrapping_add(k as u32), byte, rva);
    }
}

// Ngi32.dll RVA 0xf730, __fastcall (ECX dst, EDX src; n, repeat), RET 8.
// Original quirk: with repeat 0 and n >= 4 it moves whole dwords, rounding n
// up to a multiple of 4 (up to 3 bytes read and written past n).
pub fn copy_bytes_f730(dst: &mut [u8], src: &[u8], n: u32, repeat: i32) {
    if repeat == 0 {
        if n < 4 {
            if n == 0 {
                return;
            }
            // REP MOVSD n >> 2 dwords (0xf760), then REP MOVSB n & 3 bytes
            // (0xf767).
            let mut at = 0u32;
            for _ in 0..n >> 2 {
                write32(dst, at, read32(src, at, 0xf760), 0xf760);
                at = at.wrapping_add(4);
            }
            for _ in 0..n & 3 {
                write(dst, at, read(src, at, 0xf767), 0xf767);
                at = at.wrapping_add(1);
            }
        } else {
            // TEST ECX, ECX; JBE 0xf7e8: not taken, n >= 4 here.
            if n == 0 {
                return;
            }
            // DEC ECX; SHR ECX, 2; INC ECX; REP MOVSD (0xf77d).
            let mut at = 0u32;
            for _ in 0..((n - 1) >> 2) + 1 {
                write32(dst, at, read32(src, at, 0xf77d), 0xf77d);
                at = at.wrapping_add(4);
            }
        }
    } else {
        let mut out = 0u32; // ESI
        let mut i = 0u32; // ECX, [ESP + 0x10]
        if n == 0 {
            return;
        }
        loop {
            // MOV AL, byte ptr [ECX + EDX] (0xf7a4) before the sign test.
            let byte = read(src, i, 0xf7a4);
            if repeat >= 0 {
                let count = (repeat as u32).wrapping_add(1);
                let mut at = out;
                // REP STOSD (0xf7bf) of the byte in all four lanes, count >> 2
                // times.
                for _ in 0..count >> 2 {
                    write32(dst, at, u32::from_ne_bytes([byte; 4]), 0xf7bf);
                    at = at.wrapping_add(4);
                }
                // REP STOSB (0xf7ca), count & 3 times.
                for _ in 0..count & 3 {
                    write(dst, at, byte, 0xf7ca);
                    at = at.wrapping_add(1);
                }
                out = out.wrapping_add(count);
            }
            i = i.wrapping_add(1);
            if i >= n {
                break;
            }
        }
    }
}

// Ngi32.dll RVA 0xf800, __fastcall (ECX dst, EDX src; n, repeat), RET 8.
// `table` is the block at .data 0x3a198 (`CtorData::dispatch[ALIGNED_BLOCK]`):
// index b selects the word at table + b * 8.
pub fn p8_to_16_f800(dst: &mut [u8], src: &[u8], table: &[u8], n: u32, repeat: i32) {
    if repeat == 0 {
        if n == 0 {
            return;
        }
        let mut i = 0u32;
        loop {
            let index = u32::from(read(src, i, 0xf832));
            i = i.wrapping_add(1);
            let texel = read16(table, index * 8, 0xf838);
            // MOV word ptr [ECX + EAX*2 - 2], DX
            write16(dst, i.wrapping_mul(2).wrapping_sub(2), texel, 0xf83d);
            if i >= n {
                break;
            }
        }
    } else {
        let mut out = 0u32; // EBP, in texels
        let mut i = 0u32; // ESI, [ESP + 0x20]
        if n == 0 {
            return;
        }
        loop {
            // The table word is read before the sign test.
            let index = u32::from(read(src, i, 0xf86a));
            let texel = read16(table, index * 8, 0xf86d);
            if repeat >= 0 {
                let count = (repeat as u32).wrapping_add(1);
                let mut at = out.wrapping_mul(2);
                // REP STOSD (0xf888) of (texel << 16 | texel), count >> 1 times.
                for _ in 0..count >> 1 {
                    write32(dst, at, u32::from(texel) << 16 | u32::from(texel), 0xf888);
                    at = at.wrapping_add(4);
                }
                // ADC ECX, ECX takes the bit SHR shifted out: REP STOSW
                // (0xf88c) count & 1 times.
                for _ in 0..count & 1 {
                    write16(dst, at, texel, 0xf88c);
                    at = at.wrapping_add(2);
                }
                out = out.wrapping_add(count);
            }
            i = i.wrapping_add(1);
            if i >= n {
                break;
            }
        }
    }
}

// Ngi32.dll RVA 0xf8c0, __fastcall (ECX dst, EDX src; n, repeat), RET 8.
// R5G6B5 -> X1R5G5B5: the low bit of green is dropped. With repeat 0 an odd
// last byte (n & 1) is ignored.
pub fn rgb565_to_555_f8c0(dst: &mut [u8], src: &[u8], n: u32, repeat: i32) {
    if repeat == 0 {
        let mut at = 0u32;
        // SHR ECX, 2; JBE skips the dword loop when it is 0.
        for _ in 0..n >> 2 {
            let x = read32(src, at, 0xf8e0);
            write32(
                dst,
                at,
                ((x >> 1) & 0x7fe0_7fe0) | (x & 0x001f_001f),
                0xf8f3,
            );
            at = at.wrapping_add(4);
        }
        if n & 2 != 0 {
            let x = u32::from(read16(src, at, 0xf90d));
            write16(dst, at, (((x >> 1) & 0x7fe0) | (x & 0x1f)) as u16, 0xf922);
        }
    } else {
        let pixels = n >> 1;
        let mut out = 0u32; // [ESP + 0x10], in texels
        let mut i = 0u32; // EDI, [ESP + 0x14]
        if pixels == 0 {
            return;
        }
        loop {
            // The source word is read and converted before the sign test.
            let x = u32::from(read16(src, i.wrapping_mul(2), 0xf944));
            let texel = ((x >> 1) & 0x7fe0) | (x & 0x1f);
            if repeat >= 0 {
                let count = (repeat as u32).wrapping_add(1);
                let mut at = out.wrapping_mul(2);
                // REP STOSD (0xf975) of (texel << 16 | texel), count >> 1 times.
                for _ in 0..count >> 1 {
                    write32(dst, at, texel << 16 | texel, 0xf975);
                    at = at.wrapping_add(4);
                }
                // ADC ECX, ECX takes the bit SHR shifted out: REP STOSW
                // (0xf979) count & 1 times.
                for _ in 0..count & 1 {
                    write16(dst, at, texel as u16, 0xf979);
                    at = at.wrapping_add(2);
                }
                out = out.wrapping_add(count);
            }
            i = i.wrapping_add(1);
            if i >= pixels {
                break;
            }
        }
    }
}
