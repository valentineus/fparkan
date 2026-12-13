//! Ngi32.dll creation and release of the renderer object: niCreate3DRender
//! 0x5660, the constructor 0x5e10, Release 0x7d80 (vtable slot +0x04) and its
//! destructor body 0x6580 with the device teardown 0x9160.
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//! The object is the 0x8cc-byte block operator new returned; it lives in
//! [`Heap`] at that address. The constructor and the destructor body work on
//! a [`Renderer`] copy of the block, which the callers read from and write
//! back to the heap. Win32, the CRT heap, DirectDraw 7 and Direct3D 7 are
//! reached through [`CtorCom`]; nothing in the chain checks an HRESULT. Where
//! the original dereferences a null pointer or an unmapped address the port
//! panics with the RVA of the faulting instruction.

use super::construct::{
    aligned_free_2b50, aligned_malloc_2a10, blend_table_6880, byte, create_device_8e70,
    create_surfaces_8c50, create_z_buffer_9010, free_block, interface, read_registry_2b70,
    set_byte, set_viewport_6620, CtorCom, CtorData, ALIGNED_BLOCK, DISABLE_D3D_CALLS,
    DISABLE_MULTITEXTURING,
};
use super::driver::{
    delete_block, enum_driver_4c70, enum_driver_a_53f0, new_block, Drivers, Heap, ENUM_DRIVER,
    ENUM_DRIVER_A, HAL_DEVICE, HARDWARE_FILTER, IID_DIRECT_DRAW7, SOFTWARE_FILTER,
};
use super::render::{Globals, Renderer};
use super::technique::{resync_states_6be0, select_techniques_6940};
use super::texture::{add_ref, Texture};
use crate::X87Stack;

/// VA of the renderer vtable (.rdata 0x315e0).
pub const RENDERER_VTABLE: u32 = 0x1003_15e0;
/// Size of the renderer object (`operator new(0x8cc)` @0x58b2).
pub const RENDERER_BYTES: u32 = 0x8cc;

/// The renderer object at `this` in the heap; `rva` is the reading instruction.
pub fn load_renderer(heap: &Heap, this: u32, rva: u32) -> Renderer {
    std::array::from_fn(|k| heap.word(this.wrapping_add(k as u32 * 4), rva))
}

/// The renderer object at `this` (a 0x233-word heap block that starts there).
///
/// Panics if no block starts at `this` or the block is not 0x233 words.
pub fn renderer_ref(heap: &Heap, this: u32) -> &Renderer {
    let block = heap
        .blocks
        .get(&this)
        .unwrap_or_else(|| panic!("Ngi32.dll renderer: no heap block at {this:#x}"));
    <&Renderer>::try_from(block.as_slice()).unwrap_or_else(|_| {
        panic!(
            "Ngi32.dll renderer: the heap block at {this:#x} is {:#x} words, not {:#x}",
            block.len(),
            RENDERER_BYTES / 4
        )
    })
}

/// The renderer object at `this` (a 0x233-word heap block that starts there),
/// for writing.
///
/// Panics if no block starts at `this` or the block is not 0x233 words.
pub fn renderer_mut(heap: &mut Heap, this: u32) -> &mut Renderer {
    let block = heap
        .blocks
        .get_mut(&this)
        .unwrap_or_else(|| panic!("Ngi32.dll renderer: no heap block at {this:#x}"));
    let words = block.len();
    <&mut Renderer>::try_from(block.as_mut_slice()).unwrap_or_else(|_| {
        panic!(
            "Ngi32.dll renderer: the heap block at {this:#x} is {words:#x} words, not {:#x}",
            RENDERER_BYTES / 4
        )
    })
}

/// Writes the renderer object back to the heap block at `this`.
pub fn store_renderer(heap: &mut Heap, this: u32, renderer: &Renderer, rva: u32) {
    for (k, &word) in renderer.iter().enumerate() {
        heap.set_word(this.wrapping_add(k as u32 * 4), word, rva);
    }
}

