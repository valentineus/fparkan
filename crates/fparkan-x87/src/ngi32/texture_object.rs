//! Ngi32.dll texture objects: the converter choice 0xf620, the mip upload
//! 0xf9b0, the surface builder 0xfb30, the constructors 0xf3d0, 0xf480 and
//! 0x10310, the destructor body 0xf510 with the deleting destructors 0xf460
//! and 0x103b0, the destroy arm of Release 0x10120 and the renderer slots
//! +0x38 (0x7e10) and +0x70 (0x7e50) that create the objects.
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//! The texture (vtable 0x100317dc) is the 0x60-byte block operator new
//! returned; the lockable texture (vtable 0x10031818) is 0x88 bytes and
//! starts with the same 0x60 bytes:
//!
//! | offset | contents |
//! |---|---|
//! | +0x00 | vtable |
//! | +0x04 | reference count |
//! | +0x08 | NGI palette object (vtable 0x10031880) or 0 |
//! | +0x0c | mip levels to create |
//! | +0x10 | source data (flag 0x400000) or RsLi library handle |
//! | +0x14 | create flags |
//! | +0x18 | flags bit 21 (texture stage) |
//! | +0x1c | next texture of the list at .data 0x3a48c |
//! | +0x20 | owner font object or 0 |
//! | +0x24 | records ((pages + 1) * 32 bytes) |
//! | +0x28 | page count |
//! | +0x2c | renderer |
//! | +0x30 | selected record |
//! | +0x34 | IDirectDrawSurface7 |
//! | +0x38..+0x57 | Texm header: magic, width, height, mips, pixels, flags, -, format |
//! | +0x58 | format row 0..8 of .data 0x34478 |
//! | +0x5c, +0x5d | bytes: alpha format, has pages |
//! | +0x60..+0x87 | lockable only: points, spans, capacity, locked pixels, page offset, pitch, page width and height, bytes per pixel, spans pending |
//!
//! Every field access goes through [`Heap`]; where the original reads or
//! writes an unmapped address the port panics with the RVA of the faulting
//! instruction. DirectDraw is reached through [`CtorCom`] and
//! [`ResourceCom`]; no HRESULT is tested, each one only goes to .data
//! 0x3a464 (`Globals::hresult`).

use std::cell::Cell;

use super::construct::{
    interface, CtorCom, CtorData, FormatTable, ALIGNED_BLOCK, DISABLE_MIPMAP, FORCE_16_BIT,
};
use super::copy::{copy_bytes_f730, p8_to_16_f800, rgb565_to_555_f8c0};
use super::driver::{delete_block, new_block, DriverCom, Heap, SurfaceDesc};
use super::palette::{
    add_ref_11410, get_entries_114e0, ngi_free_19e80, release_11430, PALETTE_VTABLE,
};
use super::render::Globals;
use super::resource::{ResourceCom, ResourceLists};
use super::rows::finish;
use super::texel::{
    pal_1555_5a40, pal_4444_5900, pal_555_5b70, pal_565_5c90, pal_8888_5de0, pal_x888_5db0,
    rows_1555_5a70, rows_4444_5930, rows_555_5ba0, rows_565_5cc0,
};
use super::texture::{build_records, mip_levels, mip_skip, release, surface_description, Texture};
use crate::X87Stack;

/// VA of the texture vtable (.rdata 0x317dc).
pub const TEXTURE_VTABLE: u32 = 0x1003_17dc;
/// VA of the lockable texture vtable (.rdata 0x31818).
pub const LOCKABLE_VTABLE: u32 = 0x1003_1818;
/// Size of the texture object (`operator new(0x60)` @0x7e12).
pub const TEXTURE_BYTES: u32 = 0x60;
/// Size of the lockable texture object (`operator new(0x88)` @0x7f19).
pub const LOCKABLE_BYTES: u32 = 0x88;
/// Size of the font object whose glyph header 0xfb30 fills.
pub const FONT_BYTES: u32 = 0x1060;

/// VA of the raw copier 0xf730.
pub const RAW_COPY: u32 = 0x1000_f730;
/// VA of the palette-index copier 0xf800.
pub const PALETTE_COPY: u32 = 0x1000_f800;
/// VA of the R5G6B5 to X1R5G5B5 copier 0xf8c0.
pub const RGB565_TO_555: u32 = 0x1000_f8c0;
/// VA of the EMMS helper 0x24bb0, the value of .data 0x3a19c with MMX.
pub const EMMS_HELPER: u32 = 0x1002_4bb0;
/// VA of the empty helper 0x20120 (RET), .data 0x3a19c without MMX.
pub const NO_EMMS: u32 = 0x1002_0120;
/// Index of .data 0x3a19c in [`CtorData::dispatch`].
pub const FINISH_ROWS: usize = (0x3a19c - 0x3a058) / 4;

/// 'Texm', the magic of the header 0x7e50 builds.
const TEXM: u32 = 0x6d78_6554;
/// 'Page', the chunk after the pixels.
const PAGE: u32 = 0x6567_6150;

/// The texture fields at `this` (the first 0x60 bytes of either class).
pub fn load_texture(heap: &Heap, this: u32, rva: u32) -> Texture {
    std::array::from_fn(|k| heap.word(this.wrapping_add(k as u32 * 4), rva))
}

/// Writes the texture fields back to `this`.
pub fn store_texture(heap: &mut Heap, this: u32, obj: &Texture, rva: u32) {
    for (k, &word) in obj.iter().enumerate() {
        heap.set_word(this.wrapping_add(k as u32 * 4), word, rva);
    }
}

// MOV r32, dword ptr [at]: data pointers need not be aligned.
fn dword(heap: &Heap, at: u32, rva: u32) -> u32 {
    if at.is_multiple_of(4) {
        return heap.word(at, rva);
    }
    u32::from_le_bytes(std::array::from_fn(|k| {
        heap.byte(at.wrapping_add(k as u32), rva)
    }))
}

// MOVSX r32, word ptr [at]
fn short(heap: &Heap, at: u32, rva: u32) -> i16 {
    i16::from_le_bytes([heap.byte(at, rva), heap.byte(at.wrapping_add(1), rva)])
}

