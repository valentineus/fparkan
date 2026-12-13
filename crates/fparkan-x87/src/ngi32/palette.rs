//! Ngi32.dll palette object (vtable 0x10031880, 0x410 bytes) and the
//! renderer's CreatePalette 0x7f50 (vtable 0x315e0 slot +0x3c), with ngiFree
//! 0x19e80.
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//! The object is the heap block operator new returned:
//!
//! | offset | contents |
//! |---|---|
//! | +0x000 | vtable 0x10031880 |
//! | +0x004 | 256 entries {R, G, B, 0} from BGRX source dwords |
//! | +0x404 | renderer, not AddRef'ed |
//! | +0x408 | reference count (signed) |
//! | +0x40c | next palette of the list at .data 0x3a490 |
//!
//! Every access goes through [`Heap`]; where the original reads an unmapped
//! address (the list walk of Release runs off a list that lacks the object)
//! the port panics with the RVA of the faulting instruction.

use super::construct::{free_block, CtorCom};
use super::create::RENDERER_VTABLE;
use super::driver::{delete_block, new_block, DriverCom, Heap};
use super::render::get_interface_7db0;
use super::resource::{ResourceCom, ResourceLists};

/// VA of the palette vtable (.rdata 0x31880).
pub const PALETTE_VTABLE: u32 = 0x1003_1880;
/// Size of the palette object (`operator new(0x410)` @0x7f78).
pub const PALETTE_BYTES: u32 = 0x410;
/// Byte offset of the renderer word.
pub const PALETTE_RENDERER: u32 = 0x404;
/// Byte offset of the reference count.
pub const PALETTE_REFS: u32 = 0x408;
/// Byte offset of the next-palette link.
pub const PALETTE_NEXT: u32 = 0x40c;

// Ngi32.dll RVA 0x113a0, __thiscall (ECX this; src, renderer), RET 8.
// `src` points at 256 BGRX dwords; entry i becomes {src[4i+2], src[4i+1],
// src[4i], 0}. The new palette goes to the head of the list.
pub fn construct_113a0(
    lists: &mut ResourceLists,
    heap: &mut Heap,
    this: u32,
    src: u32,
    renderer: u32,
) -> u32 {
    heap.set_word(this.wrapping_add(PALETTE_RENDERER), renderer, 0x113ac);
    heap.set_word(this.wrapping_add(PALETTE_REFS), 1, 0x113b5);
    heap.set_word(this.wrapping_add(PALETTE_NEXT), 0, 0x113bf);
    heap.set_word(this, PALETTE_VTABLE, 0x113c5);
    let mut edx = this.wrapping_add(5);
    let mut esi = src.wrapping_add(1);
    for _ in 0..0x100 {
        let b = heap.byte(esi.wrapping_add(1), 0x113d4);
        heap.set_byte(edx.wrapping_sub(1), b, 0x113d7);
        let b = heap.byte(esi, 0x113da);
        heap.set_byte(edx, b, 0x113dc);
        let b = heap.byte(esi.wrapping_sub(1), 0x113de);
        heap.set_byte(edx.wrapping_add(1), b, 0x113e1);
        heap.set_byte(edx.wrapping_add(2), 0, 0x113e4);
        esi = esi.wrapping_add(4);
        edx = edx.wrapping_add(4);
    }
    heap.set_word(this.wrapping_add(PALETTE_NEXT), lists.palettes, 0x113f8);
    lists.palettes = this;
    this
}

// Ngi32.dll RVA 0x11410, __stdcall (this), RET 4. Returns the new count.
pub fn add_ref_11410(heap: &mut Heap, this: u32) -> u32 {
    let count = heap
        .word(this.wrapping_add(PALETTE_REFS), 0x11414)
        .wrapping_add(1);
    heap.set_word(this.wrapping_add(PALETTE_REFS), count, 0x1141b);
    count
}

