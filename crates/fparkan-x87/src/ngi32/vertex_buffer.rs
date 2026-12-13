//! Ngi32.dll vertex buffer object (vtable 0x10031894, 0x20 bytes), the
//! renderer's CreateVertexBuffer 0x7c00 (vtable 0x315e0 slot +0x24) and the
//! device-reset helpers 0x11660 / 0x11680.
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//! The object is the heap block operator new returned:
//!
//! | offset | contents |
//! |---|---|
//! | +0x00 | vtable 0x10031894 |
//! | +0x04 | reference count (signed), 1 at construction |
//! | +0x08 | IDirect3DVertexBuffer7, 0 until created |
//! | +0x0c | vertex count |
//! | +0x10 | FVF |
//! | +0x14 | D3DVERTEXBUFFERDESC caps |
//! | +0x18 | outer object (the renderer), not AddRef'ed |
//! | +0x1c | next vertex buffer of the list at .data 0x3a494 |
//!
//! The vtable (.rdata 0x31894) has five slots: +0x00 QueryInterface 0x115c0,
//! +0x04 Release 0x11550, +0x08 Lock 0x11600, +0x0c Unlock 0x11630, +0x10
//! GetDesc 0x11640 (the word after them, 0x100117e0, is slot 0 of the
//! next vtable, 0x318a8). 0x11660 and 0x11680 are reached only by direct
//! calls.
//!
//! Every access goes through [`Heap`]; where the original reads an unmapped
//! address the port panics with the RVA of the faulting instruction.
//! Direct3D is reached through [`CtorCom`], [`DriverCom`] and
//! [`ResourceCom`]; no HRESULT is tested, each one only goes to .data
//! 0x3a464 (`Globals::hresult`) where the original stores it.

use super::construct::{interface, CtorCom};
use super::create::RENDERER_VTABLE;
use super::driver::{delete_block, new_block, DriverCom, Heap, HAL_DEVICE};
use super::render::{get_interface_7db0, Globals};
use super::resource::{ResourceCom, ResourceLists};

/// VA of the vertex buffer vtable (.rdata 0x31894).
pub const VERTEX_BUFFER_VTABLE: u32 = 0x1003_1894;
/// Size of the vertex buffer object (`operator new(0x20)` @0x7c55).
pub const VERTEX_BUFFER_BYTES: u32 = 0x20;
/// Byte offset of the reference count.
pub const VERTEX_BUFFER_REFS: u32 = 4;
/// Byte offset of the IDirect3DVertexBuffer7.
pub const VERTEX_BUFFER_D3D: u32 = 8;
/// Byte offset of the vertex count.
pub const VERTEX_BUFFER_COUNT: u32 = 0xc;
/// Byte offset of the FVF.
pub const VERTEX_BUFFER_FVF: u32 = 0x10;
/// Byte offset of the caps.
pub const VERTEX_BUFFER_CAPS: u32 = 0x14;
/// Byte offset of the outer object.
pub const VERTEX_BUFFER_OUTER: u32 = 0x18;
/// Byte offset of the next-buffer link.
pub const VERTEX_BUFFER_NEXT: u32 = 0x1c;

/// IID_IDirect3DRGBDevice, Ngi32.dll .rdata 0x31368.
pub const RGB_DEVICE: [u32; 4] = [0xa466_5c60, 0x11cf_2673, 0xaa00_1aa3, 0x5633_b900];

// REPE CMPSD with ECX = 4 at `rva`: the dwords at `guid` against `iid`, in
// order, stopping at the first that differs. Only the reads at `guid` can
// fault (the other operand is .rdata), so a GUID that runs into unmapped
// memory faults only when the dwords before the unmapped one are equal.
fn same_guid(heap: &Heap, guid: u32, iid: &[u32; 4], rva: u32) -> bool {
    for (k, &expected) in iid.iter().enumerate() {
        let at = guid.wrapping_add(4 * k as u32);
        let word = u32::from_le_bytes(std::array::from_fn(|i| {
            heap.byte(at.wrapping_add(i as u32), rva)
        }));
        if word != expected {
            return false;
        }
    }
    true
}

// Ngi32.dll RVA 0x7c00, renderer vtable slot +0x24, __stdcall (renderer,
// caps, fvf, count), RET 0x10. Adds D3DVBCAPS 0x10000 always and 0x800
// when the selected driver's device GUID (driver record word +0x14) is the
// RGB device, or the HAL device with FVF bit 1 set; then operator new(0x20),
// the constructor 0x11500 and the D3D buffer 0x11680. Returns the object,
// or 0 when operator new fails.
#[allow(clippy::too_many_arguments)]
pub fn create_vertex_buffer_7c00(
    lists: &mut ResourceLists,
    globals: &mut Globals,
    heap: &mut Heap,
    com: &mut (impl CtorCom + ResourceCom),
    renderer: u32,
    caps: u32,
    fvf: u32,
    count: u32,
) -> u32 {
    let guid = heap.word(globals.driver_ptr.wrapping_add(0x14), 0x7c05);
    let mut caps = caps | 0x1_0000;
    if same_guid(heap, guid, &RGB_DEVICE, 0x7c24) {
        caps |= 0x800;
    }
    if fvf & 2 != 0 && same_guid(heap, guid, &HAL_DEVICE, 0x7c49) {
        caps |= 0x800;
    }
    let block = new_block(heap, com, VERTEX_BUFFER_BYTES, 0x7c55);
    if block == 0 {
        return 0;
    }
    let this = construct_11500(lists, heap, block, caps, fvf, count, renderer);
    if this != 0 {
        create_11680(globals, heap, com, this);
    }
    this
}