// The row of the format table at .data 0x34478 + row * 0x44; `rva` reads it.
fn format_row(formats: &FormatTable, row: u32, rva: u32) -> &[u32; 17] {
    formats.get(row as usize).unwrap_or_else(|| {
        panic!("Ngi32.dll RVA {rva:#x}: format row {row:#x} outside the table at .data 0x34478")
    })
}

// MOV ECX, [palette]; CALL dword ptr [ECX + slot]: only the NGI palette
// class has a port.
fn palette_call(heap: &Heap, palette: u32, load: u32, call: u32, slot: u32) {
    let vtable = heap.word(palette, load);
    if vtable != PALETTE_VTABLE {
        panic!(
            "Ngi32.dll RVA {call:#x}: call through slot {slot:#x} of vtable {vtable:#x}, \
             not the palette's"
        );
    }
}

// CALL 0x1000ff60 (this; page, shift) at `rva`: runs 0xff60
// (`texture::build_records`) on the texture at `this` with the Page chunk at
// `page` (0 = none). The Page fields are looked up here; `build_records`
// reads them, and faults on an unreadable one, in the original order after
// the CRT delete of the old table and the new of the next one. Original
// quirk: new is not checked; a NULL table (or one too small, from a count
// of -1) faults at the first record store, after +0x24 holds the result.
fn records_ff60(
    heap: &mut Heap,
    com: &mut impl DriverCom,
    stack: &mut X87Stack,
    this: u32,
    page: u32,
    shift: u32,
    rva: u32,
) {
    let source = if page != 0 {
        let count = dword(heap, page.wrapping_add(4), 0xff77) as i32;
        let field = |at: u32| {
            (heap.mapped(at) && heap.mapped(at.wrapping_add(1))).then(|| short(heap, at, 0))
        };
        let rows: Vec<[Option<i16>; 4]> = (0..count.max(0) as u32)
            .map(|i| {
                let at = page.wrapping_add(8).wrapping_add(i.wrapping_mul(8));
                std::array::from_fn(|k| field(at.wrapping_add(k as u32 * 2)))
            })
            .collect();
        Some((count, rows))
    } else {
        None
    };
    let mut obj = load_texture(heap, this, rva);
    let freed = &Cell::new(0);
    let records_heap = &mut *heap;
    let records_com = &mut *com;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        build_records(
            &mut obj,
            source
                .as_ref()
                .map(|(count, rows)| (*count, rows.as_slice())),
            shift,
            stack,
            |old| freed.set(old),
            move |bytes| {
                delete_block(records_heap, records_com, freed.get(), 0xff85);
                let block = new_block(records_heap, records_com, bytes, 0xff94);
                if block == 0 {
                    return (0, &mut [][..]);
                }
                let words = records_heap.blocks.get_mut(&block).expect("new block");
                (block, words.as_chunks_mut::<8>().0)
            },
        );
    }));
    // The object stores before a fault stay, as in the original.
    store_texture(heap, this, &obj, rva);
    if let Err(fault) = result {
        std::panic::resume_unwind(fault);
    }
}

// Ngi32.dll RVA 0xf620, __thiscall (ECX this; palbuf), RET 4. Returns the VA
// of the row converter 0xf9b0 runs for a destination wider than 8 bits:
// indexed sources (+0x54 <= 2) get the table at [0x3a198] filled through the
// palette converter of the destination row and 0xf800; 565 data into a 555
// surface gets 0xf8c0; 888 and 8888 data the row converter of the row; every
// other source the raw copy 0xf730. Original quirks: with flag 0x2000000 in
// +0x4c and the alpha byte, the RGB of entries 0..31 becomes the key colour
// with an alpha ramp i * 8 + 7; the raw copy is chosen also when the source
// and destination formats differ (565 data into a 4444 surface).
pub fn converter_f620(
    data: &CtorData,
    heap: &mut Heap,
    this: u32,
    palbuf: &mut [u32; 0x100],
) -> u32 {
    let format = heap.word(this.wrapping_add(0x54), 0xf623);
    if format > 2 {
        let row = heap.word(this.wrapping_add(0x58), 0xf6f4);
        if row == 1 && format == 0x235 {
            return RGB565_TO_555;
        }
        if format != 0x22b8 && format != 0x378 {
            return RAW_COPY;
        }
        return format_row(&data.formats, row, 0xf726)[8];
    }
    if format != 0 {
        let palette = heap.word(this.wrapping_add(8), 0xf639);
        palette_call(heap, palette, 0xf63c, 0xf640, 0x10);
        get_entries_114e0(heap, palette, palbuf);
    }
    let alpha = heap.byte(this.wrapping_add(0x5c), 0xf643);
    let keyed = alpha != 0 && heap.word(this.wrapping_add(0x4c), 0xf64a) & 0x200_0000 != 0;
    if keyed {
        let flags = heap.word(this.wrapping_add(0x4c), 0xf64a);
        let key = palbuf[(flags & 0xff) as usize];
        for (i, entry) in palbuf.iter_mut().take(0x20).enumerate() {
            // MOV byte ptr [ESP + 0x13], CL: the alpha byte of the key copy.
            let ramp = (i as u8).wrapping_shl(3).wrapping_add(7);
            *entry = (key & 0x00ff_ffff) | u32::from(ramp) << 24;
        }
        for entry in &mut palbuf[0x20..] {
            *entry = (*entry & 0x00ff_ffff) | 0xff00_0000;
        }
    } else {
        // TEST CL, CL; SETZ AL; DEC AL: 0xff with the alpha byte, else 0.
        let value: u32 = if alpha == 0 { 0 } else { 0xff };
        palbuf[0] &= 0x00ff_ffff;
        for entry in &mut palbuf[1..] {
            *entry = (*entry & 0x00ff_ffff) | value << 24;
        }
    }
    let row = heap.word(this.wrapping_add(0x58), 0xf6b8);
    let pixel = format_row(&data.formats, row, 0xf6be)[7];
    let convert: fn(u32) -> u32 = match pixel {
        0x1000_5900 => pal_4444_5900,
        0x1000_5a40 => pal_1555_5a40,
        0x1000_5b70 => pal_555_5b70,
        0x1000_5c90 => pal_565_5c90,
        0x1000_5db0 => pal_x888_5db0,
        0x1000_5de0 => pal_8888_5de0,
        va => panic!("Ngi32.dll RVA 0xf6c8: call to {va:#x}, which is not ported"),
    };
    for (i, &entry) in palbuf.iter().enumerate() {
        let texel = convert(entry);
        let table = data.dispatch[ALIGNED_BLOCK].wrapping_add(i as u32 * 8);
        heap.set_word(table, texel, 0xf6d0);
        heap.set_word(table.wrapping_add(4), 0, 0xf6d3);
    }
    PALETTE_COPY
}

