//! Ngi32.dll renderer methods (vtable RVA 0x315e0) that create no objects.
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//! DirectDraw, Direct3D and Win32 are reached through [`Com`], which receives
//! the same arguments in the same order as the original calls. Addresses are
//! opaque handles: `this` is the renderer VA, `Globals::driver_ptr` the word at
//! .data 0x3a478, and in-object pointers hold `this + offset`.
//!
//! Crash branches of the original (a null driver record, RestoreAllSurfaces on
//! a null IDirectDraw7, reads outside the renderer) panic with the RVA.

use super::construct::{same_guid, FormatTable};
use super::driver::Heap;
use crate::X87Stack;

/// Ngi32.dll renderer object (vtable RVA 0x315e0), 0x8cc bytes as words.
pub type Renderer = [u32; 0x8cc / 4];

/// Ngi32.dll .data words read or written by the renderer methods.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Globals {
    /// 0x3a464, last HRESULT.
    pub hresult: u32,
    /// 0x3a478, address of the driver record (0 = none selected), a
    /// 0x51c-byte heap block (D3DDEVICEDESC7 at +0x418).
    pub driver_ptr: u32,
    /// 0x3a480, IDirectDraw7 handle, 0 = null.
    pub draw: u32,
    /// 0x3a488, IDirect3DDevice7 handle, 0 = null.
    pub device: u32,
    /// 0x3a49c, HWND.
    pub window: u32,
}

/// DirectDraw 7, Direct3D 7 and Win32 calls made by the renderer methods.
/// Handles are opaque; HRESULTs are returned as raw dwords.
pub trait Com {
    /// IDirectDraw7::FlipToGDISurface (+0x28).
    fn draw_flip_to_gdi(&mut self, draw: u32) -> u32;
    /// IDirectDraw7::RestoreAllSurfaces (+0x64).
    fn draw_restore_all(&mut self, draw: u32) -> u32;
    /// IDirectDrawSurface7::Blt (+0x14).
    fn surface_blt(
        &mut self,
        surface: u32,
        dst: Option<[i32; 4]>,
        src: u32,
        src_rect: Option<[i32; 4]>,
        flags: u32,
        fx: u32,
    ) -> u32;
    /// IDirectDrawSurface7::BltFast (+0x1c).
    fn surface_blt_fast(
        &mut self,
        surface: u32,
        x: u32,
        y: u32,
        src: u32,
        src_rect: Option<[i32; 4]>,
        flags: u32,
    ) -> u32;
    /// IDirectDrawSurface7::Flip (+0x2c).
    fn surface_flip(&mut self, surface: u32, target: u32, flags: u32) -> u32;
    /// IDirectDrawSurface7::GetFlipStatus (+0x48).
    fn surface_flip_status(&mut self, surface: u32, flags: u32) -> u32;
    /// IDirectDrawSurface7::IsLost (+0x60).
    fn surface_is_lost(&mut self, surface: u32) -> u32;
    /// IDirect3DDevice7::BeginScene (+0x14).
    fn device_begin_scene(&mut self, device: u32) -> u32;
    /// IDirect3DDevice7::EndScene (+0x18).
    fn device_end_scene(&mut self, device: u32) -> u32;
    /// IDirect3DDevice7::Clear (+0x28). `z` is the f32 bits of dvZ.
    #[allow(clippy::too_many_arguments)]
    fn device_clear(
        &mut self,
        device: u32,
        count: u32,
        rect: Option<[i32; 4]>,
        flags: u32,
        color: u32,
        z: u32,
        stencil: u32,
    ) -> u32;
    /// IDirect3DDevice7::SetTransform (+0x2c).
    fn device_set_transform(&mut self, device: u32, kind: u32, m: &[u32; 16]) -> u32;
    /// IDirect3DDevice7::SetMaterial (+0x40).
    fn device_set_material(&mut self, device: u32, material: Option<&[u32; 17]>) -> u32;
    /// IDirect3DDevice7::GetMaterial (+0x44).
    fn device_get_material(&mut self, device: u32, material: Option<&mut [u32; 17]>) -> u32;
    /// IDirect3DDevice7::SetLight (+0x48).
    fn device_set_light(&mut self, device: u32, index: u32, light: Option<&[u32; 26]>) -> u32;
    /// IDirect3DDevice7::GetLight (+0x4c).
    fn device_get_light(&mut self, device: u32, index: u32, light: Option<&mut [u32; 26]>) -> u32;
    /// IDirect3DDevice7::LightEnable (+0xb0).
    fn device_light_enable(&mut self, device: u32, index: u32, enable: u32) -> u32;
    /// IDirect3DDevice7::GetLightEnable (+0xb4).
    fn device_get_light_enable(&mut self, device: u32, index: u32, enable: &mut u32) -> u32;
    /// IDirect3DDevice7::SetClipPlane (+0xb8).
    fn device_set_clip_plane(&mut self, device: u32, index: u32, plane: Option<&[u32; 4]>) -> u32;
    /// IDirect3DDevice7::GetClipPlane (+0xbc).
    fn device_get_clip_plane(
        &mut self,
        device: u32,
        index: u32,
        plane: Option<&mut [u32; 4]>,
    ) -> u32;
    /// Sleep (IAT 0x31064).
    fn sleep(&mut self, ms: u32);
    /// GetClientRect (IAT 0x31144).
    fn get_client_rect(&mut self, window: u32, rect: &mut [i32; 4]) -> u32;
    /// ClientToScreen (IAT 0x3113c).
    fn client_to_screen(&mut self, window: u32, point: &mut [i32; 2]) -> u32;
}

// Ngi32.dll .rdata 0x311d4: 0.0
const ZERO: u32 = 0;
// Ngi32.dll .rdata 0x313b8: IID_IDirect3DTnLHalDevice
const TNL_HAL_DEVICE: [u32; 4] = [0xf504_9e78, 0x11d2_4861, 0xa000_07a4, 0xa829_06c9];

// MOV r8, byte ptr [this + offset]
fn byte(renderer: &Renderer, offset: usize) -> u8 {
    (renderer[offset / 4] >> (offset % 4 * 8)) as u8
}