// CALL 0x10005e10 on the block at `this`.
#[allow(clippy::too_many_arguments)]
fn construct_at(
    globals: &mut Globals,
    drivers: &Drivers,
    data: &mut CtorData,
    heap: &mut Heap,
    com: &mut impl CtorCom,
    mxcsr: &mut u32,
    x87: &mut X87Stack,
    this: u32,
    args: [u32; 5],
    rva: u32,
) -> u32 {
    let mut renderer = load_renderer(heap, this, rva);
    let [width, height, bpp, flags, window] = args;
    let eax = construct_5e10(
        &mut renderer,
        globals,
        drivers,
        data,
        heap,
        com,
        this,
        mxcsr,
        x87,
        width,
        height,
        bpp,
        flags,
        window,
    );
    store_renderer(heap, this, &renderer, rva);
    eax
}

// Ngi32.dll RVA 0x5660 (niCreate3DRender), __stdcall (width, height, bpp,
// flags, hwnd), RET 0x14. Flags: 2 = software device, 0x10 = windowed (then
// the desktop size and depth replace the arguments and must be one of the
// driver's display modes). `mxcsr` is the SSE control word the FastProc of
// the constructor sees, `x87` the FPU state the projection 0x7030 leaves.
#[allow(clippy::too_many_arguments)]
pub fn create_3d_render_5660(
    globals: &mut Globals,
    drivers: &mut Drivers,
    data: &mut CtorData,
    heap: &mut Heap,
    com: &mut impl CtorCom,
    mxcsr: &mut u32,
    x87: &mut X87Stack,
    width: u32,
    height: u32,
    bpp: u32,
    flags: u32,
    window: u32,
) -> u32 {
    read_registry_2b70(data, drivers, com, 0);
    // EBX and, after 0x5827, the argument slot.
    let mut flags = flags;
    let software = flags & 2;
    if software != 0 {
        if drivers.software == 0 {
            let mut eax = window;
            if eax == 0 {
                eax = com.get_active_window();
            }
            globals.window = eax;
            if drivers.software == 0 {
                drivers.filter = SOFTWARE_FILTER;
                if drivers.enumerate != 0 {
                    com.direct_draw_enumerate(
                        ENUM_DRIVER_A,
                        0,
                        &mut |com, guid, guid_data, description, name, context| {
                            enum_driver_a_53f0(
                                globals,
                                drivers,
                                heap,
                                com,
                                guid,
                                guid_data,
                                description,
                                name,
                                context,
                            )
                        },
                    );
                }
            }
            globals.draw = 0;
            drivers.filter = 0;
            globals.window = 0;
            if drivers.software == 0 {
                return 0;
            }
        }
    } else if drivers.hardware == 0 {
        let mut eax = window;
        if eax == 0 {
            eax = com.get_active_window();
        }
        globals.window = eax;
        if drivers.hardware == 0 {
            drivers.count = 0;
            drivers.filter = HARDWARE_FILTER;
            if drivers.enumerate_ex != 0 {
                com.direct_draw_enumerate_ex(
                    ENUM_DRIVER,
                    0,
                    5,
                    &mut |com, guid, guid_data, description, name, context, monitor| {
                        enum_driver_4c70(
                            globals,
                            drivers,
                            heap,
                            com,
                            guid,
                            guid_data,
                            description,
                            name,
                            context,
                            monitor,
                        )
                    },
                );
            } else if drivers.enumerate != 0 {
                com.direct_draw_enumerate(
                    ENUM_DRIVER_A,
                    0,
                    &mut |com, guid, guid_data, description, name, context| {
                        enum_driver_a_53f0(
                            globals,
                            drivers,
                            heap,
                            com,
                            guid,
                            guid_data,
                            description,
                            name,
                            context,
                        )
                    },
                );
            }
        }
        globals.draw = 0;
        drivers.filter = 0;
        globals.window = 0;
        if drivers.hardware == 0 {
            return 0;
        }
    }

    // 0x5762: the local result.
    let result = 0;
    let existing = drivers.renderer;
    if existing != 0 {
        // CALL [vtable + 8]: slot +8 of the renderer vtable 0x100315e0 is
        // AddRef 0x10180 (`texture::add_ref`). Only 0x5660 stores 0x3a460,
        // always an object 0x5e10 built (0x6580 writes the same vtable back),
        // so the port resolves the call statically. Temporary: the panic for
        // another vtable stands in for a dispatch the port does not model yet
        // and is listed in the open items of docs/reference/render-device.md.
        let vtable = heap.word(existing, 0x5770);
        if vtable != RENDERER_VTABLE {
            panic!("Ngi32.dll RVA 0x5776: object {existing:#x} has vtable {vtable:#x}");
        }
        let mut head: Texture =
            std::array::from_fn(|k| heap.word(existing.wrapping_add(k as u32 * 4), 0x5776));
        add_ref(&mut head);
        heap.set_word(existing.wrapping_add(4), head[1], 0x5776);
        return existing;
    }
    let mut record = if software != 0 {
        drivers.software
    } else {
        drivers.hardware
    };
    if software == 0 {
        let mut n = drivers.selected;
        if n == -1 {
            n = if drivers.use_first_card != 0 {
                0
            } else {
                drivers.count.wrapping_sub(1)
            };
        }
        if n > 0 {
            loop {
                n -= 1;
                record = heap.word(record.wrapping_add(0x518), 0x57b8);
                if n == 0 {
                    break;
                }
            }
        }
    }
    globals.driver_ptr = record;
    if data.dispatch[DISABLE_D3D_CALLS] != 0 {
        let block = new_block(heap, com, RENDERER_BYTES, 0x57d2);
        let renderer = if block != 0 {
            let args = [width, height, bpp, flags, window];
            construct_at(
                globals, drivers, data, heap, com, mxcsr, x87, block, args, 0x57f5,
            )
        } else {
            0
        };
        drivers.renderer = renderer;
        return renderer;
    }
    if flags & 0x10 != 0 && heap.word(record.wrapping_add(0x508), 0x581f) == 0 {
        flags &= !0x10;
    }
    let (w, h, depth);
    if flags & 0x10 != 0 {
        w = com.get_system_metrics(0);
        h = com.get_system_metrics(1);
        let dc = com.get_dc(window);
        depth = com.get_device_caps(dc, 12);
        com.release_dc(window, dc);
    } else {
        depth = bpp;
        h = height;
        w = width;
    }
    let mut mode = heap.word(globals.driver_ptr.wrapping_add(0x514), 0x587e);
    if mode == 0 {
        return result;
    }
    loop {
        if w == heap.word(mode.wrapping_add(0xc), 0x5888)
            && h == heap.word(mode.wrapping_add(8), 0x588d)
            && depth == heap.word(mode.wrapping_add(0x54), 0x5892)
        {
            break;
        }
        mode = heap.word(mode.wrapping_add(0x80), 0x5897);
        if mode == 0 {
            return result;
        }
    }
    let block = new_block(heap, com, RENDERER_BYTES, 0x58b2);
    let renderer = if block != 0 {
        let args = [w, h, depth, flags, window];
        construct_at(
            globals, drivers, data, heap, com, mxcsr, x87, block, args, 0x58cd,
        )
    } else {
        0
    };
    drivers.renderer = renderer;
    renderer
}