// The first instructions of a row converter that read the source, read the
// texel table and write the destination, for a call with `n` bytes and
// `repeat`; None where the call does not get that far.
struct Access {
    read: Option<u32>,
    table: Option<u32>,
    store: Option<u32>,
}

fn first_access(conv: u32, n: u32, repeat: i32) -> Access {
    let none = Access {
        read: None,
        table: None,
        store: None,
    };
    let both = |read: u32, store: Option<u32>| Access {
        read: Some(read),
        table: None,
        store,
    };
    // REP STOSD of pairs, then STOSW of the odd texel.
    let pairs = |dword: u32, word: u32| {
        (repeat >= 0).then(|| {
            if (repeat as u32).wrapping_add(1) >> 1 != 0 {
                dword
            } else {
                word
            }
        })
    };
    match conv {
        RAW_COPY => match repeat {
            0 if n == 0 => none,
            0 if n < 4 => both(0xf767, Some(0xf767)),
            0 => both(0xf77d, Some(0xf77d)),
            _ if n == 0 => none,
            _ => both(
                0xf7a4,
                (repeat >= 0).then(|| {
                    if (repeat as u32).wrapping_add(1) >> 2 != 0 {
                        0xf7bf
                    } else {
                        0xf7ca
                    }
                }),
            ),
        },
        PALETTE_COPY => match repeat {
            _ if n == 0 => none,
            0 => Access {
                read: Some(0xf832),
                table: Some(0xf838),
                store: Some(0xf83d),
            },
            _ => Access {
                read: Some(0xf86a),
                table: Some(0xf86d),
                store: pairs(0xf888, 0xf88c),
            },
        },
        RGB565_TO_555 => match repeat {
            0 if n >> 2 != 0 => both(0xf8e0, Some(0xf8f3)),
            0 if n & 2 != 0 => both(0xf90d, Some(0xf922)),
            0 => none,
            _ if n >> 1 == 0 => none,
            _ => both(0xf944, pairs(0xf975, 0xf979)),
        },
        0x1000_5930 | 0x1000_5a70 | 0x1000_5ba0 | 0x1000_5cc0 => {
            let [read0, store0, read, dword, word] = match conv {
                0x1000_5930 => [0x5956, 0x5986, 0x59b2, 0x5a01, 0x5a05],
                0x1000_5a70 => [0x5a96, 0x5ac5, 0x5af1, 0x5b40, 0x5b44],
                0x1000_5ba0 => [0x5bc6, 0x5be9, 0x5c15, 0x5c57, 0x5c5b],
                _ => [0x5ce6, 0x5d09, 0x5d35, 0x5d77, 0x5d7b],
            };
            match repeat {
                _ if n >> 2 == 0 => none,
                0 => both(read0, Some(store0)),
                _ => both(read, pairs(dword, word)),
            }
        }
        va => panic!("Ngi32.dll RVA 0xfa8a: call to {va:#x}, which is not ported"),
    }
}

// CALL dword ptr [ESP + 0xc4] at 0xfa8a: the row converter `conv`
// (__fastcall ECX dst, EDX src; n, repeat). The converters work on byte
// views of the heap blocks that hold `dst` and `src`; a source read or a
// destination write at an unmapped address faults at the converter's first
// access. `table` keeps the 0x800 bytes at [0x3a198] that 0xf800 reads.
#[allow(clippy::too_many_arguments)]
fn convert(
    heap: &mut Heap,
    table_at: u32,
    table: &mut Option<Vec<u8>>,
    conv: u32,
    dst: u32,
    src: u32,
    n: u32,
    repeat: i32,
) {
    let access = first_access(conv, n, repeat);
    for (at, rva) in [
        (src, access.read),
        (table_at, access.table),
        (dst, access.store),
    ] {
        if let Some(rva) = rva {
            if !heap.mapped(at) {
                panic!("Ngi32.dll RVA {rva:#x}: access to unmapped address {at:#x}");
            }
        }
    }
    let source: Vec<u8> = if access.read.is_some() {
        let bytes = heap.bytes(src, 0xfa8a);
        bytes[..bytes.len().min(n as usize + 3)].to_vec()
    } else {
        Vec::new()
    };
    if conv == PALETTE_COPY && table.is_none() && access.table.is_some() {
        let bytes = heap.bytes(table_at, 0xfa8a);
        *table = Some(bytes[..bytes.len().min(0x800)].to_vec());
    }
    let mut empty: [u8; 0] = [];
    let dst: &mut [u8] = if access.store.is_some() {
        heap.bytes_mut(dst, 0xfa8a)
    } else {
        &mut empty
    };
    match conv {
        RAW_COPY => copy_bytes_f730(dst, &source, n, repeat),
        PALETTE_COPY => p8_to_16_f800(dst, &source, table.as_deref().unwrap_or(&[]), n, repeat),
        RGB565_TO_555 => rgb565_to_555_f8c0(dst, &source, n, repeat),
        _ => {
            let pixels: Vec<u32> = source
                .as_chunks::<4>()
                .0
                .iter()
                .map(|&b| u32::from_le_bytes(b))
                .collect();
            let wanted = match repeat {
                0 => n >> 2,
                r if r > 0 => (n >> 2).saturating_mul((r as u32).wrapping_add(1)),
                _ => 0,
            };
            let count = (wanted as usize).min(dst.len() / 2);
            let mut texels: Vec<u16> = dst[..count * 2]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&b| u16::from_le_bytes(b))
                .collect();
            match conv {
                0x1000_5930 => rows_4444_5930(&mut texels, &pixels, n, repeat),
                0x1000_5a70 => rows_1555_5a70(&mut texels, &pixels, n, repeat),
                0x1000_5ba0 => rows_555_5ba0(&mut texels, &pixels, n, repeat),
                _ => rows_565_5cc0(&mut texels, &pixels, n, repeat),
            }
            for (k, texel) in texels.iter().enumerate() {
                dst[2 * k..2 * k + 2].copy_from_slice(&texel.to_le_bytes());
            }
        }
    }
}