// Ngi32.dll RVA 0x11500, __thiscall (ECX this; caps, fvf, count, outer),
// RET 0x10. The new buffer goes to the head of the list; returns `this`.
pub fn construct_11500(
    lists: &mut ResourceLists,
    heap: &mut Heap,
    this: u32,
    caps: u32,
    fvf: u32,
    count: u32,
    outer: u32,
) -> u32 {
    heap.set_word(this.wrapping_add(VERTEX_BUFFER_COUNT), count, 0x1150a);
    heap.set_word(this.wrapping_add(VERTEX_BUFFER_FVF), fvf, 0x11511);
    heap.set_word(this.wrapping_add(VERTEX_BUFFER_CAPS), caps, 0x11518);
    let head = lists.vertex_buffers;
    heap.set_word(this.wrapping_add(VERTEX_BUFFER_REFS), 1, 0x11521);
    heap.set_word(this.wrapping_add(VERTEX_BUFFER_D3D), 0, 0x11528);
    heap.set_word(this.wrapping_add(VERTEX_BUFFER_OUTER), outer, 0x1152f);
    heap.set_word(this, VERTEX_BUFFER_VTABLE, 0x11532);
    heap.set_word(this.wrapping_add(VERTEX_BUFFER_NEXT), head, 0x11538);
    lists.vertex_buffers = this;
    this
}

// Ngi32.dll RVA 0x11680, __fastcall (ECX this), RET. Without IDirectDraw7
// nothing happens. Otherwise GetDirect3D, then CreateVertexBuffer of
// {0x10, caps, fvf, count} into +8 with flags 0, then Release of the
// IDirect3D7. Original quirk: neither HRESULT is checked; a NULL IDirect3D7
// faults at 0x116d8. Returns EAX at RET: 0 without IDirectDraw7, else what
// IDirect3D7::Release returned.
pub fn create_11680(
    globals: &mut Globals,
    heap: &mut Heap,
    com: &mut (impl DriverCom + ResourceCom),
    this: u32,
) -> u32 {
    if globals.draw == 0 {
        return globals.draw;
    }
    let mut d3d = 0;
    let device = interface(globals.device, 0x116a1, "IDirect3DDevice7");
    let result = com.device_get_direct3d(device, &mut d3d);
    let fvf = heap.word(this.wrapping_add(VERTEX_BUFFER_FVF), 0x116a7);
    let count = heap.word(this.wrapping_add(VERTEX_BUFFER_COUNT), 0x116aa);
    globals.hresult = result;
    let caps = heap.word(this.wrapping_add(VERTEX_BUFFER_CAPS), 0x116b2);
    let desc = [0x10, caps, fvf, count];
    let created = interface(d3d, 0x116d8, "IDirect3D7");
    // The callee writes the new buffer to this + 8.
    let mut buffer = heap.word(this.wrapping_add(VERTEX_BUFFER_D3D), 0x116db);
    globals.hresult = com.d3d_create_vertex_buffer(created, &desc, &mut buffer, 0);
    heap.set_word(this.wrapping_add(VERTEX_BUFFER_D3D), buffer, 0x116db);
    if d3d != 0 {
        return com.d3d_release(d3d);
    }
    d3d
}

// Ngi32.dll RVA 0x11550, vtable slot +0x04, __fastcall (ECX this), RET.
// Returns the new count. At a count <= 0 the IDirect3DVertexBuffer7 is
// released and the object unlinked and deleted. Original quirk: the list
// walk has no NULL check, so an object missing from the list faults reading
// +0x1c of address 0 (at 0x11590 on an empty list, else 0x11599).
pub fn release_11550(
    lists: &mut ResourceLists,
    heap: &mut Heap,
    com: &mut impl CtorCom,
    this: u32,
) -> u32 {
    let count = heap
        .word(this.wrapping_add(VERTEX_BUFFER_REFS), 0x11553)
        .wrapping_sub(1);
    heap.set_word(this.wrapping_add(VERTEX_BUFFER_REFS), count, 0x1155c);
    if count as i32 > 0 {
        return count;
    }
    let buffer = heap.word(this.wrapping_add(VERTEX_BUFFER_D3D), 0x11561);
    heap.set_word(this, VERTEX_BUFFER_VTABLE, 0x11566);
    if buffer != 0 {
        com.vertex_buffer_release(buffer);
        heap.set_word(this.wrapping_add(VERTEX_BUFFER_D3D), 0, 0x11574);
    }
    let head = lists.vertex_buffers;
    if head == this {
        lists.vertex_buffers = heap.word(this.wrapping_add(VERTEX_BUFFER_NEXT), 0x11585);
    } else {
        let mut ecx = head;
        let mut eax = heap.word(ecx.wrapping_add(VERTEX_BUFFER_NEXT), 0x11590);
        if eax != this {
            loop {
                ecx = eax;
                eax = heap.word(ecx.wrapping_add(VERTEX_BUFFER_NEXT), 0x11599);
                if eax == this {
                    break;
                }
            }
        }
        let next = heap.word(this.wrapping_add(VERTEX_BUFFER_NEXT), 0x115a0);
        heap.set_word(ecx.wrapping_add(VERTEX_BUFFER_NEXT), next, 0x115a3);
    }
    heap.set_word(this.wrapping_add(VERTEX_BUFFER_NEXT), 0, 0x115a7);
    delete_block(heap, com, this, 0x115ae);
    count
}