// MOV byte ptr [this + offset], imm8
fn set_byte(renderer: &mut Renderer, offset: usize, value: u8) {
    let shift = offset % 4 * 8;
    let word = &mut renderer[offset / 4];
    *word = (*word & !(0xff << shift)) | (u32::from(value) << shift);
}

// Ngi32.dll RVA 0x7db0
pub fn get_interface_7db0(this: u32, id: u32, out: &mut u32) -> u32 {
    if id != 0x101 && id != 0 {
        return 0;
    }
    *out = this;
    1
}

// Ngi32.dll RVA 0x7020
pub fn blend_supported_7020(renderer: &Renderer, mode: u32) -> u32 {
    let offset = 0xf8_u32.wrapping_add(mode.wrapping_mul(4));
    if offset >= 0x8cc {
        panic!("Ngi32.dll RVA 0x7020: blend mode {mode:#x} reads outside the renderer");
    }
    renderer[(offset / 4) as usize]
}

// Ngi32.dll RVA 0x73f0
pub fn get_camera_73f0(renderer: &Renderer, eax: u32, desc: &mut [u32; 25]) -> u32 {
    if desc[0] != 100 {
        return eax;
    }
    desc[1] = renderer[0x38 / 4];
    desc[2] = renderer[0x3c / 4];
    desc[3] = renderer[0x54 / 4];
    desc[0x0f] = renderer[0x18 / 4];
    desc[0x12] = renderer[0x24 / 4].wrapping_sub(renderer[0x1c / 4]);
    desc[0x13] = renderer[0x30 / 4];
    desc[0x14] = renderer[0x34 / 4];
    desc[0x15] = renderer[0x40 / 4];
    desc[0x16] = renderer[0x44 / 4];
    desc[0x17] = renderer[0x48 / 4];
    desc[0x18] = renderer[0x4c / 4];
    let kind = byte(renderer, 0x118);
    desc[0x11] = renderer[0x20 / 4].wrapping_sub(renderer[0x18 / 4]);
    desc[0x10] = renderer[0x1c / 4];
    desc[4] = 0;
    desc[5] = 0;
    if kind == 0 {
        desc[3] = renderer[0x50 / 4];
    }
    (renderer[0x4c / 4] & 0xffff_ff00) | u32::from(kind)
}

// Ngi32.dll RVA 0x7ca0
pub fn clear_7ca0(
    renderer: &Renderer,
    globals: &mut Globals,
    heap: &Heap,
    com: &mut impl Com,
    rect: Option<&[i32; 4]>,
) -> u32 {
    let mut count = 0;
    if let Some(rc) = rect {
        let left = rc[0] as u32;
        if rc[0] > rc[2] {
            return left;
        }
        if rc[1] > rc[3] {
            return left;
        }
        if rc[0] < 0 {
            return left;
        }
        if rc[2] > renderer[0x28 / 4] as i32 {
            return left;
        }
        if rc[1] < 0 {
            return left;
        }
        if rc[3] > renderer[0x2c / 4] as i32 {
            return left;
        }
        count = 1;
    }
    let driver = globals.driver_ptr;
    assert!(driver != 0, "Ngi32.dll RVA 0x7ca0: null driver record");
    if heap.word(driver.wrapping_add(0x45c), 0x7cde) & 0x8000 != 0 {
        return driver;
    }
    if globals.device == 0 {
        return driver;
    }
    let primary = renderer[0x0c / 4];
    if primary != 0 {
        let hr = com.surface_is_lost(primary);
        globals.hresult = hr;
        if (hr as i32) < 0 {
            assert!(
                globals.draw != 0,
                "Ngi32.dll RVA 0x7ca0: RestoreAllSurfaces on null IDirectDraw7"
            );
            let hr = com.draw_restore_all(globals.draw);
            globals.hresult = hr;
            if (hr as i32) < 0 {
                return hr;
            }
        }
    }
    let hr = com.device_clear(globals.device, count, rect.copied(), 2, 0, 0x3f80_0000, 0);
    globals.hresult = hr;
    hr
}

// Ngi32.dll RVA 0x6d00
pub fn present_6d00(
    renderer: &mut Renderer,
    globals: &mut Globals,
    com: &mut impl Com,
    control: &mut u16,
) -> u32 {
    let cw = *control;
    // MOV EAX, dword after a 16-bit FNSTCW: the harness zeroes the high half.
    let mut eax = u32::from(cw);
    if cw & 0x300 != 0 || cw & 0x3f != 0x3f || cw & 0xc00 != 0 {
        eax = (eax & 0xf0ff) | 0x3f;
        *control = eax as u16;
    }
    if byte(renderer, 0x119) != 0 {
        eax = end_scene_6fc0(renderer, globals, com);
    } else {
        eax &= 0xffff_ff00;
    }
    let primary = renderer[0x0c / 4];
    if primary == 0 {
        set_byte(renderer, 0x11a, 0);
        return eax;
    }
    let hr = com.surface_is_lost(primary);
    globals.hresult = hr;
    if (hr as i32) < 0 {
        assert!(
            globals.draw != 0,
            "Ngi32.dll RVA 0x6d00: RestoreAllSurfaces on null IDirectDraw7"
        );
        let hr = com.draw_restore_all(globals.draw);
        globals.hresult = hr;
        if (hr as i32) < 0 {
            return hr;
        }
    }
    com.sleep(0);
    if renderer[0x114 / 4] != 0 {
        // The original rect is an uninitialised stack local.
        let mut rc = [0_i32; 4];
        com.get_client_rect(globals.window, &mut rc);
        let mut origin = [rc[0], rc[1]];
        com.client_to_screen(globals.window, &mut origin);
        rc[0] = origin[0];
        rc[1] = origin[1];
        let mut corner = [rc[2], rc[3]];
        com.client_to_screen(globals.window, &mut corner);
        let x = rc[0];
        let y = rc[1];
        let viewport = [
            renderer[0x18 / 4] as i32,
            renderer[0x1c / 4] as i32,
            renderer[0x20 / 4] as i32,
            renderer[0x24 / 4] as i32,
        ];
        let dst = [
            x.wrapping_add(viewport[0]),
            y.wrapping_add(viewport[1]),
            x.wrapping_add(viewport[2]),
            y.wrapping_add(viewport[3]),
        ];
        let hr = com.surface_blt(
            primary,
            Some(dst),
            renderer[0x10 / 4],
            Some(viewport),
            0x0100_0000,
            0,
        );
        set_byte(renderer, 0x11a, 0);
        globals.hresult = hr;
        return hr;
    }
    let hr = com.surface_flip(primary, 0, 1);
    globals.hresult = hr;
    set_byte(renderer, 0x11a, 0);
    hr
}

