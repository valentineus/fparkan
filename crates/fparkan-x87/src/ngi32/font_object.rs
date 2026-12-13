//! Ngi32.dll font object (vtable 0x10031858, 0x1060 bytes): the renderer's
//! CreateFont 0x7dd0 (vtable 0x315e0 slot +0x58), the constructor 0x10c10,
//! the colours slot +0x08 0x10cc0 and Release 0x10d80.
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//! The object is the heap block operator new returned:
//!
//! | offset | contents |
//! |---|---|
//! | +0x0000 | vtable 0x10031858 |
//! | +0x0004 | texture object (vtable 0x100317dc) of the glyphs, or 0 |
//! | +0x0008..+0x001c | six colours, 0xff808080 at construction |
//! | +0x0020..+0x0034 | six words, 0 at construction |
//! | +0x0038..+0x1037 | glyph table: 0x400 dwords from source +0x14 (0xfb30) |
//! | +0x1038 | source +0x4 (0xfb30), 0 before |
//! | +0x103c | source +0x8 (0xfb30), 0 before |
//! | +0x1040 | source +0x10 (0xfb30), 0 before |
//! | +0x1044 | renderer, not AddRef'ed |
//! | +0x1048 | source +0xc (0xfb30), 0 before |
//! | +0x104c | 1 |
//! | +0x1050 | 1.0f |
//! | +0x1054 | 100.0f |
//! | +0x1058 | 0 |
//! | +0x105c | 1.0f |
//!
//! The glyph header (+0x38.. and the four source words) is written by the
//! texture's surface builder 0xfb30 (`texture_object::build_surface_fb30`)
//! through the texture's +0x20, when the texture has raw source data.
//!
//! The vtable (.rdata 0x31858) has ten slots: +0x00 QueryInterface 0x10d60
//! (ids 0x104 and 0), +0x04 Release 0x10d80, +0x08 0x10cc0 (the six colours
//! with alpha 0xff), +0x0c 0x10d50 (returns +0x103c), +0x10 0x10dd0
//! (returns +0x1038), +0x14 0x10db0 (stores +0x1040), +0x18 0x10de0,
//! +0x1c 0x10e40, +0x20 0x11380 (stores +0x104c), +0x24 0x11320 (+0x1050
//! ..+0x105c from the renderer's +0x38 and +0x3c). The word after them,
//! 0x100114a0, is slot 0 of the palette vtable 0x31880.
//!
//! Every access goes through [`Heap`]; where the original reads or writes
//! an unmapped address the port panics with the RVA of the faulting
//! instruction.

use super::construct::{CtorCom, CtorData};
use super::driver::{delete_block, new_block, Heap};
use super::render::Globals;
use super::resource::{ResourceCom, ResourceLists};
use super::texture_object::{
    construct_f3d0, release_heap, FONT_BYTES, LOCKABLE_VTABLE, TEXTURE_BYTES, TEXTURE_VTABLE,
};
use crate::X87Stack;

/// VA of the font vtable (.rdata 0x31858).
pub const FONT_VTABLE: u32 = 0x1003_1858;
/// Byte offset of the glyph texture.
pub const FONT_TEXTURE: u32 = 4;
/// Byte offset of the renderer word.
pub const FONT_RENDERER: u32 = 0x1044;

// Ngi32.dll RVA 0x7dd0, renderer vtable slot +0x58, __stdcall (renderer,
// src, flags, palette), RET 0x10: operator new(0x1060), then 0x10c10 with
// (src, flags, palette, renderer). Returns the font, or 0 when operator new
// fails; a font whose texture could not be made is still returned.
#[allow(clippy::too_many_arguments)]
pub fn create_font_7dd0(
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
    let this = new_block(heap, com, FONT_BYTES, 0x7dd5);
    if this == 0 {
        return 0;
    }
    construct_10c10(
        lists, globals, data, heap, com, stack, this, src, flags, palette, renderer,
    )
}