// Ngi32.dll RVA 0x5e10, __thiscall (ECX this; width, height, bpp, flags,
// hwnd), RET 0x14; returns `this`. `this` is the VA of `renderer`. Original
// quirks: word 11 of the camera basis (and the world matrix +0x7f4..,
// the UV transforms +0x8a8.. and the TSS slots of type 0) are never written;
// a failed DirectDrawCreateEx is not noticed (0x6620 then faults).
#[allow(clippy::too_many_arguments)]
pub fn construct_5e10(
    renderer: &mut Renderer,
    globals: &mut Globals,
    drivers: &Drivers,
    data: &mut CtorData,
    heap: &mut Heap,
    com: &mut impl CtorCom,
    this: u32,
    mxcsr: &mut u32,
    x87: &mut X87Stack,
    width: u32,
    height: u32,
    bpp: u32,
    flags: u32,
    window: u32,
) -> u32 {
    renderer[0x28 / 4] = width;
    renderer[0x34 / 4] = 0x3f80_0000;
    renderer[0x38 / 4] = 0x3f80_0000;
    renderer[0x50 / 4] = 0x3f80_0000;
    renderer[0x54 / 4] = 0x3f80_0000;
    renderer[0x2c / 4] = height;
    renderer[0x60 / 4] = bpp;
    renderer[0x64 / 4] = flags;
    renderer[0x04 / 4] = 1;
    renderer[0x08 / 4] = 0;
    renderer[0x0c / 4] = 0;
    renderer[0x10 / 4] = 0;
    renderer[0x14 / 4] = 0;
    renderer[0x30 / 4] = 0;
    renderer[0x3c / 4] = 0x42c8_0000;
    renderer[0x40 / 4] = 0;
    renderer[0x44 / 4] = 0;
    renderer[0x48 / 4] = 0;
    renderer[0x4c / 4] = 0;
    renderer[0x58 / 4] = 0x3c23_d70a;
    renderer[0x5c / 4] = 0;
    renderer[0x78 / 4] = 0;
    renderer[0xf0 / 4] = 0;
    renderer[0xf4 / 4] = 0;
    set_byte(renderer, 0x118, 1);
    set_byte(renderer, 0x119, 0);
    set_byte(renderer, 0x11a, 0);
    set_byte(renderer, 0x11b, 0);
    renderer[0x7f0 / 4] = this.wrapping_add(0x800) & 0xffff_fff0;
    renderer[0x840 / 4] = this.wrapping_add(0x850) & 0xffff_fff0;
    renderer[0x890 / 4] = 0;
    renderer[0x894 / 4] = 0;
    renderer[0x898 / 4] = 0;
    renderer[0x89c / 4] = 0;
    renderer[0x8a0 / 4] = 0;
    renderer[0x8a4 / 4] = 0;
    renderer[0x8c8 / 4] = 0x3a80_0000;
    renderer[0] = RENDERER_VTABLE;
    // Six vertex-buffer slots of 0x1c bytes from +0x748.
    for k in 0..6 {
        let base = (0x748 + 0x1c * k) / 4;
        renderer[base + 1] = 0x10;
        renderer[base + 2] = 0x1_0000;
        renderer[base + 4] = 0;
        renderer[base + 6] = 0;
        renderer[base] = 0;
    }
    renderer[0x7b0 / 4] = 0x28;
    renderer[0x7e8 / 4] = 0x28;
    let driver = globals.driver_ptr;
    let guid = heap.word(driver.wrapping_add(0x14), 0x5f37);
    renderer[0x794 / 4] = 0x20;
    renderer[0x7cc / 4] = 0x20;
    // REPE CMPSD with IID_IDirect3DHALDevice (.rdata 0x31378): stops at the
    // first different dword.
    let mut hal = true;
    for (k, &word) in HAL_DEVICE.iter().enumerate() {
        if heap.word(guid.wrapping_add(k as u32 * 4), 0x5f52) != word {
            hal = false;
            break;
        }
    }
    renderer[0x754 / 4] = 0x1c2;
    renderer[0x75c / 4] = 0x1c;
    renderer[0x770 / 4] = 0x2c2;
    renderer[0x778 / 4] = 0x24;
    renderer[0x78c / 4] = 0x1c4;
    renderer[0x7a8 / 4] = 0x2c4;
    renderer[0x7c4 / 4] = 0x112;
    renderer[0x7e0 / 4] = 0x212;
    if hal {
        renderer[0x750 / 4] |= 0x800;
        renderer[0x76c / 4] |= 0x800;
        renderer[0x7c0 / 4] |= 0x800;
        renderer[0x7dc / 4] |= 0x800;
    }
    // Camera basis at [+0x840]: identity without word 11.
    let basis = renderer[0x840 / 4].wrapping_sub(this);
    for (k, value) in [
        (15, 0x3f80_0000),
        (5, 0x3f80_0000),
        (0, 0x3f80_0000),
        (3, 0),
        (2, 0),
        (1, 0),
        (7, 0),
        (6, 0),
        (4, 0),
        (10, 0),
        (9, 0),
        (8, 0),
        (14, 0),
        (13, 0),
        (12, 0),
    ] {
        let offset = basis.wrapping_add(4 * k);
        *renderer
            .get_mut((offset / 4) as usize)
            .unwrap_or_else(|| panic!("Ngi32.dll RVA 0x5fee: basis outside the object")) = value;
    }
    renderer[0x74 / 4] = 0;
    renderer[0x70 / 4] = 0;
    renderer[0x6c / 4] = 0;
    renderer[0x68 / 4] = 0;
    globals.window = window;
    let block = aligned_malloc_2a10(data, heap, com, 0x800, 0x10);
    data.dispatch[ALIGNED_BLOCK] = block;
    for k in 0..0x200 {
        heap.set_word(block.wrapping_add(k * 4), 0, 0x6049);
    }
    renderer[0x110 / 4] = (!flags >> 1) & 1;
    renderer[0x114 / 4] = (flags >> 4) & 1;
    renderer[0x11c / 4..0x11c / 4 + 0xc3].fill(0);

    // Render-state cache +0x11c + 4 * state and unmanaged-state bytes
    // +0x38c + state, in the order of 0x6086..0x644d.
    let eax = 0;
    let ebx = 1;
    let bl = 1;
    let mut ecx = renderer[0x110 / 4];
    let edx = 2;
    let edi = 4;
    let mut esi = 0x3f80_0000;
    for offset in 0x38c..=0x38d {
        set_byte(renderer, offset, bl);
    }
    renderer[0x124 / 4] = eax;
    set_byte(renderer, 0x38f, bl);
    renderer[0x12c / 4] = ecx;
    for offset in 0x391..=0x392 {
        set_byte(renderer, offset, bl);
    }
    renderer[0x138 / 4] = ebx;
    renderer[0x13c / 4] = 3;
    renderer[0x140 / 4] = edx;
    for offset in 0x396..=0x399 {
        set_byte(renderer, offset, bl);
    }
    renderer[0x154 / 4] = ebx;
    renderer[0x158 / 4] = ebx;
    renderer[0x15c / 4] = eax;
    for offset in 0x39d..=0x39e {
        set_byte(renderer, offset, bl);
    }
    renderer[0x168 / 4] = edx;
    renderer[0x16c / 4] = ebx;
    set_byte(renderer, 0x3a1, bl);
    renderer[0x174 / 4] = ebx;
    renderer[0x178 / 4] = edi;
    renderer[0x17c / 4] = ebx;
    renderer[0x180 / 4] = 7;
    renderer[0x184 / 4] = ecx;
    renderer[0x188 / 4] = eax;
    renderer[0x18c / 4] = eax;
    renderer[0x190 / 4] = ebx;
    for offset in 0x3aa..=0x3ad {
        set_byte(renderer, offset, bl);
    }
    renderer[0x1a4 / 4] = eax;
    renderer[0x1a8 / 4] = eax;
    ecx = esi;
    renderer[0x1ac / 4] = ecx;
    renderer[0x1b0 / 4] = 0x42c8_0000;
    renderer[0x1b4 / 4] = ecx;
    set_byte(renderer, 0x3b3, bl);
    renderer[0x1bc / 4] = eax;
    for offset in 0x3b5..=0x3bb {
        set_byte(renderer, offset, bl);
    }
    renderer[0x1dc / 4] = eax;
    for offset in 0x3bd..=0x3bf {
        set_byte(renderer, offset, bl);
    }
    renderer[0x1ec / 4] = eax;
    renderer[0x1f0 / 4] = ebx;
    renderer[0x1f4 / 4] = ebx;
    renderer[0x1f8 / 4] = ebx;
    esi = 8;
    renderer[0x1fc / 4] = esi;
    renderer[0x200 / 4] = eax;
    ecx = 0xffff_ffff;
    renderer[0x204 / 4] = ecx;
    renderer[0x208 / 4] = ecx;
    renderer[0x20c / 4] = eax;
    for offset in 0x3c9..=0x40b {
        set_byte(renderer, offset, bl);
    }
    for offset in (0x31c..=0x338).step_by(4) {
        renderer[offset / 4] = eax;
    }
    let driver = globals.driver_ptr;
    renderer[0x33c / 4] = ebx;
    for offset in (0x340..=0x36c).step_by(4) {
        renderer[offset / 4] = eax;
    }
    renderer[0x370 / 4] = ebx;
    let stages = heap.word(driver.wrapping_add(0x4d0), 0x6428) & 0xffff;
    renderer[0x374 / 4] = ebx;
    renderer[0x378 / 4] = eax;
    renderer[0x37c / 4] = eax;
    renderer[0x380 / 4] = ebx;
    renderer[0x384 / 4] = ebx;
    renderer[0x388 / 4] = ebx;

    renderer[0x7c / 4] = stages;
    if heap.word(driver.wrapping_add(0x50c), 0x6456) == edi {
        renderer[0x7c / 4] = esi;
    }
    if data.dispatch[DISABLE_MULTITEXTURING] != 0 {
        renderer[0x7c / 4] = ebx;
    }
    if drivers.chips[0] != 0 {
        renderer[0x7c / 4] = ebx;
    }
    if drivers.chips[1] != 0 {
        renderer[0x7c / 4] = ebx;
    }

    // Filter rows .data 0x36da0: ok = the driver can filter that way.
    for row in 0..9 {
        let [mag, min, mip, _] = data.filter_rows[row];
        let mut ok = ebx;
        if mag == 2 {
            if heap.word(driver.wrapping_add(0x478), 0x64ab) & 0x0200_0000 == 0 {
                ok = 0;
            }
        } else if mag == 5 && heap.word(driver.wrapping_add(0x478), 0x649f) & 0x0400_0000 == 0 {
            ok = 0;
        }
        if min == 2 {
            if heap.word(driver.wrapping_add(0x478), 0x64ce) & 0x200 == 0 {
                ok = 0;
            }
        } else if min == 3 && heap.word(driver.wrapping_add(0x478), 0x64c3) & 0x400 == 0 {
            ok = 0;
        }
        if mip == 2 {
            if heap.word(driver.wrapping_add(0x478), 0x64f2) & 0x1_0000 == 0 {
                ok = 0;
            }
        } else if mip == 3 && heap.word(driver.wrapping_add(0x478), 0x64e6) & 0x2_0000 == 0 {
            ok = 0;
        }
        data.filter_rows[row][3] = ok;
    }

    if data.dispatch[DISABLE_D3D_CALLS] != 0 {
        return this;
    }
    let create = drivers.create_ex;
    globals.draw = 0;
    globals.device = 0;
    if create == 0 {
        return this;
    }
    let guid = heap.word(driver.wrapping_add(0x10), 0x652a);
    let hr = com.direct_draw_create_ex(guid, &mut globals.draw, &IID_DIRECT_DRAW7, 0);
    globals.hresult = hr;
    set_viewport_6620(renderer, globals, com);
    create_surfaces_8c50(renderer, globals, com);
    create_device_8e70(renderer, globals, data, heap, com, this, mxcsr, x87);
    create_z_buffer_9010(renderer, globals, heap, com);
    select_techniques_6940(renderer, globals, data, heap, com);
    blend_table_6880(renderer, globals, heap);
    resync_states_6be0(renderer, globals, com, this);
    this
}