// Ngi32.dll RVA 0x6f70
pub fn begin_scene_6f70(renderer: &mut Renderer, globals: &mut Globals, com: &mut impl Com) -> u32 {
    let primary = renderer[0x0c / 4];
    if primary != 0 {
        let hr = com.surface_is_lost(primary);
        globals.hresult = hr;
        if (hr as i32) < 0 {
            assert!(
                globals.draw != 0,
                "Ngi32.dll RVA 0x6f70: RestoreAllSurfaces on null IDirectDraw7"
            );
            let hr = com.draw_restore_all(globals.draw);
            globals.hresult = hr;
            if (hr as i32) < 0 {
                return hr;
            }
        }
    }
    let mut eax = globals.device;
    if globals.device != 0 {
        eax = com.device_begin_scene(globals.device);
        globals.hresult = eax;
    }
    set_byte(renderer, 0x119, 1);
    eax
}

// Ngi32.dll RVA 0x6fc0
pub fn end_scene_6fc0(renderer: &mut Renderer, globals: &mut Globals, com: &mut impl Com) -> u32 {
    let primary = renderer[0x0c / 4];
    if primary != 0 {
        let hr = com.surface_is_lost(primary);
        globals.hresult = hr;
        if (hr as i32) < 0 {
            assert!(
                globals.draw != 0,
                "Ngi32.dll RVA 0x6fc0: RestoreAllSurfaces on null IDirectDraw7"
            );
            let hr = com.draw_restore_all(globals.draw);
            globals.hresult = hr;
            if (hr as i32) < 0 {
                return hr;
            }
        }
    }
    let mut eax = globals.device;
    if globals.device != 0 {
        eax = com.device_end_scene(globals.device);
        globals.hresult = eax;
    }
    set_byte(renderer, 0x119, 0);
    set_byte(renderer, 0x11a, 1);
    eax
}

// Ngi32.dll RVA 0x7d40
pub fn get_interfaces_7d40(globals: &Globals, out_draw: &mut u32, out_device: &mut u32) -> u32 {
    *out_draw = globals.draw;
    *out_device = globals.device;
    globals.device
}

// Ngi32.dll RVA 0x7d60
pub fn flip_to_gdi_7d60(globals: &Globals, com: &mut impl Com) -> u32 {
    if globals.draw == 0 {
        return 0;
    }
    com.draw_flip_to_gdi(globals.draw)
}

// Ngi32.dll RVA 0x6e50
pub fn flip_done_6e50(renderer: &Renderer, globals: &mut Globals, com: &mut impl Com) -> u32 {
    let primary = renderer[0x0c / 4];
    globals.hresult = 0;
    if primary == 0 {
        return 1;
    }
    let hr = com.surface_flip_status(primary, 2);
    globals.hresult = hr;
    if hr != 0 {
        return 0;
    }
    1
}

// Ngi32.dll RVA 0x6e80
pub fn present_rect_6e80(
    renderer: &mut Renderer,
    globals: &mut Globals,
    com: &mut impl Com,
    rect: Option<&[i32; 4]>,
    blt_fast: u32,
) -> u32 {
    let mut local = [
        renderer[0x18 / 4] as i32,
        renderer[0x1c / 4] as i32,
        renderer[0x20 / 4] as i32,
        renderer[0x24 / 4] as i32,
    ];
    let mut eax = renderer[0x24 / 4];
    if let Some(rc) = rect {
        local = *rc;
        eax = rc[1] as u32;
    }
    if byte(renderer, 0x119) != 0 {
        eax = end_scene_6fc0(renderer, globals, com);
    } else {
        eax &= 0xffff_ff00;
    }
    let primary = renderer[0x0c / 4];
    if primary == 0 {
        set_byte(renderer, 0x11a, 0);
        return eax;
    }
    let hr = com.surface_is_lost(primary);
    globals.hresult = hr;
    if (hr as i32) < 0 {
        assert!(
            globals.draw != 0,
            "Ngi32.dll RVA 0x6e80: RestoreAllSurfaces on null IDirectDraw7"
        );
        let hr = com.draw_restore_all(globals.draw);
        globals.hresult = hr;
        if (hr as i32) < 0 {
            return hr;
        }
    }
    com.sleep(0);
    if blt_fast != 0 {
        let hr = com.surface_blt_fast(
            primary,
            local[0] as u32,
            local[1] as u32,
            renderer[0x10 / 4],
            Some(local),
            0x10,
        );
        set_byte(renderer, 0x11a, 0);
        globals.hresult = hr;
        return hr;
    }
    let hr = com.surface_blt(
        primary,
        Some(local),
        renderer[0x10 / 4],
        Some(local),
        0x0100_0000,
        0,
    );
    globals.hresult = hr;
    set_byte(renderer, 0x11a, 0);
    hr
}