// IDIV of the square-only expansion: #DE on a zero divisor or overflow.
fn idiv(dividend: i32, divisor: i32, rva: u32) -> i32 {
    dividend
        .checked_div(divisor)
        .unwrap_or_else(|| panic!("Ngi32.dll RVA {rva:#x}: integer divide error"))
}

// CALL dword ptr [0x1003a19c]: the EMMS helper 0x24bb0 or the empty 0x20120
// the dispatch setup stored there.
fn finish_rows(data: &CtorData, stack: &mut X87Stack, rva: u32) {
    match data.dispatch[FINISH_ROWS] {
        EMMS_HELPER => {
            finish(stack, 0);
        }
        NO_EMMS => {}
        va => panic!("Ngi32.dll RVA {rva:#x}: call to {va:#x}, which is not ported"),
    }
}

// Ngi32.dll RVA 0xf9b0, __thiscall (ECX this; conv, src_bpp), RET 8. Uploads
// the +0xc mip levels from the pixels at +0x48: per level Lock, the rows
// through `conv` at the locked pitch, [0x3a19c], Unlock, halve the size
// (SAR) and step to the attached surface. A driver with square-only textures
// (+0x474 & 0x20) gets each texel repeated (w < h: h / w - 1 extra copies)
// or each row duplicated (w > h: w / h rows). Original quirks: Lock is not
// checked, so a NULL lpSurface is written through; GetAttachedSurface runs
// also after the last level, overwrites the local surface even when it
// fails, and each attached surface is released at once (a borrowed pointer).
#[allow(clippy::too_many_arguments)]
pub fn upload_f9b0(
    globals: &mut Globals,
    data: &CtorData,
    heap: &mut Heap,
    com: &mut (impl CtorCom + ResourceCom),
    stack: &mut X87Stack,
    this: u32,
    conv: u32,
    src_bpp: u32,
) {
    let mut height = heap.word(this.wrapping_add(0x40), 0xf9b7) as i32;
    let mut src = heap.word(this.wrapping_add(0x48), 0xf9bb);
    let mut surface = heap.word(this.wrapping_add(0x34), 0xf9bf);
    let mut width = heap.word(this.wrapping_add(0x3c), 0xf9c3) as i32;
    let mut repeat = 0_i32;
    let mut dup = 1_i32;
    if width != height {
        let caps = heap.word(globals.driver_ptr.wrapping_add(0x474), 0xf9eb);
        if caps & 0x20 != 0 {
            if width < height {
                repeat = idiv(height, width, 0xf9ff).wrapping_sub(1);
            } else {
                dup = idiv(width, height, 0xfa0b);
            }
        }
    }
    let levels = heap.word(this.wrapping_add(0xc), 0xfa11) as i32;
    if levels <= 0 {
        return;
    }
    let table_at = data.dispatch[ALIGNED_BLOCK];
    let mut table = None;
    for _ in 0..levels {
        let mut desc: SurfaceDesc = [0; 31];
        desc[0] = 0x7c;
        interface(surface, 0xfa3d, "IDirectDrawSurface7");
        globals.hresult = com.surface_lock(heap, surface, 0, &mut desc, 0x821, 0);
        let mut dst = desc[0x24 / 4];
        if height > 0 {
            let n = (width as u32).wrapping_mul(src_bpp);
            for _ in 0..height {
                if dup > 0 {
                    for _ in 0..dup {
                        convert(heap, table_at, &mut table, conv, dst, src, n, repeat);
                        dst = dst.wrapping_add(desc[0x10 / 4]);
                    }
                }
                src = src.wrapping_add(n);
            }
        }
        finish_rows(data, stack, 0xfaa9);
        interface(surface, 0xfab3, "IDirectDrawSurface7");
        globals.hresult = com.surface_unlock(heap, surface, 0);
        width >>= 1;
        height >>= 1;
        interface(surface, 0xfaf0, "IDirectDrawSurface7");
        let hr = com.surface_get_attached(surface, &[0x40_1000, 0, 0, 0], &mut surface);
        globals.hresult = hr;
        if hr as i32 >= 0 {
            interface(surface, 0xfb09, "IDirectDrawSurface7");
            com.surface_release(surface);
        }
    }
}