// Ngi32.dll RVA 0x7d80, __thiscall (ECX this), RET; vtable slot +0x04
// (Release). Returns the new reference count.
pub fn release_7d80(
    globals: &mut Globals,
    drivers: &mut Drivers,
    data: &mut CtorData,
    heap: &mut Heap,
    com: &mut impl CtorCom,
    this: u32,
) -> u32 {
    let count = heap.word(this.wrapping_add(4), 0x7d83).wrapping_sub(1);
    heap.set_word(this.wrapping_add(4), count, 0x7d8c);
    if count as i32 <= 0 {
        let mut renderer = load_renderer(heap, this, 0x7d93);
        destroy_6580(&mut renderer, globals, drivers, data, heap, com);
        store_renderer(heap, this, &renderer, 0x7d93);
        delete_block(heap, com, this, 0x7d99);
        drivers.renderer = 0;
    }
    count
}

// Ngi32.dll RVA 0x6580, __fastcall (ECX this). Destructor body: frees the
// two aligned blocks +0x898 and +0x8a0, the device objects (unless
// DisableD3DCalls), IDirectDraw7, the block .data 0x3a198 and the mode
// array .data 0x3a498.
pub fn destroy_6580(
    renderer: &mut Renderer,
    globals: &mut Globals,
    drivers: &mut Drivers,
    data: &mut CtorData,
    heap: &mut Heap,
    com: &mut impl CtorCom,
) {
    let first = renderer[0x898 / 4];
    renderer[0] = RENDERER_VTABLE;
    if first != 0 {
        let raw = heap.word(first.wrapping_sub(4), 0x6596);
        free_block(heap, com, raw, 0x659a);
        renderer[0x898 / 4] = 0;
    }
    let second = renderer[0x8a0 / 4];
    if second != 0 {
        let raw = heap.word(second.wrapping_sub(4), 0x65b2);
        free_block(heap, com, raw, 0x65b6);
        renderer[0x8a0 / 4] = 0;
    }
    if data.dispatch[DISABLE_D3D_CALLS] == 0 {
        release_device_9160(renderer, globals, com);
    }
    let draw = globals.draw;
    if draw != 0 {
        com.draw_release(draw);
        globals.draw = 0;
    }
    let block = data.dispatch[ALIGNED_BLOCK];
    if block != 0 {
        aligned_free_2b50(heap, com, block);
        data.dispatch[ALIGNED_BLOCK] = 0;
    }
    delete_block(heap, com, drivers.modes, 0x6603);
    drivers.modes = 0;
}