// Ngi32.dll RVA 0x7fb0
#[allow(clippy::too_many_arguments)]
pub fn get_info_7fb0(
    renderer: &Renderer,
    this: u32,
    globals: &Globals,
    heap: &Heap,
    formats: &FormatTable,
    x87: &mut X87Stack,
    width: Option<&mut u32>,
    height: Option<&mut u32>,
    bpp: Option<&mut u32>,
    caps: Option<&mut u32>,
) -> u32 {
    if let Some(width) = width {
        *width = renderer[0x28 / 4];
    }
    if let Some(height) = height {
        *height = renderer[0x2c / 4];
    }
    if let Some(bpp) = bpp {
        *bpp = renderer[0x60 / 4];
    }
    let Some(caps) = caps else {
        return this;
    };
    let driver = globals.driver_ptr;
    let flags = renderer[0x64 / 4];
    *caps = flags;
    // The original faults inside 0x54b0 at 0x54b3.
    assert!(
        driver != 0,
        "Ngi32.dll RVA 0x54b0: null driver record (called from 0x7fb0)"
    );
    let mut eax = driver_caps_54b0(heap, driver, x87);
    eax |= flags;
    *caps = eax;
    if formats[0][6] != 0 {
        eax |= 0x0200_0000;
        *caps = eax;
    }
    let eax = formats[1][6];
    if eax != 0 {
        *caps |= 0x0400_0000;
    }
    let eax = formats[2][6];
    if eax != 0 {
        *caps |= 0x0800_0000;
    }
    let eax = formats[3][6];
    if eax != 0 {
        *caps |= 0x1000_0000;
    }
    let eax = formats[4][6];
    if eax != 0 {
        *caps |= 0x2000_0000;
    }
    let eax = formats[5][6];
    if eax != 0 {
        *caps |= 0x4000_0000;
    }
    let eax = formats[6][6];
    if eax != 0 {
        *caps |= 0x8000_0000;
    }
    let eax = formats[7][6];
    if eax != 0 {
        *caps |= 0x0080_0000;
    }
    let eax = formats[8][6];
    if eax != 0 {
        *caps |= 0x0100_0000;
    }
    eax
}

// Ngi32.dll RVA 0x54b0
pub fn driver_caps_54b0(heap: &Heap, record: u32, x87: &mut X87Stack) -> u32 {
    let at = |offset: u32, rva: u32| heap.word(record.wrapping_add(offset), rva);
    let raster = at(0x45c, 0x54b3);
    let mut edx = 0;
    if raster & 0x8000 != 0 {
        edx = 0x100;
    }
    if raster & 0x10 == 0 {
        edx |= 0x800;
    }
    if raster & 0x80 != 0 {
        edx |= 0x8000;
    }
    if raster & 0x100 != 0 {
        edx |= 0x1000;
    }
    if at(0x474, 0x54f1) & 0x20 != 0 {
        edx |= 0x200;
    }
    let shade = at(0x470, 0x5504);
    if shade & 0x4000 == 0 {
        edx |= 0x2000;
    }
    if shade & 0x200 == 0 {
        edx |= 0x4000;
    }
    if shade & 0x10 != 0 {
        edx |= 0x80000;
    }
    let caps2 = at(0x29c, 0x552d);
    if caps2 & 0x80000 != 0 {
        edx |= 0x100000;
    }
    if caps2 & 0x200 != 0 {
        edx |= 0x40000;
    }
    // FLD 0.0; FCOMP guard band; FNSTSW AX; TEST AH,0x44; JNP: an odd
    // count of C3/C2 (equal) skips the rest of the chain.
    'guard: {
        x87.fld_m32(ZERO);
        let ax = x87.fcomp_m32(at(0x4b0, 0x5551));
        if ((ax >> 8) as u8 & 0x44).count_ones() & 1 != 0 {
            break 'guard;
        }
        x87.fld_m32(ZERO);
        let ax = x87.fcomp_m32(at(0x4b4, 0x5564));
        if ((ax >> 8) as u8 & 0x44).count_ones() & 1 != 0 {
            break 'guard;
        }
        x87.fld_m32(ZERO);
        let ax = x87.fcomp_m32(at(0x4b8, 0x5577));
        if ((ax >> 8) as u8 & 0x44).count_ones() & 1 != 0 {
            break 'guard;
        }
        x87.fld_m32(ZERO);
        let ax = x87.fcomp_m32(at(0x4bc, 0x558a));
        if ((ax >> 8) as u8 & 0x44).count_ones() & 1 != 0 {
            break 'guard;
        }
        edx |= 0x20000;
    }
    if at(0x418, 0x559d) & 0x4000 != 0 {
        edx |= 0x200000;
    }
    // CMP word ptr [record + 0x4d2], 2; JC
    if (at(0x4d0, 0x55ae) >> 16) as u16 >= 2 {
        edx |= 0x400000;
    }
    // REPE CMPSD over the four GUID dwords; JNZ on the last compare.
    if same_guid(heap, at(0x14, 0x55be), &TNL_HAL_DEVICE, 0x55cd) {
        edx |= 0x400;
    }
    edx
}

// Ngi32.dll RVA 0x8090
pub fn set_world_8090(
    renderer: &mut Renderer,
    this: u32,
    globals: &mut Globals,
    com: &mut (impl Com + ?Sized),
    x87: &mut X87Stack,
    matrix: Option<[u32; 16]>,
) -> u32 {
    let mut local = [0_u32; 16];
    match matrix {
        None => {
            renderer[0x890 / 4] = 0;
            local[0] = 0x3f80_0000;
            local[5] = 0x3f80_0000;
            local[10] = 0x3f80_0000;
            local[15] = 0x3f80_0000;
        }
        Some(source) => {
            x87.fld_m32(source[0]);
            renderer[0x890 / 4] = 1;
            let offset = renderer[0x7f0 / 4].wrapping_sub(this);
            if !offset.is_multiple_of(4) || offset > 0x8cc - 0x40 {
                panic!("Ngi32.dll RVA 0x8090: world pointer at +0x7f0 is not a word of the object");
            }
            let world = (offset / 4) as usize;
            for (j, slot) in local.iter_mut().enumerate() {
                let k = (j % 4) * 4 + j / 4;
                if j != 0 {
                    x87.fld_m32(source[k]);
                }
                renderer[world + k] = x87.fst_m32();
                *slot = x87.fstp_m32();
            }
        }
    }
    let device = globals.device;
    if device == 0 {
        return 0;
    }
    let hr = com.device_set_transform(device, 1, &local);
    globals.hresult = hr;
    hr
}

// Ngi32.dll RVA 0x8aa0
pub fn set_clip_plane_8aa0(
    globals: &mut Globals,
    com: &mut impl Com,
    index: u32,
    plane: Option<&[u32; 4]>,
) -> u32 {
    if globals.device == 0 {
        return 0;
    }
    let hr = com.device_set_clip_plane(globals.device, index, plane);
    globals.hresult = hr;
    hr
}