// Ngi32.dll RVA 0x115c0, vtable slot +0x00, __fastcall (ECX this, EDX id;
// out), RET 4. Ids 0x10d and 0 give the buffer itself (1, no AddRef); any
// other id goes to slot 0 of the outer object at +0x18 (0x7db0 for the
// renderer vtable 0x100315e0), or gives 0 without an outer object.
pub fn query_interface_115c0(heap: &Heap, this: u32, id: u32, out: &mut u32) -> u32 {
    if id == 0x10d || id == 0 {
        *out = this;
        return 1;
    }
    let outer = heap.word(this.wrapping_add(VERTEX_BUFFER_OUTER), 0x115cc);
    if outer == 0 {
        return 0;
    }
    let vtable = heap.word(outer, 0x115d8);
    if vtable != RENDERER_VTABLE {
        panic!(
            "Ngi32.dll RVA 0x115e0: call through slot 0 of vtable {vtable:#x}, \
             not the renderer's"
        );
    }
    get_interface_7db0(outer, id, out)
}

// Ngi32.dll RVA 0x11600, vtable slot +0x08, __fastcall (ECX this, EDX
// flags), RET. IDirect3DVertexBuffer7::Lock(flags | 0x21, &data, NULL);
// returns the data pointer, 0 unless Lock wrote it. A NULL buffer faults at
// 0x11618.
pub fn lock_11600(
    globals: &mut Globals,
    heap: &Heap,
    com: &mut impl ResourceCom,
    this: u32,
    flags: u32,
) -> u32 {
    let buffer = heap.word(this.wrapping_add(VERTEX_BUFFER_D3D), 0x11601);
    let flags = flags | 0x21;
    let mut data = 0;
    let buffer = interface(buffer, 0x11618, "IDirect3DVertexBuffer7");
    globals.hresult = com.vertex_buffer_lock(buffer, flags, &mut data, 0);
    data
}

// Ngi32.dll RVA 0x11630, vtable slot +0x0c, __fastcall (ECX this), RET.
// IDirect3DVertexBuffer7::Unlock; EAX at RET is its HRESULT. A NULL buffer
// faults at 0x11633.
pub fn unlock_11630(
    globals: &mut Globals,
    heap: &Heap,
    com: &mut impl ResourceCom,
    this: u32,
) -> u32 {
    let buffer = heap.word(this.wrapping_add(VERTEX_BUFFER_D3D), 0x11630);
    let buffer = interface(buffer, 0x11633, "IDirect3DVertexBuffer7");
    globals.hresult = com.vertex_buffer_unlock(buffer);
    globals.hresult
}

// Ngi32.dll RVA 0x11640, vtable slot +0x10, __fastcall (ECX this, EDX
// caps_out; fvf_out), RET 4. Each non-NULL out gets its field; returns the
// vertex count.
pub fn get_desc_11640(
    heap: &Heap,
    this: u32,
    caps_out: Option<&mut u32>,
    fvf_out: Option<&mut u32>,
) -> u32 {
    if let Some(caps_out) = caps_out {
        *caps_out = heap.word(this.wrapping_add(VERTEX_BUFFER_CAPS), 0x11644);
    }
    if let Some(fvf_out) = fvf_out {
        *fvf_out = heap.word(this.wrapping_add(VERTEX_BUFFER_FVF), 0x11651);
    }
    heap.word(this.wrapping_add(VERTEX_BUFFER_COUNT), 0x11656)
}

// Ngi32.dll RVA 0x11660, __fastcall (ECX this), RET, called by the device
// reset 0x84c0 for every buffer of the list: releases the
// IDirect3DVertexBuffer7 and clears +8. EAX at RET: 0 without a buffer,
// else what Release returned.
pub fn drop_buffer_11660(heap: &mut Heap, com: &mut impl CtorCom, this: u32) -> u32 {
    let buffer = heap.word(this.wrapping_add(VERTEX_BUFFER_D3D), 0x11663);
    if buffer == 0 {
        return buffer;
    }
    let eax = com.vertex_buffer_release(buffer);
    heap.set_word(this.wrapping_add(VERTEX_BUFFER_D3D), 0, 0x11670);
    eax
}