// Ngi32.dll RVA 0xfb30, __fastcall (ECX this), RET. Builds (or, from the
// reset 0x84c0, rebuilds) the surface: Texm header from the source, mip
// skip, records, format row, DDSURFACEDESC2, CreateSurface, upload, and an
// 8-bit palette for a P8 destination. Without flag 0x400000 the source is an
// RsLi library handle: that branch stops at its first library call, rsGetInfo
// 0x19d60, which has no port on `Heap`. Original quirks: no IDirectDraw7
// returns before +0x58 and +0x5c are written; the mip sum uses SAR without
// max(1); the Page chunk is searched only in raw mode; a failed CreateSurface
// still goes on to Lock.
#[allow(clippy::too_many_arguments)]
pub fn build_surface_fb30(
    globals: &mut Globals,
    data: &CtorData,
    heap: &mut Heap,
    com: &mut (impl CtorCom + ResourceCom),
    stack: &mut X87Stack,
    this: u32,
) {
    let flags = heap.word(this.wrapping_add(0x14), 0xfb3a);
    let high = flags & 0x7ff8_0000;
    let loaded = 0_u32;
    let mut bpp = 1_u32;
    let mut wide = true;
    if globals.draw == 0 {
        return;
    }
    let mut palbuf = [0_u32; 0x100];
    let source = heap.word(this.wrapping_add(0x10), 0xfb6b);
    if source != 0 {
        let raw = high & 0x40_0000;
        if raw == 0 {
            panic!(
                "Ngi32.dll RVA 0xfb9d: call to rsGetInfo 0x19d60 on the library handle \
                 {source:#x}, which is not ported"
            );
        }
        let size = flags & 0x8007_ffff;
        let font = heap.word(this.wrapping_add(0x20), 0xfbf1);
        let mut off = 0_u32;
        if font != 0 {
            let d = heap.word(this.wrapping_add(0x10), 0xfbfa);
            for (from, to, read, write) in [
                (4, 0x1038, 0xfbfd, 0xfc00),
                (8, 0x103c, 0xfc06, 0xfc09),
                (0xc, 0x1048, 0xfc0f, 0xfc12),
                (0x10, 0x1040, 0xfc18, 0xfc1b),
            ] {
                let value = dword(heap, d.wrapping_add(from), read);
                heap.set_word(font.wrapping_add(to), value, write);
            }
            for k in 0..0x400_u32 {
                let value = dword(heap, d.wrapping_add(0x14 + 4 * k), 0xfc2c);
                heap.set_word(font.wrapping_add(0x38 + 4 * k), value, 0xfc2c);
            }
            off = 0x1014;
        }
        let d = heap.word(this.wrapping_add(0x10), 0xfc33);
        for k in 0..8_u32 {
            let value = dword(heap, d.wrapping_add(off).wrapping_add(4 * k), 0xfc41);
            heap.set_word(this.wrapping_add(0x38 + 4 * k), value, 0xfc41);
        }
        let format = heap.word(this.wrapping_add(0x54), 0xfc43);
        off = off.wrapping_add(0x20);
        if format == 0 {
            let p = d.wrapping_add(off);
            off = off.wrapping_add(0x400);
            for (i, entry) in palbuf.iter_mut().enumerate() {
                let at = p.wrapping_add(4 * i as u32);
                let r = heap.byte(at.wrapping_add(2), 0xfc80);
                let g = heap.byte(at.wrapping_add(1), 0xfc8a);
                let b = heap.byte(at, 0xfc8f);
                *entry = u32::from_le_bytes([r, g, b, 0]);
            }
        }
        let format = heap.word(this.wrapping_add(0x54), 0xfca9);
        if format > 2 {
            heap.set_word(this.wrapping_add(8), 0, 0xfcb6);
            bpp = 2;
            if format == 0x378 || format == 0x22b8 {
                bpp = 4;
            }
        }
        let mips = heap.word(this.wrapping_add(0x44), 0xfcd6) as i32;
        let width = heap.word(this.wrapping_add(0x3c), 0xfcd9) as i32;
        let height = heap.word(this.wrapping_add(0x40), 0xfcdc) as i32;
        let mut total = 0_u32;
        let (mut w, mut h) = (width, height);
        for _ in 0..mips.max(0) {
            total = total.wrapping_add(h.wrapping_mul(w) as u32);
            h >>= 1;
            w >>= 1;
        }
        let end = total.wrapping_mul(bpp).wrapping_add(off);
        let mut page = 0;
        if raw != 0 && (size == 0 || size > end.wrapping_add(4)) {
            let at = heap.word(this.wrapping_add(0x10), 0xfd33).wrapping_add(end);
            if dword(heap, at, 0xfd38) == PAGE {
                page = at;
            }
        }
        let skip = mip_skip(&load_texture(heap, this, 0xfd46));
        let pixels = heap.word(this.wrapping_add(0x10), 0xfd4d).wrapping_add(off);
        heap.set_word(this.wrapping_add(0x48), pixels, 0xfd54);
        if skip != 0 {
            let mut bytes = (height.wrapping_mul(width) as u32).wrapping_mul(bpp);
            heap.set_word(
                this.wrapping_add(0x44),
                (mips.wrapping_sub(skip as i32)) as u32,
                0xfd6c,
            );
            if skip == 2 {
                bytes = bytes.wrapping_add(bytes >> 2);
            }
            let d = heap.word(this.wrapping_add(0x10), 0xfd78);
            heap.set_word(
                this.wrapping_add(0x3c),
                width.wrapping_shr(skip) as u32,
                0xfd83,
            );
            heap.set_word(
                this.wrapping_add(0x40),
                height.wrapping_shr(skip) as u32,
                0xfd86,
            );
            heap.set_word(
                this.wrapping_add(0x48),
                d.wrapping_add(bytes).wrapping_add(off),
                0xfd89,
            );
        }
        records_ff60(heap, com, stack, this, page, skip, 0xfd94);
        wide = !(heap.word(this.wrapping_add(0x54), 0xfd99) <= 3
            && high & 0x30_0000 == 0
            && heap
                .word(this.wrapping_add(0x40), 0xfda9)
                .wrapping_mul(heap.word(this.wrapping_add(0x3c), 0xfdac)) as i32
                > 0x400
            && data.dispatch[FORCE_16_BIT] == 0);
        let mipmapped =
            high & 0x100_0000 == 0 && heap.word(this.wrapping_add(0x44), 0xfdd1) as i32 > 1;
        if data.dispatch[DISABLE_MIPMAP] == 0 && mipmapped {
            let driver = globals.driver_ptr;
            let min_width = heap.word(driver.wrapping_add(0x494), 0x10298) as i32;
            let min_height = heap.word(driver.wrapping_add(0x498), 0x102aa) as i32;
            let raster = heap.word(driver.wrapping_add(0x418), 0x102c1);
            let mut obj = load_texture(heap, this, 0xfded);
            mip_levels(&mut obj, raster, min_width, min_height);
            store_texture(heap, this, &obj, 0xfded);
        }
    }
    let format = heap.word(this.wrapping_add(0x54), 0xfdf6);
    if format == 0x58 {
        heap.set_word(this.wrapping_add(0x58), 7, 0xfdff);
        heap.set_byte(this.wrapping_add(0x5c), 0, 0xfe70);
    } else if format == 0x22c {
        heap.set_word(this.wrapping_add(0x58), 8, 0xfe0f);
        heap.set_byte(this.wrapping_add(0x5c), 0, 0xfe70);
    } else if high & 0x8_0000 == 0 && {
        let flags5 = heap.word(this.wrapping_add(0x4c), 0xfe20);
        flags5 & 0x200_0000 != 0 || format == 0x115c || format == 0x22b8 || flags5 & 0x100_0000 != 0
    } {
        heap.set_word(this.wrapping_add(0x58), 4, 0xfe41);
        heap.set_byte(this.wrapping_add(0x5c), 1, 0xfe48);
    } else {
        let row = if !wide && data.formats[0][6] != 0 {
            0
        } else {
            1 + u32::from(data.formats[2][6] != 0)
        };
        heap.set_word(this.wrapping_add(0x58), row, 0xfe6d);
        heap.set_byte(this.wrapping_add(0x5c), 0, 0xfe70);
    }

    let mut desc: SurfaceDesc = [0; 31];
    let mut obj = load_texture(heap, this, 0xfe7b);
    let caps = if obj[0x3c / 4] != obj[0x40 / 4] {
        heap.word(globals.driver_ptr.wrapping_add(0x474), 0x1022d)
    } else {
        0
    };
    surface_description(&mut obj, caps, &data.formats, &mut desc);
    store_texture(heap, this, &obj, 0xfe7b);
    let draw = interface(globals.draw, 0xfe85, "IDirectDraw7");
    let mut surface = heap.word(this.wrapping_add(0x34), 0xfe93);
    globals.hresult = com.draw_create_surface(draw, &desc, &mut surface, 0);
    heap.set_word(this.wrapping_add(0x34), surface, 0xfe93);
    if heap.word(this.wrapping_add(0x10), 0xfe96) != 0 {
        let row = heap.word(this.wrapping_add(0x58), 0xfea7);
        let mut conv = RAW_COPY;
        if format_row(&data.formats, row, 0xfead)[1] > 8 {
            conv = converter_f620(data, heap, this, &mut palbuf);
        }
        upload_f9b0(globals, data, heap, com, stack, this, conv, bpp);
        if loaded != 0 {
            ngi_free_19e80(heap, com, loaded);
        }
    }
    let row = heap.word(this.wrapping_add(0x58), 0xfee0);
    if format_row(&data.formats, row, 0xfee6)[1] > 8 {
        return;
    }
    let mut palette = 0_u32;
    if heap.word(this.wrapping_add(0x54), 0xfeef) != 0 {
        let source = heap.word(this.wrapping_add(8), 0xfefe);
        palette_call(heap, source, 0xff01, 0xff0d, 0x10);
        get_entries_114e0(heap, source, &mut palbuf);
    }
    let draw = interface(globals.draw, 0xff15, "IDirectDraw7");
    globals.hresult = com.draw_create_palette(draw, 0x44, &palbuf, &mut palette, 0);
    let surface = interface(
        heap.word(this.wrapping_add(0x34), 0xff35),
        0xff37,
        "IDirectDrawSurface7",
    );
    globals.hresult = com.surface_set_palette(surface, palette);
    if palette != 0 {
        com.palette_release(palette);
    }
}