// Ngi32.dll RVA 0x10c10, __thiscall (ECX this; src, flags, palette,
// renderer), RET 0x10. The fields, then operator new(0x60) and the texture
// constructor 0xf3d0 with this font as its owner (0xfb30 writes the glyph
// header here); +4 = the texture, or 0 when operator new failed. Then the
// six colours 0xff808080 and the six words after them. Returns `this`.
#[allow(clippy::too_many_arguments)]
pub fn construct_10c10(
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
    renderer: u32,
) -> u32 {
    heap.set_word(this.wrapping_add(FONT_TEXTURE), 0, 0x10c22);
    heap.set_word(this.wrapping_add(0x1038), 0, 0x10c25);
    heap.set_word(this.wrapping_add(0x103c), 0, 0x10c2b);
    heap.set_word(this.wrapping_add(0x1040), 0, 0x10c31);
    heap.set_word(this.wrapping_add(FONT_RENDERER), renderer, 0x10c37);
    heap.set_word(this.wrapping_add(0x1048), 0, 0x10c3d);
    heap.set_word(this.wrapping_add(0x104c), 1, 0x10c43);
    heap.set_word(this.wrapping_add(0x1050), 0x3f80_0000, 0x10c4d);
    heap.set_word(this.wrapping_add(0x1054), 0x42c8_0000, 0x10c53);
    heap.set_word(this.wrapping_add(0x1058), 0, 0x10c5d);
    heap.set_word(this.wrapping_add(0x105c), 0x3f80_0000, 0x10c63);
    heap.set_word(this, FONT_VTABLE, 0x10c69);
    let block = new_block(heap, com, TEXTURE_BYTES, 0x10c6f);
    let texture = if block != 0 {
        construct_f3d0(
            lists, globals, data, heap, com, stack, block, src, flags, palette, this, renderer,
        )
    } else {
        0
    };
    heap.set_word(this.wrapping_add(FONT_TEXTURE), texture, 0x10c97);
    for k in 0..6_u32 {
        heap.set_word(this.wrapping_add(8 + 4 * k), 0xff80_8080, 0x10ca7);
        heap.set_word(this.wrapping_add(0x20 + 4 * k), 0, 0x10caa);
    }
    this
}

// Ngi32.dll RVA 0x10cc0, vtable slot +0x08, __stdcall (this, first,
// second), RET 0xc. `first` and `second` are the caller's two arrays of six
// dwords (NULL = `None`), passed whole. With `first`, +0x08..+0x1c = its
// six words | 0xff000000; with `second`, +0x20..+0x34 = its six words.
// Returns `this` (EAX is loaded @0x10cc6 and never changed). No outside
// call. Original quirk: no reference to the renderer; the alpha byte of
// the six colours is forced to 0xff, the six words after them are stored
// as given.
pub fn set_colors_10cc0(
    heap: &mut Heap,
    this: u32,
    first: Option<&[u32; 6]>,
    second: Option<&[u32; 6]>,
) -> u32 {
    // 0x10cc4 TEST ECX,ECX; 0x10cca JZ 0x10d13
    if let Some(first) = first {
        heap.set_word(this.wrapping_add(0x08), first[0] | 0xff00_0000, 0x10cd4);
        heap.set_word(this.wrapping_add(0x0c), first[1] | 0xff00_0000, 0x10ce0);
        heap.set_word(this.wrapping_add(0x10), first[2] | 0xff00_0000, 0x10cec);
        heap.set_word(this.wrapping_add(0x14), first[3] | 0xff00_0000, 0x10cf8);
        heap.set_word(this.wrapping_add(0x18), first[4] | 0xff00_0000, 0x10d0d);
        heap.set_word(this.wrapping_add(0x1c), first[5] | 0xff00_0000, 0x10d10);
    }
    // 0x10d17 TEST ECX,ECX; 0x10d19 JZ 0x10d3e
    if let Some(second) = second {
        heap.set_word(this.wrapping_add(0x20), second[0], 0x10d1d);
        heap.set_word(this.wrapping_add(0x24), second[1], 0x10d23);
        heap.set_word(this.wrapping_add(0x28), second[2], 0x10d29);
        heap.set_word(this.wrapping_add(0x2c), second[3], 0x10d2f);
        heap.set_word(this.wrapping_add(0x30), second[4], 0x10d38);
        heap.set_word(this.wrapping_add(0x34), second[5], 0x10d3b);
    }
    this
}

// MOV EAX, [ECX]; CALL dword ptr [EAX + 0x4] (0x10d94, 0x10d96): slot +4
// of both texture vtables is Release 0x10120, ported as
// `texture_object::release_heap`.
fn texture_release(
    lists: &mut ResourceLists,
    heap: &mut Heap,
    com: &mut impl CtorCom,
    texture: u32,
) -> u32 {
    match heap.word(texture, 0x10d94) {
        TEXTURE_VTABLE | LOCKABLE_VTABLE => release_heap(lists, heap, com, texture),
        vtable => panic!(
            "Ngi32.dll RVA 0x10d96: call through slot 0x4 of vtable {vtable:#x}, \
             not a texture's"
        ),
    }
}

// Ngi32.dll RVA 0x10d80, vtable slot +0x04, __fastcall (ECX this), RET.
// Releases the texture at +4 (when there is one), clears +4 and deletes the
// font. Returns 0. Original quirk: there is no reference count; Release
// always deletes the font and returns 0, and the texture's Release only
// drops one reference (the texture survives when it holds more).
pub fn release_10d80(
    lists: &mut ResourceLists,
    heap: &mut Heap,
    com: &mut impl CtorCom,
    this: u32,
) -> u32 {
    if this == 0 {
        return 0;
    }
    let texture = heap.word(this.wrapping_add(FONT_TEXTURE), 0x10d87);
    heap.set_word(this, FONT_VTABLE, 0x10d8c);
    if texture != 0 {
        texture_release(lists, heap, com, texture);
        heap.set_word(this.wrapping_add(FONT_TEXTURE), 0, 0x10d99);
    }
    delete_block(heap, com, this, 0x10da1);
    0
}
