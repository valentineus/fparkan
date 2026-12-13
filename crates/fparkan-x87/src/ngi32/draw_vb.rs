//! Ngi32.dll renderer draw slot +0x48 (vtable 0x100315e0, RVA 0x7470): one
//! vertex buffer batch with its cull, lighting, clipping and texture
//! coordinate states.
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//! The renderer object is a [`Renderer`]; the vertex buffer is the object of
//! [`super::vertex_buffer`] (vtable 0x10031894) in [`Heap`]. The four
//! renderer words +0x174 (CULLMODE), +0x340 (LIGHTING), +0x33c (CLIPPING)
//! and +0x4b8 (stage 1 TEXCOORDINDEX) cache the last value set, so a device
//! call is made only when the value changes. IDirect3DDevice7 is reached
//! through [`CtorCom`] and [`ResourceCom`] with the original arguments in the
//! original order.

use super::construct::CtorCom;
use super::driver::Heap;
use super::render::{Globals, Renderer};
use super::resource::ResourceCom;
use super::vertex_buffer::{get_desc_11640, VERTEX_BUFFER_D3D, VERTEX_BUFFER_VTABLE};

// Ngi32.dll RVA 0x7470, renderer vtable slot +0x48, __stdcall (renderer,
// primitive, vb, flags, start, count, indices, index_count), RET 0x20.
// Without IDirect3DDevice7 nothing happens. Flag 4 selects CULLMODE 1
// (NONE) over 2 (CW), flag 0x10 LIGHTING; CLIPPING is off when flag 1 or the
// buffer caps bit 0 (D3DVBCAPS_DONOTCLIP) is set. In the modes 3..6 and
// 9..11 of +0xf0, stage 1 TEXCOORDINDEX is whether the buffer FVF has
// texture coordinates (bits 0xf00). Then DrawIndexedPrimitiveVB, or
// DrawPrimitiveVB for an index count of 0, with D3D flags 0. Original
// quirk: the SetTextureStageState HRESULT is not stored to .data 0x3a464.
// The C prototype is void.
#[allow(clippy::too_many_arguments)]
pub fn draw_vertex_buffer_7470(
    renderer: &mut Renderer,
    globals: &mut Globals,
    heap: &Heap,
    com: &mut (impl CtorCom + ResourceCom),
    primitive: u32,
    vb: u32,
    flags: u32,
    start: u32,
    count: u32,
    indices: u32,
    index_count: u32,
) {
    if globals.device == 0 {
        return;
    }
    // AND AL, 4; NEG AL; SBB EAX, EAX; ADD EAX, 2
    let cull = if flags & 4 != 0 { 1 } else { 2 };
    if renderer[0x174 / 4] != cull {
        renderer[0x174 / 4] = cull;
        globals.hresult = com.device_set_render_state(globals.device, 0x16, cull);
    }
    let lighting = (flags >> 4) & 1;
    if renderer[0x340 / 4] != lighting {
        renderer[0x340 / 4] = lighting;
        globals.hresult = com.device_set_render_state(globals.device, 0x89, lighting);
    }
    // CALL [vtable + 0x10] with EDX = &flags and the stack word &renderer:
    // GetDesc writes the caps over the caller's `flags` argument slot and the
    // FVF over its `renderer` slot. Both pointers are stack addresses, never
    // NULL.
    let vtable = heap.word(vb, 0x74e5);
    if vtable != VERTEX_BUFFER_VTABLE {
        panic!(
            "Ngi32.dll RVA 0x74f2: call through slot +0x10 of vtable {vtable:#x}, \
             not the vertex buffer vtable"
        );
    }
    let mut caps = flags;
    let mut fvf = 0;
    get_desc_11640(heap, vb, Some(&mut caps), Some(&mut fvf));
    // EDI keeps the original flags; [ESP + 0x1c] is re-read as the caps.
    let clipping = if flags & 1 != 0 || caps & 1 != 0 {
        0
    } else {
        1
    };
    if renderer[0x33c / 4] != clipping {
        renderer[0x33c / 4] = clipping;
        globals.hresult = com.device_set_render_state(globals.device, 0x88, clipping);
    }
    let mode = renderer[0xf0 / 4] as i32;
    if (3..=6).contains(&mode) || (9..=11).contains(&mode) {
        // AND EAX, 0xf00; NEG EAX; SBB EAX, EAX; NEG EAX
        let coordinates = u32::from(fvf & 0xf00 != 0);
        if renderer[0x4b8 / 4] != coordinates {
            renderer[0x4b8 / 4] = coordinates;
            com.device_set_texture_stage_state(globals.device, 1, 0xb, coordinates);
        }
    }
    let device = globals.device;
    if index_count != 0 {
        let buffer = heap.word(vb.wrapping_add(VERTEX_BUFFER_D3D), 0x75a7);
        globals.hresult = com.device_draw_indexed_primitive_vb(
            heap,
            device,
            primitive,
            buffer,
            start,
            count,
            indices,
            index_count,
            0,
        );
    } else {
        let buffer = heap.word(vb.wrapping_add(VERTEX_BUFFER_D3D), 0x75ca);
        globals.hresult = com.device_draw_primitive_vb(device, primitive, buffer, start, count, 0);
    }
}