// Ngi32.dll RVA 0x8a70
pub fn get_clip_plane_8a70(
    globals: &mut Globals,
    com: &mut impl Com,
    index: u32,
    plane: Option<&mut [u32; 4]>,
) -> u32 {
    if globals.device == 0 {
        return 0;
    }
    let hr = com.device_get_clip_plane(globals.device, index, plane);
    globals.hresult = hr;
    hr
}

// Ngi32.dll RVA 0x8ad0
pub fn max_lights_8ad0(globals: &Globals, heap: &Heap) -> u32 {
    assert!(
        globals.driver_ptr != 0,
        "Ngi32.dll RVA 0x8ad0: null driver record"
    );
    heap.word(globals.driver_ptr.wrapping_add(0x4d4), 0x8ad5)
}

// Ngi32.dll RVA 0x8ae0
pub fn get_light_enable_8ae0(globals: &mut Globals, com: &mut impl Com, index: u32) -> u32 {
    let mut local = 0;
    if globals.device != 0 {
        globals.hresult = com.device_get_light_enable(globals.device, index, &mut local);
    }
    u32::from(local != 0)
}

// Ngi32.dll RVA 0x8b20
pub fn light_enable_8b20(
    globals: &mut Globals,
    com: &mut impl Com,
    index: u32,
    enable: u32,
) -> u32 {
    if globals.device == 0 {
        return 0;
    }
    let hr = com.device_light_enable(globals.device, index, enable);
    globals.hresult = hr;
    hr
}

// Ngi32.dll RVA 0x8b50
pub fn set_light_8b50(
    globals: &mut Globals,
    com: &mut impl Com,
    index: u32,
    light: Option<&[u32; 26]>,
) -> u32 {
    if globals.device == 0 {
        return 0;
    }
    let hr = com.device_set_light(globals.device, index, light);
    globals.hresult = hr;
    hr
}

// Ngi32.dll RVA 0x8b80
pub fn get_light_8b80(
    globals: &mut Globals,
    com: &mut impl Com,
    index: u32,
    light: Option<&mut [u32; 26]>,
) -> u32 {
    if globals.device == 0 {
        return 0;
    }
    let hr = com.device_get_light(globals.device, index, light);
    globals.hresult = hr;
    hr
}

// Ngi32.dll RVA 0x8bb0
pub fn set_material_8bb0(
    globals: &mut Globals,
    com: &mut impl Com,
    material: Option<&[u32; 17]>,
) -> u32 {
    if globals.device == 0 {
        return 0;
    }
    let hr = com.device_set_material(globals.device, material);
    globals.hresult = hr;
    hr
}

// Ngi32.dll RVA 0x8bd0
pub fn get_material_8bd0(
    globals: &mut Globals,
    com: &mut impl Com,
    material: Option<&mut [u32; 17]>,
) -> u32 {
    if globals.device == 0 {
        return 0;
    }
    let hr = com.device_get_material(globals.device, material);
    globals.hresult = hr;
    hr
}