// Ngi32.dll RVA 0x11430, __fastcall (ECX this), RET. Returns the new count.
// At a count <= 0 the object is unlinked and deleted. Original quirk: the
// list walk has no NULL check, so an object missing from the list faults
// reading +0x40c of address 0 (at 0x11461 on an empty list, else 0x11472).
pub fn release_11430(
    lists: &mut ResourceLists,
    heap: &mut Heap,
    com: &mut impl DriverCom,
    this: u32,
) -> u32 {
    let count = heap
        .word(this.wrapping_add(PALETTE_REFS), 0x11430)
        .wrapping_sub(1);
    heap.set_word(this.wrapping_add(PALETTE_REFS), count, 0x1143c);
    if count as i32 > 0 {
        return count;
    }
    let head = lists.palettes;
    heap.set_word(this, PALETTE_VTABLE, 0x1144c);
    if head == this {
        lists.palettes = heap.word(this.wrapping_add(PALETTE_NEXT), 0x11454);
    } else {
        let mut edx = head;
        let mut eax = heap.word(edx.wrapping_add(PALETTE_NEXT), 0x11461);
        if eax != this {
            loop {
                edx = eax;
                eax = heap.word(edx.wrapping_add(PALETTE_NEXT), 0x11472);
                if eax == this {
                    break;
                }
            }
        }
        let next = heap.word(this.wrapping_add(PALETTE_NEXT), 0x1147c);
        heap.set_word(edx.wrapping_add(PALETTE_NEXT), next, 0x11482);
    }
    heap.set_word(this.wrapping_add(PALETTE_NEXT), 0, 0x11489);
    delete_block(heap, com, this, 0x11493);
    count
}

// Ngi32.dll RVA 0x114a0, __fastcall (ECX this, EDX id; out), RET 4.
// Ids 0x103 and 0 give the palette itself (1); any other id goes to slot 0
// of the renderer at +0x404 (0x7db0 for the renderer vtable 0x100315e0), or
// gives 0 without a renderer.
pub fn query_interface_114a0(heap: &Heap, this: u32, id: u32, out: &mut u32) -> u32 {
    if id == 0x103 || id == 0 {
        *out = this;
        return 1;
    }
    let renderer = heap.word(this.wrapping_add(PALETTE_RENDERER), 0x114ac);
    if renderer == 0 {
        return 0;
    }
    let vtable = heap.word(renderer, 0x114bb);
    if vtable != RENDERER_VTABLE {
        panic!(
            "Ngi32.dll RVA 0x114c3: call through slot 0 of vtable {vtable:#x}, \
             not the renderer's"
        );
    }
    get_interface_7db0(renderer, id, out)
}

// Ngi32.dll RVA 0x114e0, __stdcall (this, dst), RET 8: REP MOVSD of the 256
// entries. EAX keeps `this`.
pub fn get_entries_114e0(heap: &Heap, this: u32, dst: &mut [u32; 0x100]) -> u32 {
    for (i, entry) in dst.iter_mut().enumerate() {
        *entry = heap.word(this.wrapping_add(4 + 4 * i as u32), 0x114f2);
    }
    this
}

// Ngi32.dll RVA 0x19e80 (ngiFree), __stdcall (p), RET 4: CRT free 0x2a847
// unless IsBadWritePtr(p, 4) says the block is not writable. EAX (the
// IsBadWritePtr result or what free leaves) is not used by any caller.
pub fn ngi_free_19e80(heap: &mut Heap, com: &mut (impl CtorCom + ResourceCom), p: u32) {
    if com.is_bad_write_ptr(p, 4) == 0 {
        free_block(heap, com, p, 0x19e93);
    }
}

// Ngi32.dll RVA 0x7f50, renderer vtable slot +0x3c, __stdcall (renderer,
// src, flags), RET 0xc. Without flag 0x400000 `src` is an RsLi library
// handle and rsLoad 0x19900 loads the BGRX entries from it. Original quirk:
// the loaded block goes to ngiFree also when operator new failed.
pub fn create_palette_7f50(
    lists: &mut ResourceLists,
    heap: &mut Heap,
    com: &mut (impl CtorCom + ResourceCom),
    renderer: u32,
    src: u32,
    flags: u32,
) -> u32 {
    let loaded = flags & 0x40_0000 == 0;
    if loaded {
        // src = rsLoad(src, flags & 0x8007ffff): the port of rsLoad works on
        // fparkan-rsli structures, not on a library handle in `Heap`.
        panic!("Ngi32.dll RVA 0x7f6c: rsLoad on a library handle is not ported");
    }
    let block = new_block(heap, com, PALETTE_BYTES, 0x7f78);
    let palette = if block != 0 {
        construct_113a0(lists, heap, block, src, renderer)
    } else {
        0
    };
    // 0x7f99: branch A frees the loaded block here. Not reached while
    // branch A stops at 0x7f6c above.
    if loaded {
        ngi_free_19e80(heap, com, src);
    }
    palette
}