// Ngi32.dll RVA 0xf3d0, __thiscall (ECX this; src, flags, palette, font,
// renderer), RET 0x14. The texture from data (or a library entry): fields,
// list push at .data 0x3a48c, 0xfb30, then AddRef of the palette unless
// 0xfb30 dropped it (source format > 2). +0x58, +0x5c, +0x5e and +0x5f stay
// as operator new left them when 0xfb30 returns early.
#[allow(clippy::too_many_arguments)]
pub fn construct_f3d0(
    lists: &mut ResourceLists,
    globals: &mut Globals,
    data: &CtorData,
    heap: &mut Heap,
    com: &mut (impl CtorCom + ResourceCom),
    stack: &mut X87Stack,
    this: u32,
    src: u32,
    flags: u32,
    palette: u32,
    font: u32,
    renderer: u32,
) -> u32 {
    heap.set_word(this.wrapping_add(4), 1, 0xf3e1);
    heap.set_word(this.wrapping_add(0xc), 1, 0xf3e4);
    heap.set_word(this.wrapping_add(8), palette, 0xf3eb);
    heap.set_word(this.wrapping_add(0x14), flags, 0xf3f2);
    heap.set_word(this.wrapping_add(0x10), src, 0xf3fc);
    heap.set_word(this.wrapping_add(0x20), font, 0xf403);
    heap.set_word(this.wrapping_add(0x1c), lists.textures, 0xf407);
    heap.set_word(this.wrapping_add(0x18), 0, 0xf40c);
    heap.set_word(this.wrapping_add(0x24), 0, 0xf40f);
    heap.set_word(this.wrapping_add(0x28), 0, 0xf412);
    heap.set_word(this.wrapping_add(0x2c), renderer, 0xf415);
    heap.set_word(this.wrapping_add(0x30), u32::MAX, 0xf418);
    heap.set_word(this.wrapping_add(0x34), 0, 0xf41f);
    heap.set_byte(this.wrapping_add(0x5d), 0, 0xf422);
    heap.set_word(this, TEXTURE_VTABLE, 0xf425);
    for k in 0..8_u32 {
        heap.set_word(this.wrapping_add(0x38 + 4 * k), 0, 0xf433);
    }
    lists.textures = this;
    build_surface_fb30(globals, data, heap, com, stack, this);
    let palette = heap.word(this.wrapping_add(8), 0xf442);
    if palette != 0 {
        palette_call(heap, palette, 0xf449, 0xf44c, 8);
        add_ref_11410(heap, palette);
    }
    this
}