// Ngi32.dll RVA 0x8940
pub fn technique_available_8940(renderer: &Renderer, technique: u32) -> u32 {
    let offset = 0x80_u32.wrapping_add(technique.wrapping_mul(4));
    if offset >= 0x8cc {
        panic!("Ngi32.dll RVA 0x8940: technique {technique:#x} reads outside the renderer");
    }
    u32::from(renderer[(offset / 4) as usize] != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    mod shadow_world;

    const EMPTY: X87Stack = X87Stack {
        status: 0,
        tags: 0xffff,
        st: [[0; 10]; 8],
    };

    const THIS: u32 = 0x00a0_0000;
    const DRIVER: u32 = 0x00b0_0000;
    const GUID: u32 = 0x00b0_0520;

    fn globals() -> Globals {
        Globals {
            hresult: 0x1234_5678,
            driver_ptr: DRIVER,
            draw: 0x1111_0000,
            device: 0x2222_0000,
            window: 0x3333_0000,
        }
    }

    /// A zero 0x51c-byte driver record at `DRIVER` whose +0x14 points to a
    /// zero device GUID at `GUID`.
    fn heap() -> Heap {
        let mut record = vec![0; 0x51c / 4];
        record[0x14 / 4] = GUID;
        let mut heap = Heap::default();
        heap.blocks.insert(DRIVER, record);
        heap.blocks.insert(GUID, vec![0; 4]);
        heap
    }

    /// Logs calls as `[method offset, args...]` and replies from a script.
    #[derive(Default)]
    struct Log {
        calls: Vec<Vec<u32>>,
        replies: Vec<u32>,
    }

    impl Log {
        fn replying(replies: Vec<u32>) -> Self {
            Log {
                calls: Vec::new(),
                replies,
            }
        }

        fn reply(&mut self, call: Vec<u32>) -> u32 {
            self.calls.push(call);
            if self.replies.is_empty() {
                0
            } else {
                self.replies.remove(0)
            }
        }
    }

    fn rect(r: Option<[i32; 4]>) -> Vec<u32> {
        r.map_or(vec![0], |r| r.iter().map(|&v| v as u32).collect())
    }

    impl Com for Log {
        fn draw_flip_to_gdi(&mut self, draw: u32) -> u32 {
            self.reply(vec![0x28, draw])
        }
        fn draw_restore_all(&mut self, draw: u32) -> u32 {
            self.reply(vec![0x64, draw])
        }
        fn surface_blt(
            &mut self,
            surface: u32,
            dst: Option<[i32; 4]>,
            src: u32,
            src_rect: Option<[i32; 4]>,
            flags: u32,
            fx: u32,
        ) -> u32 {
            let mut call = vec![0x14, surface];
            call.extend(rect(dst));
            call.push(src);
            call.extend(rect(src_rect));
            call.extend([flags, fx]);
            self.reply(call)
        }
        fn surface_blt_fast(
            &mut self,
            surface: u32,
            x: u32,
            y: u32,
            src: u32,
            src_rect: Option<[i32; 4]>,
            flags: u32,
        ) -> u32 {
            let mut call = vec![0x1c, surface, x, y, src];
            call.extend(rect(src_rect));
            call.push(flags);
            self.reply(call)
        }
        fn surface_flip(&mut self, surface: u32, target: u32, flags: u32) -> u32 {
            self.reply(vec![0x2c, surface, target, flags])
        }
        fn surface_flip_status(&mut self, surface: u32, flags: u32) -> u32 {
            self.reply(vec![0x48, surface, flags])
        }
        fn surface_is_lost(&mut self, surface: u32) -> u32 {
            self.reply(vec![0x60, surface])
        }
        fn device_begin_scene(&mut self, device: u32) -> u32 {
            self.reply(vec![0x14, device])
        }
        fn device_end_scene(&mut self, device: u32) -> u32 {
            self.reply(vec![0x18, device])
        }
        fn device_clear(
            &mut self,
            device: u32,
            count: u32,
            r: Option<[i32; 4]>,
            flags: u32,
            color: u32,
            z: u32,
            stencil: u32,
        ) -> u32 {
            let mut call = vec![0x28, device, count];
            call.extend(rect(r));
            call.extend([flags, color, z, stencil]);
            self.reply(call)
        }
        fn device_set_transform(&mut self, device: u32, kind: u32, m: &[u32; 16]) -> u32 {
            let mut call = vec![0x2c, device, kind];
            call.extend(m);
            self.reply(call)
        }
        fn device_set_material(&mut self, device: u32, _: Option<&[u32; 17]>) -> u32 {
            self.reply(vec![0x40, device])
        }
        fn device_get_material(&mut self, device: u32, _: Option<&mut [u32; 17]>) -> u32 {
            self.reply(vec![0x44, device])
        }
        fn device_set_light(&mut self, device: u32, index: u32, _: Option<&[u32; 26]>) -> u32 {
            self.reply(vec![0x48, device, index])
        }
        fn device_get_light(&mut self, device: u32, index: u32, _: Option<&mut [u32; 26]>) -> u32 {
            self.reply(vec![0x4c, device, index])
        }
        fn device_light_enable(&mut self, device: u32, index: u32, enable: u32) -> u32 {
            self.reply(vec![0xb0, device, index, enable])
        }
        fn device_get_light_enable(&mut self, device: u32, index: u32, enable: &mut u32) -> u32 {
            *enable = 0x8000_0000;
            self.reply(vec![0xb4, device, index])
        }
        fn device_set_clip_plane(&mut self, device: u32, index: u32, _: Option<&[u32; 4]>) -> u32 {
            self.reply(vec![0xb8, device, index])
        }
        fn device_get_clip_plane(
            &mut self,
            device: u32,
            index: u32,
            _: Option<&mut [u32; 4]>,
        ) -> u32 {
            self.reply(vec![0xbc, device, index])
        }
        fn sleep(&mut self, ms: u32) {
            self.calls.push(vec![0x5170, ms]);
        }
        fn get_client_rect(&mut self, window: u32, r: &mut [i32; 4]) -> u32 {
            *r = [0, 0, 640, 480];
            self.reply(vec![0x6e7c, window])
        }
        fn client_to_screen(&mut self, window: u32, point: &mut [i32; 2]) -> u32 {
            point[0] += 100;
            point[1] += 200;
            self.reply(vec![0xc2c5, window])
        }
    }

    #[test]
    fn byte_helpers_touch_one_byte() {
        let mut r: Renderer = [0; 0x8cc / 4];
        r[0x46] = 0x01ff_0000;
        set_byte(&mut r, 0x119, 1);
        assert_eq!(r[0x46], 0x01ff_0100);
        assert_eq!(byte(&r, 0x11a), 0xff);
        assert_eq!(byte(&r, 0x118), 0);
    }

    #[test]
    fn interface_ids() {
        let mut out = 0xcccc_cccc;
        assert_eq!(get_interface_7db0(THIS, 0x24, &mut out), 0);
        assert_eq!(out, 0xcccc_cccc);
        assert_eq!(get_interface_7db0(THIS, 0, &mut out), 1);
        assert_eq!(out, THIS);
    }

    #[test]
    fn table_reads_inside_the_object() {
        let mut r: Renderer = [0; 0x8cc / 4];
        r[0] = 0x1003_15e0;
        r[0x3e] = 1;
        r[0x3e + 500] = 7;
        assert_eq!(blend_supported_7020(&r, 0), 1);
        assert_eq!(blend_supported_7020(&r, 500), 7);
        assert_eq!(blend_supported_7020(&r, 0x4000_0000), 1);
        assert_eq!(blend_supported_7020(&r, 0xffff_ffc2), 0x1003_15e0);
        assert_eq!(technique_available_8940(&r, 0xffff_ffe0), 1);
        assert_eq!(technique_available_8940(&r, 0), 0);
    }

    #[test]
    #[should_panic(expected = "Ngi32.dll RVA 0x7020")]
    fn blend_mode_outside() {
        blend_supported_7020(&[0; 0x8cc / 4], 501);
    }

    #[test]
    #[should_panic(expected = "Ngi32.dll RVA 0x8940")]
    fn technique_outside() {
        technique_available_8940(&[0; 0x8cc / 4], 0xffff_ffdf);
    }

    #[test]
    fn camera_descriptor() {
        let mut r: Renderer = [0; 0x8cc / 4];
        r[0x13] = 0xabcd_ef12;
        r[0x14] = 0x50;
        r[0x15] = 0x54;
        r[6] = 0x7fff_ffff;
        r[8] = 0x8000_0000;
        r[7] = 5;
        r[9] = 3;
        r[0x46] = 0x0101_ff00;
        let mut desc = [0xcccc_cccc; 25];
        desc[0] = 0x164;
        assert_eq!(get_camera_73f0(&r, 0x1003_15e0, &mut desc), 0x1003_15e0);
        assert_eq!(desc[1], 0xcccc_cccc);
        desc[0] = 100;
        assert_eq!(get_camera_73f0(&r, 0, &mut desc), 0xabcd_ef00);
        assert_eq!(desc[3], 0x50);
        assert_eq!((desc[0x11], desc[0x12]), (1, 0xffff_fffe));
        assert_eq!((desc[4], desc[5], desc[6]), (0, 0, 0xcccc_cccc));
    }

    #[test]
    fn clear_rejects_and_passes() {
        let mut r: Renderer = [0; 0x8cc / 4];
        r[0x0a] = 640;
        r[0x0b] = 480;
        let mut g = globals();
        let mut h = heap();
        let mut com = Log::default();
        assert_eq!(
            clear_7ca0(&r, &mut g, &h, &mut com, Some(&[-1, 0, 10, 10])),
            u32::MAX
        );
        assert_eq!(
            clear_7ca0(&r, &mut g, &h, &mut com, Some(&[0, 0, 641, 10])),
            0
        );
        assert!(com.calls.is_empty());
        h.set_word(DRIVER + 0x45c, 0x8000, 0);
        assert_eq!(clear_7ca0(&r, &mut g, &h, &mut com, None), 0x00b0_0000);
        h.set_word(DRIVER + 0x45c, 0xffff_7fff, 0);
        com.replies = vec![0x8000_4005];
        assert_eq!(
            clear_7ca0(&r, &mut g, &h, &mut com, Some(&[0, 0, 640, 480])),
            0x8000_4005
        );
        assert_eq!(g.hresult, 0x8000_4005);
        assert_eq!(
            com.calls,
            [vec![
                0x28,
                0x2222_0000,
                1,
                0,
                0,
                640,
                480,
                2,
                0,
                0x3f80_0000,
                0
            ]]
        );
    }

    #[test]
    fn present_windowed_after_end_scene() {
        let mut r: Renderer = [0; 0x8cc / 4];
        r[3] = 0x4444_0000;
        r[4] = 0x5555_0000;
        r[0x45] = 0x100;
        r[6..10].copy_from_slice(&[8, 16, 648, 496]);
        r[0x46] = 0x0000_0100;
        let mut g = globals();
        let mut com = Log::default();
        let mut cw = 0x027f;
        assert_eq!(present_6d00(&mut r, &mut g, &mut com, &mut cw), 0);
        assert_eq!(cw, 0x007f);
        assert_eq!(byte(&r, 0x119), 0);
        assert_eq!(byte(&r, 0x11a), 0);
        assert_eq!(com.calls[1], [0x18, 0x2222_0000]);
        assert_eq!(com.calls[3], [0x5170, 0]);
        let blt = &com.calls[7];
        assert_eq!(blt[..6], [0x14, 0x4444_0000, 108, 216, 748, 696]);
        assert_eq!(blt[6..], [0x5555_0000, 8, 16, 648, 496, 0x0100_0000, 0]);
    }

    #[test]
    fn present_without_primary_returns_control_word() {
        let mut r: Renderer = [0; 0x8cc / 4];
        r[0x46] = 0x0001_0000;
        let mut g = globals();
        let mut com = Log::default();
        let mut cw = 0x137f;
        assert_eq!(present_6d00(&mut r, &mut g, &mut com, &mut cw), 0x1000);
        assert_eq!(cw, 0x107f);
        assert_eq!(r[0x46], 0);
        let mut cw = 0x107f;
        assert_eq!(present_6d00(&mut r, &mut g, &mut com, &mut cw), 0x1000);
        assert_eq!(cw, 0x107f);
        assert!(com.calls.is_empty());
    }

    #[test]
    fn present_rect_keeps_scene_byte_on_restore_failure() {
        let mut r: Renderer = [0; 0x8cc / 4];
        r[3] = 0x4444_0000;
        r[0x46] = 0x0001_0000;
        let mut g = globals();
        let mut com = Log::replying(vec![0x8876_01c2, 0x8000_4005]);
        let result = present_rect_6e80(&mut r, &mut g, &mut com, Some(&[-5, -7, 10, 10]), 1);
        assert_eq!(result, 0x8000_4005);
        assert_eq!(byte(&r, 0x11a), 1);
        com.calls.clear();
        assert_eq!(
            present_rect_6e80(&mut r, &mut g, &mut com, Some(&[-5, -7, 10, 10]), 1),
            0
        );
        assert_eq!(
            com.calls[2],
            [
                0x1c,
                0x4444_0000,
                0xffff_fffb,
                0xffff_fff9,
                0,
                0xffff_fffb,
                0xffff_fff9,
                10,
                10,
                0x10
            ]
        );
        assert_eq!(byte(&r, 0x11a), 0);
    }

    #[test]
    fn scene_bytes_and_flip_status() {
        let mut r: Renderer = [0; 0x8cc / 4];
        let mut g = globals();
        g.device = 0;
        let mut com = Log::default();
        assert_eq!(begin_scene_6f70(&mut r, &mut g, &mut com), 0);
        assert_eq!(byte(&r, 0x119), 1);
        assert_eq!(end_scene_6fc0(&mut r, &mut g, &mut com), 0);
        assert_eq!((byte(&r, 0x119), byte(&r, 0x11a)), (0, 1));
        assert_eq!(flip_done_6e50(&r, &mut g, &mut com), 1);
        assert_eq!(g.hresult, 0);
        r[3] = 0x4444_0000;
        com.replies = vec![1];
        assert_eq!(flip_done_6e50(&r, &mut g, &mut com), 0);
        assert_eq!(flip_to_gdi_7d60(&g, &mut com), 0);
        assert_eq!(g.hresult, 1);
    }

    #[test]
    #[should_panic(expected = "null IDirectDraw7")]
    fn restore_on_null_draw() {
        let mut r: Renderer = [0; 0x8cc / 4];
        r[3] = 0x4444_0000;
        let mut g = globals();
        g.draw = 0;
        let mut com = Log::replying(vec![0x8876_01c2]);
        begin_scene_6f70(&mut r, &mut g, &mut com);
    }

    #[test]
    fn driver_caps_bits_and_guard_band() {
        let mut h = heap();
        let mut x87 = EMPTY;
        // Every compare unequal (NaN is unordered): all-zero caps give the
        // "lacks" bits and the guard band bit.
        for (k, value) in [0xc500_0000, 0x7fc0_0000, 0x4500_0000, 1]
            .into_iter()
            .enumerate()
        {
            h.set_word(DRIVER + 0x4b0 + 4 * k as u32, value, 0);
        }
        h.set_word(DRIVER + 0x4d0, 0x0002_0000, 0);
        h.blocks.insert(GUID, TNL_HAL_DEVICE.to_vec());
        assert_eq!(
            driver_caps_54b0(&h, DRIVER, &mut x87),
            0x800 | 0x2000 | 0x4000 | 0x20000 | 0x400000 | 0x400
        );
        // QNaN raises IE under FCOMP, the denormal DE; the stack is balanced.
        assert_eq!((x87.status & 0x3803, x87.tags), (0x0003, 0xffff));
        // -0.0 in the first position compares equal and stops the chain.
        let mut x87 = EMPTY;
        h.set_word(DRIVER + 0x4b0, 0x8000_0000, 0);
        h.set_word(DRIVER + 0x4d0, 0x0001_ffff, 0);
        h.set_word(GUID + 12, TNL_HAL_DEVICE[3] ^ 1, 0);
        assert_eq!(
            driver_caps_54b0(&h, DRIVER, &mut x87),
            0x800 | 0x2000 | 0x4000
        );
        assert_eq!(x87.status & 0x3f, 0);
    }

    #[test]
    fn info_caps_and_leftover_eax() {
        let mut r: Renderer = [0; 0x8cc / 4];
        r[0x28 / 4] = 640;
        r[0x64 / 4] = 0x13;
        let g = globals();
        let mut h = heap();
        h.set_word(DRIVER + 0x45c, 0x10, 0);
        h.set_word(DRIVER + 0x470, 0x4200, 0);
        h.set_word(DRIVER + 0x4b0, 0, 0);
        let mut formats: FormatTable = [[0; 17]; 9];
        let mut x87 = EMPTY;
        let mut width = 0;
        assert_eq!(
            get_info_7fb0(
                &r,
                THIS,
                &g,
                &h,
                &formats,
                &mut x87,
                Some(&mut width),
                None,
                None,
                None
            ),
            THIS
        );
        assert_eq!(width, 640);
        for (entry, flag) in
            formats
                .iter_mut()
                .zip([1, 0, 0, 0, 0, 0, 0x8000_0000, 0x100, 0x1234_5678])
        {
            entry[6] = flag;
        }
        let mut caps = 0;
        let eax = get_info_7fb0(
            &r,
            THIS,
            &g,
            &h,
            &formats,
            &mut x87,
            None,
            None,
            None,
            Some(&mut caps),
        );
        assert_eq!(eax, 0x1234_5678);
        assert_eq!(
            caps,
            0x13 | 0x0200_0000 | 0x8000_0000 | 0x0080_0000 | 0x0100_0000
        );
    }

    #[test]
    fn world_matrix_copies_and_transposes() {
        let mut r: Renderer = [0; 0x8cc / 4];
        r[0x7f0 / 4] = THIS + 0x800;
        r[0x890 / 4] = 0;
        let mut g = globals();
        let mut com = Log::default();
        let mut x87 = EMPTY;
        let mut m: [u32; 16] = std::array::from_fn(|i| 0x3f80_0000 + i as u32);
        m[1] = 0x7f80_0001;
        assert_eq!(
            set_world_8090(&mut r, THIS, &mut g, &mut com, &mut x87, Some(m)),
            0
        );
        assert_eq!(r[0x890 / 4], 1);
        assert_eq!(r[0x800 / 4 + 1], 0x7fc0_0001);
        assert_eq!(r[0x800 / 4 + 2], 0x3f80_0002);
        let call = &com.calls[0];
        assert_eq!(call[..3], [0x2c, 0x2222_0000, 1]);
        assert_eq!(call[3 + 4], 0x7fc0_0001);
        assert_eq!(call[3 + 1], 0x3f80_0004);
        assert_eq!((x87.status & 0x3801, x87.tags), (0x0001, 0xffff));
        // NULL clears the flag, keeps the stored matrix, ignores +0x7f0.
        r[0x7f0 / 4] = 0;
        com.calls.clear();
        assert_eq!(
            set_world_8090(&mut r, THIS, &mut g, &mut com, &mut x87, None),
            0
        );
        assert_eq!(r[0x890 / 4], 0);
        assert_eq!(r[0x800 / 4 + 2], 0x3f80_0002);
        let identity = &com.calls[0][3..];
        assert_eq!(identity[0], 0x3f80_0000);
        assert_eq!(identity[5], 0x3f80_0000);
        assert_eq!(identity[1], 0);
    }

    #[test]
    #[should_panic(
        expected = "Ngi32.dll RVA 0x8090: world pointer at +0x7f0 is not a word of the object"
    )]
    fn world_pointer_outside() {
        let mut r: Renderer = [0; 0x8cc / 4];
        r[0x7f0 / 4] = THIS + 0x890;
        let mut x87 = EMPTY;
        let mut com = Log::default();
        set_world_8090(
            &mut r,
            THIS,
            &mut globals(),
            &mut com,
            &mut x87,
            Some([0; 16]),
        );
    }

    #[test]
    fn device_pass_through() {
        let mut g = globals();
        let mut com = Log::replying(vec![0x8000_4005]);
        assert_eq!(get_light_enable_8ae0(&mut g, &mut com, 3), 1);
        assert_eq!(g.hresult, 0x8000_4005);
        assert_eq!(light_enable_8b20(&mut g, &mut com, 2, u32::MAX), 0);
        assert_eq!(com.calls[1], [0xb0, 0x2222_0000, 2, u32::MAX]);
        g.device = 0;
        g.hresult = 7;
        assert_eq!(get_light_enable_8ae0(&mut g, &mut com, 3), 0);
        assert_eq!(set_material_8bb0(&mut g, &mut com, None), 0);
        assert_eq!(set_clip_plane_8aa0(&mut g, &mut com, 0, None), 0);
        assert_eq!(g.hresult, 7);
        let mut h = heap();
        h.set_word(DRIVER + 0x4d4, 8, 0);
        assert_eq!(max_lights_8ad0(&g, &h), 8);
        let (mut a, mut b) = (0, 0);
        assert_eq!(get_interfaces_7d40(&g, &mut a, &mut b), 0);
        assert_eq!(a, 0x1111_0000);
    }
}