// Ngi32.dll RVA 0x9160, __fastcall (ECX this). Original quirks: the state
// blocks are deleted and their handles cleared, but the technique pointers
// +0x80..+0xb4 stay; RestoreDisplayMode does not clear byte +0x11b.
//
// The texture slots +0x74..+0x68 are released through vtable slot +0x04,
// which for both texture classes (vtables 0x100317dc, 0x10031818) is the
// engine Release 0x10120 (`texture::release`). The port cannot call it here
// yet: the texture objects are not in [`Heap`] (the stage code keeps them in
// a separate table by handle) and the deleting destructors it reaches through
// slot +0x38 (0xf460, 0x103b0) are not ported. `texture_release_stand_in` is a
// temporary stand-in for that call; it must be replaced by 0x10120 before
// 0x9160 becomes verified.
pub fn release_device_9160(renderer: &mut Renderer, globals: &mut Globals, com: &mut impl CtorCom) {
    for offset in [0x74, 0x70, 0x6c, 0x68] {
        let texture = renderer[offset / 4];
        if texture != 0 {
            com.texture_release_stand_in(texture);
            renderer[offset / 4] = 0;
        }
    }
    for technique in 0..14 {
        if renderer[0x80 / 4 + technique] != 0 {
            let handle = renderer[0xb8 / 4 + technique];
            let device = interface(globals.device, 0x91bc, "IDirect3DDevice7");
            let hr = com.device_delete_state_block(device, handle);
            globals.hresult = hr;
            renderer[0xb8 / 4 + technique] = 0;
        }
    }
    let device = globals.device;
    if device != 0 {
        com.device_release(device);
        globals.device = 0;
    }
    let z = renderer[0x08 / 4];
    if z != 0 {
        let back = interface(renderer[0x10 / 4], 0x91f2, "back buffer");
        com.surface_delete_attached(back, 0, z);
        com.surface_release(z);
        renderer[0x08 / 4] = 0;
    }
    let back = renderer[0x10 / 4];
    if back != 0 {
        com.surface_release(back);
        renderer[0x10 / 4] = 0;
    }
    let primary = renderer[0x0c / 4];
    if primary != 0 {
        com.surface_release(primary);
        renderer[0x0c / 4] = 0;
    }
    for k in 0..6 {
        let base = (0x748 + 0x1c * k) / 4;
        let buffer = renderer[base];
        renderer[base + 6] = 0;
        renderer[base + 4] = 0;
        if buffer != 0 {
            com.vertex_buffer_release(buffer);
            renderer[base] = 0;
        }
    }
    let d3d = renderer[0x14 / 4];
    if d3d != 0 {
        com.d3d_release(d3d);
        renderer[0x14 / 4] = 0;
    }
    let draw = globals.draw;
    if draw == 0 {
        return;
    }
    if byte(renderer, 0x11b) != 0 {
        let hr = com.draw_restore_display_mode(draw);
        globals.hresult = hr;
    }
    if renderer[0x114 / 4] == 0 {
        let draw = globals.draw;
        let hr = com.draw_set_cooperative_level(draw, globals.window, 8);
        globals.hresult = hr;
    }
}