// Ngi32.dll RVA 0xf480, __thiscall (ECX this; header, palette, page,
// renderer), RET 0x10. The base of the lockable texture: header copy,
// fields, list push, records from the Page block (0xff60 with shift 0), then
// 0xfb30 with no source and the palette AddRef. `header` is the 8 dwords at
// the caller's pointer.
#[allow(clippy::too_many_arguments)]
pub fn construct_f480(
    lists: &mut ResourceLists,
    globals: &mut Globals,
    data: &CtorData,
    heap: &mut Heap,
    com: &mut (impl CtorCom + ResourceCom),
    stack: &mut X87Stack,
    this: u32,
    header: &[u32; 8],
    palette: u32,
    page: u32,
    renderer: u32,
) -> u32 {
    heap.set_word(this.wrapping_add(8), palette, 0xf494);
    for (k, &word) in header.iter().enumerate() {
        heap.set_word(this.wrapping_add(0x38 + 4 * k as u32), word, 0xf4a4);
    }
    heap.set_word(this.wrapping_add(4), 1, 0xf4ab);
    heap.set_word(this.wrapping_add(0xc), 1, 0xf4ae);
    for (offset, rva) in [
        (0x10, 0xf4b9),
        (0x14, 0xf4bc),
        (0x18, 0xf4bf),
        (0x20, 0xf4c2),
        (0x24, 0xf4c5),
        (0x28, 0xf4c8),
    ] {
        heap.set_word(this.wrapping_add(offset), 0, rva);
    }
    heap.set_word(this.wrapping_add(0x2c), renderer, 0xf4cb);
    heap.set_word(this.wrapping_add(0x30), u32::MAX, 0xf4ce);
    heap.set_word(this.wrapping_add(0x34), 0, 0xf4d5);
    heap.set_byte(this.wrapping_add(0x5d), 0, 0xf4d8);
    heap.set_word(this, TEXTURE_VTABLE, 0xf4db);
    heap.set_word(this.wrapping_add(0x1c), lists.textures, 0xf4e2);
    lists.textures = this;
    records_ff60(heap, com, stack, this, page, 0, 0xf4eb);
    build_surface_fb30(globals, data, heap, com, stack, this);
    let palette = heap.word(this.wrapping_add(8), 0xf4f7);
    if palette != 0 {
        palette_call(heap, palette, 0xf4fe, 0xf501, 8);
        add_ref_11410(heap, palette);
    }
    this
}

// Ngi32.dll RVA 0x10310, __thiscall (ECX this; header, palette, page,
// renderer), RET 0x10. The lockable texture: 0xf480, the lockable fields and
// a span table of height * 0x18 bytes whose rows get r[0] = r[3] =
// 0x7fffffff and r[1] = r[4] = 0x80000000. Original quirks: new is not
// checked (a NULL table faults at the first row); r[2] and r[5] keep what
// operator new left.
#[allow(clippy::too_many_arguments)]
pub fn construct_10310(
    lists: &mut ResourceLists,
    globals: &mut Globals,
    data: &CtorData,
    heap: &mut Heap,
    com: &mut (impl CtorCom + ResourceCom),
    stack: &mut X87Stack,
    this: u32,
    header: &[u32; 8],
    palette: u32,
    page: u32,
    renderer: u32,
) -> u32 {
    construct_f480(
        lists, globals, data, heap, com, stack, this, header, palette, page, renderer,
    );
    let row = heap.word(this.wrapping_add(0x58), 0x10330);
    let width = heap.word(this.wrapping_add(0x3c), 0x10333);
    let height = heap.word(this.wrapping_add(0x40), 0x10339);
    let bits = format_row(&data.formats, row, 0x1033c)[1];
    heap.set_word(this.wrapping_add(0x78), width, 0x10344);
    heap.set_word(this.wrapping_add(0x60), 0, 0x10351);
    heap.set_word(this.wrapping_add(0x64), 0, 0x10354);
    heap.set_word(this.wrapping_add(0x68), 0, 0x10357);
    heap.set_byte(this.wrapping_add(0x84), 0, 0x1035a);
    heap.set_word(this, LOCKABLE_VTABLE, 0x10360);
    heap.set_word(this.wrapping_add(0x6c), 0, 0x10366);
    heap.set_word(this.wrapping_add(0x70), 0, 0x10369);
    heap.set_word(this.wrapping_add(0x74), 0, 0x1036c);
    heap.set_word(this.wrapping_add(0x7c), height, 0x1036f);
    heap.set_word(this.wrapping_add(0x80), bits >> 3, 0x10372);
    let size = height.wrapping_mul(3).wrapping_shl(3);
    let spans = new_block(heap, com, size, 0x10378);
    heap.set_word(this.wrapping_add(0x64), spans, 0x10382);
    let mut at = spans;
    for _ in 0..(height as i32).max(0) {
        heap.set_word(at.wrapping_add(0xc), 0x7fff_ffff, 0x10391);
        heap.set_word(at, 0x7fff_ffff, 0x10394);
        heap.set_word(at.wrapping_add(0x10), 0x8000_0000, 0x10396);
        heap.set_word(at.wrapping_add(4), 0x8000_0000, 0x10399);
        at = at.wrapping_add(0x18);
    }
    this
}

// Ngi32.dll RVA 0xf510, __fastcall (ECX this). Destructor body of both
// classes: surface Release, palette Release (vtable +4), records freed,
// unlink from .data 0x3a48c. The source data at +0x10 is not freed.
// Original quirk: the list walk has no NULL check, so an object missing
// from the list faults reading +0x1c of address 0 (0xf560 on an empty list,
// else 0xf569).
pub fn destroy_f510(lists: &mut ResourceLists, heap: &mut Heap, com: &mut impl CtorCom, this: u32) {
    let surface = heap.word(this.wrapping_add(0x34), 0xf513);
    heap.set_word(this, TEXTURE_VTABLE, 0xf51b);
    if surface != 0 {
        com.surface_release(surface);
        heap.set_word(this.wrapping_add(0x34), 0, 0xf529);
    }
    let palette = heap.word(this.wrapping_add(8), 0xf52c);
    if palette != 0 {
        palette_call(heap, palette, 0xf533, 0xf535, 4);
        release_11430(lists, heap, com, palette);
        heap.set_word(this.wrapping_add(8), 0, 0xf538);
    }
    let records = heap.word(this.wrapping_add(0x24), 0xf53b);
    delete_block(heap, com, records, 0xf53f);
    let head = lists.textures;
    if head == this {
        let next = heap.word(this.wrapping_add(0x1c), 0xf551);
        heap.set_word(this.wrapping_add(0x1c), 0, 0xf554);
        lists.textures = next;
        return;
    }
    let mut node = head;
    let mut next = heap.word(node.wrapping_add(0x1c), 0xf560);
    while next != this {
        node = next;
        next = heap.word(node.wrapping_add(0x1c), 0xf569);
    }
    let after = heap.word(this.wrapping_add(0x1c), 0xf570);
    heap.set_word(this.wrapping_add(0x1c), 0, 0xf573);
    heap.set_word(node.wrapping_add(0x1c), after, 0xf577);
}

// Ngi32.dll RVA 0xf460, __thiscall (ECX this; flags), RET 4: vtable
// 0x100317dc slot +0x38. 0xf510, then operator delete with flags & 1.
pub fn delete_f460(
    lists: &mut ResourceLists,
    heap: &mut Heap,
    com: &mut impl CtorCom,
    this: u32,
    flags: u32,
) -> u32 {
    destroy_f510(lists, heap, com, this);
    if flags & 1 != 0 {
        delete_block(heap, com, this, 0xf470);
    }
    this
}

// Ngi32.dll RVA 0x103b0, __thiscall (ECX this; flags), RET 4: vtable
// 0x10031818 slot +0x38. Spans and points freed, 0xf510, then operator
// delete with flags & 1.
pub fn delete_103b0(
    lists: &mut ResourceLists,
    heap: &mut Heap,
    com: &mut impl CtorCom,
    this: u32,
    flags: u32,
) -> u32 {
    let spans = heap.word(this.wrapping_add(0x64), 0x103b3);
    heap.set_word(this, LOCKABLE_VTABLE, 0x103b7);
    delete_block(heap, com, spans, 0x103bd);
    let points = heap.word(this.wrapping_add(0x60), 0x103c2);
    delete_block(heap, com, points, 0x103c6);
    destroy_f510(lists, heap, com, this);
    if flags & 1 != 0 {
        delete_block(heap, com, this, 0x103dd);
    }
    this
}

// MOV EAX, [ECX]; PUSH 1; CALL dword ptr [EAX + 0x38] (0x10132): the
// deleting destructor of the texture classes.
fn delete_slot_38(
    lists: &mut ResourceLists,
    heap: &mut Heap,
    com: &mut impl CtorCom,
    this: u32,
    flags: u32,
) -> u32 {
    match heap.word(this, 0x1012e) {
        TEXTURE_VTABLE => delete_f460(lists, heap, com, this, flags),
        LOCKABLE_VTABLE => delete_103b0(lists, heap, com, this, flags),
        vtable => panic!(
            "Ngi32.dll RVA 0x10132: call through slot 0x38 of vtable {vtable:#x}, \
             not a texture's"
        ),
    }
}

// Heap entry of Ngi32.dll RVA 0x10120 (`texture::release`, the only port of
// it) for the texture object at `this`: the count goes back to +4 before the
// destroy arm calls slot +0x38, the deleting destructor of the object's class.
pub fn release_heap(
    lists: &mut ResourceLists,
    heap: &mut Heap,
    com: &mut impl CtorCom,
    this: u32,
) -> u32 {
    let mut obj = load_texture(heap, this, 0x10120);
    let mut destroy = None;
    let refs = release(&mut obj, this, |receiver, flags| {
        destroy = Some((receiver, flags));
        0
    });
    heap.set_word(this.wrapping_add(4), obj[1], 0x10129);
    if let Some((receiver, flags)) = destroy {
        delete_slot_38(lists, heap, com, receiver, flags);
    }
    refs
}

// Ngi32.dll RVA 0x7e10, renderer vtable slot +0x38, __stdcall (renderer,
// src, flags, palette), RET 0x10: operator new(0x60), then 0xf3d0 with no
// font. No other failure is reported: a texture without a surface is still
// returned.
#[allow(clippy::too_many_arguments)]
pub fn create_texture_7e10(
    lists: &mut ResourceLists,
    globals: &mut Globals,
    data: &CtorData,
    heap: &mut Heap,
    com: &mut (impl CtorCom + ResourceCom),
    stack: &mut X87Stack,
    renderer: u32,
    src: u32,
    flags: u32,
    palette: u32,
) -> u32 {
    let this = new_block(heap, com, TEXTURE_BYTES, 0x7e12);
    if this == 0 {
        return 0;
    }
    construct_f3d0(
        lists, globals, data, heap, com, stack, this, src, flags, palette, 0, renderer,
    )
}

// Ngi32.dll RVA 0x7e50, renderer vtable slot +0x70, __stdcall (renderer,
// flags, page, palette), RET 0x10: a square lockable texture of side flags &
// 0xfe0 in the format of the first of the bits 0x8000000 (565), 0x20000000
// (4444), 0x800000 (V8U8) and 0x1000000 (L6V5U5) that is set. The side is
// checked against the driver's maximum width +0x49c (0 = none) only.
// Original quirk: an unavailable row of the first set bit returns 0 without
// trying the later bits.
#[allow(clippy::too_many_arguments)]
pub fn create_lockable_7e50(
    lists: &mut ResourceLists,
    globals: &mut Globals,
    data: &CtorData,
    heap: &mut Heap,
    com: &mut (impl CtorCom + ResourceCom),
    stack: &mut X87Stack,
    renderer: u32,
    flags: u32,
    page: u32,
    palette: u32,
) -> u32 {
    let maximum = heap.word(globals.driver_ptr.wrapping_add(0x49c), 0x7e5a);
    let size = flags & 0xfe0;
    if maximum != 0 && size > maximum {
        return 0;
    }
    let (row, format) = if flags & 0x800_0000 != 0 {
        (2, 0x235)
    } else if flags & 0x2000_0000 != 0 {
        (4, 0x115c)
    } else if flags & 0x80_0000 != 0 {
        (7, 0x58)
    } else if flags & 0x100_0000 != 0 {
        (8, 0x22c)
    } else {
        return 0;
    };
    if data.formats[row][6] == 0 {
        return 0;
    }
    let header = [TEXM, size, size, 1, 0, 0, 0, format];
    let this = new_block(heap, com, LOCKABLE_BYTES, 0x7f19);
    if this == 0 {
        return 0;
    }
    construct_10310(
        lists, globals, data, heap, com, stack, this, &header, palette, page, renderer,
    )
}
