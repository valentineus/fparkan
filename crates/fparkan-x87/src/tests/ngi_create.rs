//! Ngi32.dll creation and release of the renderer: niCreate3DRender 0x5660,
//! the constructor 0x5e10, technique validation 0x6940, state resync 0x6be0,
//! Release 0x7d80, destructor body 0x6580 and device teardown 0x9160.
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//!
//! `launch_matches_capture` runs niCreate3DRender end to end on the windowed
//! 800x600 launch of the original on this machine (CDB log
//! `render-init/capture/launch.log`, Ngi32 at base 0x02600000, debug heap on).
//! It starts from the state the driver enumeration left, taken from the
//! captured dumps that `ngi_driver::launch_replay_matches_capture` rebuilds
//! word for word: the driver record at 0x031738c8 (T&L HAL GUID), its 20 mode
//! nodes and the mode array, hardware list = that record, count 1, selected
//! index 0, UseFirstCard 1, the DDRAW entry points of `==DDRAW_FNPTRS`. The
//! call is the one World3D 0x14347 makes at startup:
//! `niCreate3DRender(800, 600, 32, 0x10, 0x00560640)` (services 0x1552 passes
//! the [CS] DISPLAY_WIDTH/HEIGHT/BITDEPTH of Iron_3D.ini and flags 0x10 for
//! WINDOW_MODE 1; the window is `==GLOBALS` 0x3a49c). Afterwards all 0x233
//! words of the object are compared with `==CTOR_DONE` (vtable and
//! descriptor VAs relocated from base 0x02600000), the .data tables with
//! `==FORMATS`, `==DESCRIPTORS`, `==RECORD_LISTS`, `==FILTER_ROWS`,
//! `==BLEND_TABLE`, `==ALIGNED_BLOCK_3a198`, and the modelled words of
//! `==GLOBALS`; the COM, Win32 and heap calls are compared in order with
//! the sequence the test writes from the ASM. Of that sequence the capture
//! gives only: the order of the GetRenderState states, the order of the
//! GetTextureStageState (stage, type) pairs, the 13 ValidateDevice calls, the
//! presence of GetSystemMetrics / GetDeviceCaps and the enumeration
//! callbacks. The 21 SetRenderState of 0x6be0 follow from captured data (the
//! GETRS answers against the cache). The SetRenderState /
//! SetTextureStageState values of 0x6940 and the BeginStateBlock /
//! EndStateBlock framing come from the ASM only.
//!
//! Independent evidence (computed by the port from captured inputs, checked
//! against captured memory): the RS cache +0x11c..+0x38b and unmanaged bytes
//! +0x38c..+0x427 as the ctor and the 0x6be0 resets leave them; +0x7c (from
//! record +0x4d0, +0x50c); the technique pointers +0x80..+0xb4 (0x66c0 on the
//! captured caps and the record lists, then the first validated descriptor
//! per technique); +0xf8..+0x10c (0x6880); the VB table, +0x7f0, +0x840 and
//! the basis (from `this` and the T&L GUID); +0x110, +0x114, +0x118, +0x58,
//! the constants; .data: supported words 0 for descriptors 7, 9, 10, the 72
//! MAG/MIN/MIP words of the record lists, the filter rows' ok flags, the
//! texture-format table, the zeroing of the 0x3a198 block (its address is
//! not evidence: RAW is reconstructed to give the captured p); of the
//! globals only 0x3a478. The order of the GetRenderState states and of the
//! GetTextureStageState (stage, type) pairs is checked against the captured
//! order, which proves the unmanaged set and the +0x7c loop bound.
//!
//! Not proven by the capture: the RS 15/25 cache stores of 0x6940 (@0x6a61)
//! and its texture-stage cache stores (@0x6a36) are overwritten by 0x6be0
//! before `==CTOR_DONE`; only the synthetic vectors of
//! `techniques_validation_failure_tries_the_next_row` cover them.
//!
//! Fed by mock answers (the comparison only proves where they are stored):
//! +0x08..+0x14 and 0x3a480/0x3a488 (interface handles = captured words),
//! +0x18..+0x2c (GetClientRect {0, 0, 800, 600} as captured), +0x60 (BITSPIXEL
//! 32 as captured), +0xb8..+0xec (EndStateBlock handles 1..13, the runtime's
//! order as captured), the 192 TSS cache words +0x428 + 4 * (25 * stage +
//! type) for stage < 8 (the GETTSS breakpoint printed the object's own slot,
//! so the mock feeds the captured cache back: not evidence), the
//! never-written words 0xbaadf00d (the heap model fills new blocks like the
//! debug heap), `this` = 0x03173f50 (operator new answer). The other modelled
//! globals are not evidence either: 0x3a460 is the operator new answer,
//! 0x3a49c the window argument, 0x3a47c and 0x3a498 pass through from the
//! enumeration state, 0x3a464 is the last mocked HRESULT.
//!
//! Captured answers: SM_CXSCREEN 3440, SM_CYSCREEN 1440, BITSPIXEL 32, the 26
//! ENUMTEX and 3 ENUMZ formats, SURFDESC_BACK, CreateDevice hr 0, 13
//! ValidateDevice hr 0 / passes 1, 62 GETRS answers (hr 0), 192 GETTSS
//! answers (hr 0; the object's own slots, see above).
//! Reconstructed answers (not in the log): RegOpenKeyExA fails with
//! ERROR_FILE_NOT_FOUND (key absent, checked with Test-Path); the GetDC handle
//! 0x01010a2b and ReleaseDC result 1 (pass-through only); `_malloc(0x814)` =
//! 0x03174838 (only p = (raw + 0x14) & ~0xf = 0x03174840 is captured; any raw
//! in 0x0317482c..0x03174833 or 0x03174838..0x0317483b gives the same p, and
//! 0x03174838 is the first 8-aligned debug-heap block after the object); the
//! clipper 0x00715f00; every HRESULT the log does not show is S_OK;
//! BeginStateBlock hr 0; MXCSR 0x1f80.
//!
//! The synthetic tests after it cover the branches the launch does not
//! reach; their expected values are written from the ASM (they check the
//! port against the reading of the disassembly, not against the original):
//! existing renderer (AddRef), hardware and software enumeration inside
//! 0x5660 when no list exists (the software one also with a window
//! argument), the software list, the default driver index,
//! fullscreen, a windowed request on a driver without windowed support,
//! DisableD3DCalls, the mode check failures, both operator new failures, the
//! constructor's HAL VB caps, stage-count overrides and filter-row caps, a
//! missing DirectDrawCreateEx, ValidateDevice failures, unusable filter rows,
//! a row index >= 9, an empty record list, techniques without a descriptor,
//! a GetRenderState that does not answer, and the whole release chain
//! 0x7d80/0x6580/0x9160 (not run in the capture) with every null-object
//! skip of 0x6580 and 0x9160. In the chain the texture releases of 0x9160
//! go to `CtorCom::texture_release_stand_in`, a temporary stand-in for the
//! engine Release 0x10120 (see create.rs). Not covered by any
//! vector: the jumps at 0x56d3 and 0x5754 taken after an enumeration that
//! found a driver (the same HAVE code as the filled-list path) and the
//! negative filter-row index (no descriptor has one).

use crate::ngi32::resource::ResourceLists;
use std::collections::{BTreeSet, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};

use super::ngi_construct::{
    BACK, BACK_DESC, BASE, CLIPPER, CTOR_DONE, D3D, DEVICE, DRAW, FILL, FORMATS_AFTER, PRIMARY,
    PROJECTION, TEXTURE_FORMATS, THIS, WINDOW, Z, Z_FORMATS,
};
use super::ngi_driver::{
    GLOBALS, MODE_ARRAY, MODE_ARRAY_AT, NODES, RECORD as RECORD_WORDS, RECORD_AT,
};
use crate::ngi32::construct::{
    CtorCom, CtorData, EnumTextureFormat, EnumZFormat, PixelFormat, ALIGNED_BLOCK,
    DISABLE_D3D_CALLS, DISABLE_DSOUND, DISABLE_MIPMAP, DISABLE_MULTITEXTURING, FORCE_16_BIT,
    MATRIX_DIFFERS, MATRIX_DIFFERS_SSE,
};
use crate::ngi32::create::{
    construct_5e10, create_3d_render_5660, destroy_6580, load_renderer, release_7d80,
    release_device_9160, RENDERER_VTABLE,
};
use crate::ngi32::driver::{
    Caps, DriverCom, Drivers, EnumDevice, EnumDriverA, EnumDriverEx, EnumMode, Heap, Identifier,
    SurfaceDesc, HAL_DEVICE, IID_DIRECT3D7, IID_DIRECT_DRAW7, TNL_HAL_DEVICE,
};
use crate::ngi32::render::{Globals, Renderer};
use crate::ngi32::state::BLEND_PAIRS;
use crate::ngi32::technique::{resync_states_6be0, select_techniques_6940, DESCRIPTORS_VA};
use crate::X87Stack;

// Reconstructed, see the module comment.
const RAW: u32 = 0x0317_4838;
const ALIGNED: u32 = 0x0317_4840;
const DC: u32 = 0x0101_0a2b;
const CANARY: u32 = 0xdead_beef;

// ==DDRAW_FNPTRS: DirectDrawCreateEx, DirectDrawEnumerateA, DirectDrawEnumerateExA.
const CREATE_EX: u32 = 0x7304_0220;
const ENUMERATE: u32 = 0x7304_0350;
const ENUMERATE_EX: u32 = 0x7304_0390;

fn relocate(word: u32) -> u32 {
    word - BASE + 0x1000_0000
}

// ---------------------------------------------------------------------------
// Mock

fn tss(device: u32, stage: u32, kind: u32, value: u32) -> String {
    format!("SetTextureStageState {device:#x} {stage} {kind} {value:#x}")
}
fn rs(device: u32, state: u32, value: u32) -> String {
    format!("SetRenderState {device:#x} {state} {value:#x}")
}
fn validate(device: u32) -> String {
    format!("ValidateDevice {device:#x}")
}
fn get_rs(device: u32, state: u32) -> String {
    format!("GetRenderState {device:#x} {state}")
}
fn get_tss(device: u32, stage: u32, kind: u32) -> String {
    format!("GetTextureStageState {device:#x} {stage} {kind}")
}

/// Fake Win32, CRT heap, DirectDraw 7 and Direct3D 7. Logs each call; the
/// queues give the answers in call order.
struct Mock {
    log: Vec<String>,
    /// operator new answers (0 = failure); empty = failure.
    news: VecDeque<u32>,
    /// _malloc answers; empty = failure.
    mallocs: VecDeque<u32>,
    /// CreateSurface out values in order.
    surfaces: VecDeque<u32>,
    attached: u32,
    clipper: u32,
    d3d: u32,
    device: u32,
    draw: u32,
    create_hr: u32,
    active_window: u32,
    metrics: [u32; 2],
    bits: u32,
    client_rect: [i32; 4],
    display_mode: SurfaceDesc,
    surface_desc: SurfaceDesc,
    texture_formats: Vec<PixelFormat>,
    z_formats: Vec<PixelFormat>,
    /// ValidateDevice HRESULTs; empty = S_OK.
    validate: VecDeque<u32>,
    /// Last EndStateBlock handle handed out.
    handles: u32,
    /// GetRenderState: (expected state, hr, written value); empty = (any, 0, 0).
    render_states: VecDeque<(u32, u32, Option<u32>)>,
    /// GetTextureStageState: (expected stage, type, value); empty = write 0.
    stage_states: VecDeque<(u32, u32, u32)>,
}

impl Default for Mock {
    fn default() -> Self {
        Mock {
            log: Vec::new(),
            news: VecDeque::new(),
            mallocs: VecDeque::new(),
            surfaces: VecDeque::new(),
            attached: 0,
            clipper: CLIPPER,
            d3d: D3D,
            device: DEVICE,
            draw: DRAW,
            create_hr: 0,
            active_window: 0x0007_0001,
            metrics: [3440, 1440],
            bits: 32,
            client_rect: [0, 0, 800, 600],
            display_mode: [0; 31],
            surface_desc: BACK_DESC,
            texture_formats: Vec::new(),
            z_formats: Vec::new(),
            validate: VecDeque::new(),
            handles: 0,
            render_states: VecDeque::new(),
            stage_states: VecDeque::new(),
        }
    }
}

impl DriverCom for Mock {
    fn get_active_window(&mut self) -> u32 {
        self.log.push("GetActiveWindow".into());
        self.active_window
    }

    fn direct_draw_enumerate_ex(
        &mut self,
        callback: u32,
        context: u32,
        flags: u32,
        _: &mut EnumDriverEx<'_, Self>,
    ) -> u32 {
        // No DirectDraw driver is offered.
        self.log.push(format!(
            "DirectDrawEnumerateExA {callback:#x} {context:#x} {flags}"
        ));
        0
    }

    fn direct_draw_enumerate(
        &mut self,
        callback: u32,
        context: u32,
        _: &mut EnumDriverA<'_, Self>,
    ) -> u32 {
        self.log
            .push(format!("DirectDrawEnumerateA {callback:#x} {context:#x}"));
        0
    }

    fn direct_draw_create_ex(
        &mut self,
        guid: u32,
        out: &mut u32,
        iid: &[u32; 4],
        outer: u32,
    ) -> u32 {
        self.log
            .push(format!("DirectDrawCreateEx {guid:#x} {iid:x?} {outer:#x}"));
        if self.create_hr == 0 {
            *out = self.draw;
        }
        self.create_hr
    }

    fn draw_query_interface(&mut self, draw: u32, iid: &[u32; 4], out: &mut u32) -> u32 {
        self.log.push(format!("QueryInterface {draw:#x} {iid:x?}"));
        *out = self.d3d;
        0
    }

    fn draw_release(&mut self, draw: u32) -> u32 {
        self.log.push(format!("ReleaseDraw {draw:#x}"));
        0
    }

    fn draw_enum_display_modes(
        &mut self,
        _: u32,
        _: u32,
        _: Option<&SurfaceDesc>,
        _: u32,
        _: u32,
        _: &mut EnumMode<'_, Self>,
    ) -> u32 {
        unreachable!()
    }

    fn draw_get_caps(&mut self, _: u32, _: Option<&mut Caps>, _: Option<&mut Caps>) -> u32 {
        unreachable!()
    }

    fn draw_get_display_mode(&mut self, draw: u32, desc: &mut SurfaceDesc) -> u32 {
        self.log.push(format!("GetDisplayMode {draw:#x}"));
        *desc = self.display_mode;
        0
    }

    fn draw_get_available_vid_mem(
        &mut self,
        _: u32,
        _: &[u32; 4],
        _: &mut u32,
        _: &mut u32,
    ) -> u32 {
        unreachable!()
    }

    fn draw_get_device_identifier(&mut self, _: u32, _: &mut Identifier, _: u32) -> u32 {
        unreachable!()
    }

    fn d3d_enum_devices(&mut self, _: u32, _: u32, _: u32, _: &mut EnumDevice<'_, Self>) -> u32 {
        unreachable!()
    }

    fn d3d_release(&mut self, d3d: u32) -> u32 {
        self.log.push(format!("ReleaseD3D {d3d:#x}"));
        0
    }

    fn operator_new(&mut self, size: u32) -> u32 {
        self.log.push(format!("new {size:#x}"));
        self.news.pop_front().unwrap_or(0)
    }

    fn operator_delete(&mut self, block: u32) {
        self.log.push(format!("delete {block:#x}"));
    }
}

impl CtorCom for Mock {
    fn reg_open_key_ex(
        &mut self,
        key: u32,
        sub_key: &[u8],
        options: u32,
        sam: u32,
        _: &mut u32,
    ) -> u32 {
        self.log.push(format!(
            "RegOpenKeyExA {key:#x} {} {options:#x} {sam:#x}",
            String::from_utf8_lossy(sub_key)
        ));
        // ERROR_FILE_NOT_FOUND: the key is absent on this machine.
        2
    }

    fn reg_query_value_ex(
        &mut self,
        _: u32,
        _: &[u8],
        _: u32,
        _: Option<&mut u32>,
        _: &mut u32,
        _: &mut u32,
    ) -> u32 {
        unreachable!()
    }

    fn reg_close_key(&mut self, _: u32) -> u32 {
        unreachable!()
    }

    fn malloc(&mut self, size: u32) -> u32 {
        self.log.push(format!("_malloc {size:#x}"));
        self.mallocs.pop_front().unwrap_or(0)
    }

    fn free(&mut self, block: u32) {
        self.log.push(format!("free {block:#x}"));
    }

    fn wsprintf_a(&mut self, _: &mut [u8], _: &[u8], _: u32) -> u32 {
        unreachable!()
    }

    fn free_library(&mut self, _: u32) -> u32 {
        unreachable!()
    }

    fn create_file_a(&mut self, _: &[u8], _: u32, _: u32, _: u32, _: u32, _: u32, _: u32) -> u32 {
        unreachable!()
    }

    fn write_file(&mut self, _: u32, _: &[u8], _: u32, _: &mut u32, _: u32) -> u32 {
        unreachable!()
    }

    fn close_handle(&mut self, _: u32) -> u32 {
        unreachable!()
    }

    fn message_box_a(&mut self, _: u32, _: &[u8], _: &[u8], _: u32) -> u32 {
        unreachable!()
    }

    fn exit_process(&mut self, _: u32) -> ! {
        unreachable!()
    }

    fn get_client_rect(&mut self, window: u32, rect: &mut [i32; 4]) -> u32 {
        self.log.push(format!("GetClientRect {window:#x}"));
        *rect = self.client_rect;
        1
    }

    fn draw_create_clipper(&mut self, draw: u32, flags: u32, out: &mut u32, outer: u32) -> u32 {
        self.log
            .push(format!("CreateClipper {draw:#x} {flags:#x} {outer:#x}"));
        *out = self.clipper;
        0
    }

    fn draw_create_surface(
        &mut self,
        draw: u32,
        desc: &SurfaceDesc,
        out: &mut u32,
        outer: u32,
    ) -> u32 {
        self.log
            .push(format!("CreateSurface {draw:#x} {desc:x?} {outer:#x}"));
        *out = self.surfaces.pop_front().expect("a surface answer");
        0
    }

    fn draw_restore_display_mode(&mut self, draw: u32) -> u32 {
        self.log.push(format!("RestoreDisplayMode {draw:#x}"));
        0
    }

    fn draw_set_cooperative_level(&mut self, draw: u32, window: u32, flags: u32) -> u32 {
        self.log.push(format!(
            "SetCooperativeLevel {draw:#x} {window:#x} {flags:#x}"
        ));
        0
    }

    fn draw_set_display_mode(
        &mut self,
        draw: u32,
        width: u32,
        height: u32,
        bpp: u32,
        refresh: u32,
        flags: u32,
    ) -> u32 {
        self.log.push(format!(
            "SetDisplayMode {draw:#x} {width} {height} {bpp} {refresh} {flags:#x}"
        ));
        0
    }

    fn clipper_release(&mut self, clipper: u32) -> u32 {
        self.log.push(format!("ReleaseClipper {clipper:#x}"));
        0
    }

    fn clipper_set_hwnd(&mut self, clipper: u32, flags: u32, window: u32) -> u32 {
        self.log
            .push(format!("SetHWnd {clipper:#x} {flags:#x} {window:#x}"));
        0
    }

    fn surface_add_attached(&mut self, surface: u32, attached: u32) -> u32 {
        self.log
            .push(format!("AddAttachedSurface {surface:#x} {attached:#x}"));
        0
    }

    fn surface_get_attached(&mut self, surface: u32, caps: &[u32; 4], out: &mut u32) -> u32 {
        self.log
            .push(format!("GetAttachedSurface {surface:#x} {caps:x?}"));
        *out = self.attached;
        0
    }

    fn surface_get_desc(&mut self, surface: u32, desc: &mut SurfaceDesc) -> u32 {
        self.log
            .push(format!("GetSurfaceDesc {surface:#x} {desc:x?}"));
        *desc = self.surface_desc;
        0
    }

    fn surface_set_clipper(&mut self, surface: u32, clipper: u32) -> u32 {
        self.log
            .push(format!("SetClipper {surface:#x} {clipper:#x}"));
        0
    }

    fn d3d_create_device(&mut self, d3d: u32, guid: &[u32; 4], surface: u32, out: &mut u32) -> u32 {
        self.log
            .push(format!("CreateDevice {d3d:#x} {guid:x?} {surface:#x}"));
        *out = self.device;
        0
    }

    fn d3d_enum_zbuffer_formats(
        &mut self,
        d3d: u32,
        guid: &[u32; 4],
        callback: u32,
        context: &mut PixelFormat,
        each: &mut EnumZFormat<'_>,
    ) -> u32 {
        self.log.push(format!(
            "EnumZBufferFormats {d3d:#x} {guid:x?} {callback:#x} {context:x?}"
        ));
        for pf in self.z_formats.clone() {
            let result = each(&pf, context);
            self.log.push(format!("  callback {result}"));
            if result == 0 {
                break;
            }
        }
        0
    }

    fn device_enum_texture_formats(
        &mut self,
        device: u32,
        callback: u32,
        context: u32,
        each: &mut EnumTextureFormat<'_>,
    ) -> u32 {
        self.log.push(format!(
            "EnumTextureFormats {device:#x} {callback:#x} {context:#x}"
        ));
        for pf in self.texture_formats.clone() {
            let result = each(&pf, context);
            self.log.push(format!("  callback {result}"));
            if result == 0 {
                break;
            }
        }
        0
    }

    fn device_set_render_target(&mut self, device: u32, surface: u32, flags: u32) -> u32 {
        self.log.push(format!(
            "SetRenderTarget {device:#x} {surface:#x} {flags:#x}"
        ));
        0
    }

    fn device_set_transform(&mut self, device: u32, kind: u32, m: &[u32; 16]) -> u32 {
        self.log
            .push(format!("SetTransform {device:#x} {kind} {m:x?}"));
        0
    }

    fn device_set_viewport(&mut self, device: u32, viewport: &[u32; 6]) -> u32 {
        self.log
            .push(format!("SetViewport {device:#x} {viewport:x?}"));
        0
    }

    fn get_system_metrics(&mut self, index: u32) -> u32 {
        self.log.push(format!("GetSystemMetrics {index}"));
        self.metrics[index as usize]
    }

    fn get_dc(&mut self, window: u32) -> u32 {
        self.log.push(format!("GetDC {window:#x}"));
        DC
    }

    fn get_device_caps(&mut self, dc: u32, index: u32) -> u32 {
        self.log.push(format!("GetDeviceCaps {dc:#x} {index}"));
        self.bits
    }

    fn release_dc(&mut self, window: u32, dc: u32) -> u32 {
        self.log.push(format!("ReleaseDC {window:#x} {dc:#x}"));
        1
    }

    fn surface_release(&mut self, surface: u32) -> u32 {
        self.log.push(format!("ReleaseSurface {surface:#x}"));
        0
    }

    fn surface_delete_attached(&mut self, surface: u32, flags: u32, attached: u32) -> u32 {
        self.log.push(format!(
            "DeleteAttachedSurface {surface:#x} {flags:#x} {attached:#x}"
        ));
        0
    }

    fn device_release(&mut self, device: u32) -> u32 {
        self.log.push(format!("ReleaseDevice {device:#x}"));
        0
    }

    fn device_set_render_state(&mut self, device: u32, state: u32, value: u32) -> u32 {
        self.log.push(rs(device, state, value));
        0
    }

    fn device_get_render_state(&mut self, device: u32, state: u32, value: &mut u32) -> u32 {
        self.log.push(get_rs(device, state));
        match self.render_states.pop_front() {
            Some((expected, hr, answer)) => {
                assert_eq!(state, expected, "GetRenderState order");
                if let Some(answer) = answer {
                    *value = answer;
                }
                hr
            }
            None => {
                *value = 0;
                0
            }
        }
    }

    fn device_begin_state_block(&mut self, device: u32) -> u32 {
        self.log.push(format!("BeginStateBlock {device:#x}"));
        0
    }

    fn device_end_state_block(&mut self, device: u32, handle: &mut u32) -> u32 {
        self.log.push(format!("EndStateBlock {device:#x}"));
        self.handles += 1;
        *handle = self.handles;
        0
    }

    fn device_get_texture_stage_state(
        &mut self,
        device: u32,
        stage: u32,
        kind: u32,
        value: &mut u32,
    ) -> u32 {
        self.log.push(get_tss(device, stage, kind));
        *value = match self.stage_states.pop_front() {
            Some((s, t, answer)) => {
                assert_eq!((stage, kind), (s, t), "GetTextureStageState order");
                answer
            }
            None => 0,
        };
        0
    }

    fn device_set_texture_stage_state(
        &mut self,
        device: u32,
        stage: u32,
        kind: u32,
        value: u32,
    ) -> u32 {
        self.log.push(tss(device, stage, kind, value));
        0
    }

    fn device_validate(&mut self, device: u32, passes: &mut u32) -> u32 {
        self.log.push(validate(device));
        let hr = self.validate.pop_front().unwrap_or(0);
        if hr == 0 {
            *passes = 1;
        }
        hr
    }

    fn device_delete_state_block(&mut self, device: u32, handle: u32) -> u32 {
        self.log
            .push(format!("DeleteStateBlock {device:#x} {handle}"));
        0
    }

    fn vertex_buffer_release(&mut self, _: &mut Heap, buffer: u32) -> u32 {
        self.log.push(format!("ReleaseVertexBuffer {buffer:#x}"));
        0
    }

    fn release_texture(&mut self, lists: &mut ResourceLists, heap: &mut Heap, texture: u32) -> u32 {
        if heap.blocks.contains_key(&texture) {
            self.log.push(format!("HeapTextureRelease {texture:#x}"));
            return crate::ngi32::texture_object::release_heap(lists, heap, self, texture);
        }
        self.log.push(format!("TextureReleaseStandIn {texture:#x}"));
        0
    }
}

// ---------------------------------------------------------------------------
// State after the enumeration

fn new_globals() -> Globals {
    Globals {
        hresult: CANARY,
        driver_ptr: 0,
        draw: 0,
        device: 0,
        window: 0,
    }
}

// The heap and .data words services 0x1040 and 0x4e38 left: the captured
// record, mode nodes and mode array, selected index 0.
fn enumerated() -> (Globals, Drivers, Heap) {
    let mut heap = Heap::default();
    heap.blocks
        .insert(RECORD_AT, RECORD_WORDS[..0x147].to_vec());
    for (at, node) in NODES {
        heap.blocks.insert(at, node.to_vec());
    }
    heap.blocks.insert(MODE_ARRAY_AT, MODE_ARRAY.to_vec());
    let drivers = Drivers {
        selected: 0,
        use_first_card: 1,
        create_ex: CREATE_EX,
        enumerate: ENUMERATE,
        enumerate_ex: ENUMERATE_EX,
        renderer: 0,
        chips: [0; 3],
        software: 0,
        hardware: RECORD_AT,
        count: 1,
        filter: 0,
        modes: MODE_ARRAY_AT,
    };
    (new_globals(), drivers, heap)
}

fn data() -> CtorData {
    let mut data = CtorData::default();
    data.dispatch[MATRIX_DIFFERS] = MATRIX_DIFFERS_SSE;
    data
}

fn launch_mock() -> Mock {
    let mut com = Mock {
        news: VecDeque::from([THIS]),
        mallocs: VecDeque::from([RAW]),
        surfaces: VecDeque::from([PRIMARY, BACK, Z]),
        texture_formats: TEXTURE_FORMATS.to_vec(),
        z_formats: Z_FORMATS.to_vec(),
        ..Mock::default()
    };
    com.render_states = GET_RENDER_STATES
        .iter()
        .map(|&(state, value)| (state, 0, Some(value)))
        .collect();
    for (stage, values) in GET_STAGE_STATES.iter().enumerate() {
        for (k, &value) in values.iter().enumerate() {
            com.stage_states
                .push_back((stage as u32, k as u32 + 1, value));
        }
    }
    com
}

// The records of descriptor `index` (file contents).
fn records(index: usize) -> Vec<[u32; 3]> {
    let data = CtorData::default();
    let descriptor = data.descriptors[index];
    let start = ((descriptor[2] - 0x1003_47d0) / 4) as usize;
    (0..descriptor[3] as usize)
        .map(|j| {
            let at = start + 3 * j;
            [
                data.record_lists[at],
                data.record_lists[at + 1],
                data.record_lists[at + 2],
            ]
        })
        .collect()
}

// 0x6940 replay of a record list with filter row {mag, min, mip}: the
// SetRenderState / SetTextureStageState calls @0x6a68 / @0x6a47.
fn replay(device: u32, list: &[[u32; 3]], row: [u32; 3]) -> Vec<String> {
    list.iter()
        .map(|&[stage, kind, value]| {
            if stage == u32::MAX {
                rs(device, kind, value)
            } else {
                let value = match kind {
                    0x12 => row[2],
                    0x11 => row[1],
                    0x10 => row[0],
                    _ => value,
                };
                tss(device, stage, kind, value)
            }
        })
        .collect()
}

// The same list recorded into a state block @0x6b70 / @0x6b85 (filter
// values already written into the list).
fn record(device: u32, list: &[[u32; 3]], row: [u32; 3]) -> Vec<String> {
    let mut calls = vec![format!("BeginStateBlock {device:#x}")];
    calls.extend(replay(device, list, row));
    calls.push(format!("EndStateBlock {device:#x}"));
    calls
}

fn panic_text(run: impl FnOnce()) -> String {
    let error = catch_unwind(AssertUnwindSafe(run)).expect_err("the call panics");
    error
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| error.downcast_ref::<&str>().map(|s| (*s).to_owned()))
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// End-to-end launch

#[test]
fn launch_matches_capture() {
    let (mut globals, mut drivers, mut heap) = enumerated();
    let mut data = data();
    let mut com = launch_mock();
    let mut mxcsr = 0x1f80;

    // World3D 0x14347: niCreate3DRender(800, 600, 32, 0x10, hwnd)
    let renderer = create_3d_render_5660(
        &mut globals,
        &mut drivers,
        &mut data,
        &mut heap,
        &mut com,
        &mut mxcsr,
        &mut { X87Stack::EMPTY },
        800,
        600,
        32,
        0x10,
        WINDOW,
    );
    assert_eq!(renderer, THIS);
    assert!(com.render_states.is_empty() && com.stage_states.is_empty());
    assert_eq!(com.handles, 13);
    assert_eq!(mxcsr, 0x1f80);

    // ==CTOR_DONE: all 0x233 words of the object.
    let object = load_renderer(&heap, THIS, 0);
    for (k, (&port, &original)) in object.iter().zip(&CTOR_DONE).enumerate() {
        let offset = k * 4;
        let expected = if offset == 0 || (0x80..0xb8).contains(&offset) && original != 0 {
            relocate(original)
        } else {
            original
        };
        assert_eq!(port, expected, "object word +{offset:#x}");
    }

    // ==FORMATS, converter pointers relocated.
    let formats: Vec<u32> = FORMATS_AFTER
        .iter()
        .enumerate()
        .map(|(k, &w)| {
            if matches!(k % 17, 7 | 8) && w != 0 {
                relocate(w)
            } else {
                w
            }
        })
        .collect();
    assert_eq!(data.formats.concat(), formats, "==FORMATS");
    // ==DESCRIPTORS, list VAs relocated.
    for (index, descriptor) in data.descriptors.iter().enumerate() {
        let mut captured: [u32; 11] = DESCRIPTORS[index * 11..index * 11 + 11].try_into().unwrap();
        captured[2] = relocate(captured[2]);
        assert_eq!(*descriptor, captured, "==DESCRIPTORS {index}");
    }
    // ==RECORD_LISTS
    for (k, (&port, &original)) in data.record_lists.iter().zip(&RECORD_LISTS).enumerate() {
        assert_eq!(
            port,
            original,
            "==RECORD_LISTS .data {:#x}",
            0x347d0 + 4 * k
        );
    }
    // ==FILTER_ROWS
    assert_eq!(data.filter_rows.concat(), FILTER_ROWS, "==FILTER_ROWS");
    // ==BLEND_TABLE: no function writes it; the dump equals the table of 0x8680.
    let blend: Vec<u32> = BLEND_PAIRS[5..35]
        .iter()
        .flat_map(|&(state, value)| [state, value])
        .collect();
    assert_eq!(blend, BLEND_TABLE, "==BLEND_TABLE");
    // ==ALIGNED_BLOCK_3a198: 0x200 zero dwords at p, raw address in front.
    assert_eq!(data.dispatch[ALIGNED_BLOCK], ALIGNED);
    assert_eq!(heap.blocks[&RAW].len(), 0x814 / 4);
    assert_eq!(heap.word(ALIGNED - 4, 0), RAW);
    for k in 0..0x200 {
        assert_eq!(
            heap.word(ALIGNED + 4 * k, 0),
            0,
            "==ALIGNED_BLOCK_3a198 +{:#x}",
            4 * k
        );
    }

    // ==GLOBALS 0x3a460..0x3a4a0, the words the port models.
    let global = |rva: u32| GLOBALS[((rva - 0x3a460) / 4) as usize];
    assert_eq!(drivers.renderer, global(0x3a460));
    assert_eq!(globals.hresult, global(0x3a464));
    assert_eq!(
        u32::from_le_bytes([drivers.chips[0], drivers.chips[1], drivers.chips[2], 0]),
        global(0x3a468) & 0x00ff_ffff
    );
    assert_eq!(drivers.software, global(0x3a470));
    assert_eq!(drivers.hardware, global(0x3a474));
    assert_eq!(globals.driver_ptr, global(0x3a478));
    assert_eq!(drivers.count as u32, global(0x3a47c));
    assert_eq!(globals.draw, global(0x3a480));
    assert_eq!(drivers.filter, global(0x3a484));
    assert_eq!(globals.device, global(0x3a488));
    assert_eq!(drivers.modes, global(0x3a498));
    assert_eq!(globals.window, global(0x3a49c));
    // Not modelled by the port, 0 in the capture: 0x3a46c, 0x3a48c..0x3a494, 0x3a4a0.
    for rva in [0x3a46c, 0x3a48c, 0x3a490, 0x3a494, 0x3a4a0] {
        assert_eq!(global(rva), 0);
    }
    // ==SELECTED_INDEX 0, ==USEFIRSTCARD 1, registry block 0.
    assert_eq!((drivers.selected, drivers.use_first_card), (0, 1));
    assert_eq!(
        [
            data.dispatch[DISABLE_MIPMAP],
            data.dispatch[DISABLE_D3D_CALLS],
            data.dispatch[DISABLE_DSOUND],
            data.dispatch[FORCE_16_BIT],
            data.dispatch[DISABLE_MULTITEXTURING]
        ],
        [0; 5]
    );
    // The heap: the enumeration's blocks, the object and the aligned block.
    let live: BTreeSet<u32> = heap.blocks.keys().copied().collect();
    let mut expected_live: BTreeSet<u32> = NODES.iter().map(|&(at, _)| at).collect();
    expected_live.extend([RECORD_AT, MODE_ARRAY_AT, THIS, RAW]);
    assert_eq!(live, expected_live);

    assert_eq!(com.log, launch_calls());
}

// Every call of the launch in the order of the ASM.
fn launch_calls() -> Vec<String> {
    let mut primary = [0; 31];
    primary[0] = 0x7c;
    primary[1] = 1;
    primary[18] = 0x20;
    primary[26] = 0x200;
    let mut back = primary;
    back[1] = 7;
    back[2] = 600;
    back[3] = 800;
    back[26] = 0x2040;
    let mut request = [0; 31];
    request[0] = 0x7c;
    let mut z_request = BACK_DESC;
    z_request[1] = 0x1007;
    z_request[26] = 0x2_4000;
    let mut context = [0; 8];
    context.copy_from_slice(&BACK_DESC[18..26]);
    context[0] = 0;
    z_request[18..26].copy_from_slice(&Z_FORMATS[2]);

    let mut calls: Vec<String> = vec![
        // 0x5667 → 0x2b70: the key is absent.
        "RegOpenKeyExA 0x80000001 Software\\Nikita\\NgiTool 0x0 0x20019".into(),
        // 0x583a..0x5862: the desktop replaces 800x600x32.
        "GetSystemMetrics 0".into(),
        "GetSystemMetrics 1".into(),
        format!("GetDC {WINDOW:#x}"),
        format!("GetDeviceCaps {DC:#x} 12"),
        format!("ReleaseDC {WINDOW:#x} {DC:#x}"),
        // 0x58b2 operator new; ctor 0x6035 → 0x2a10 → _malloc(0x814)
        "new 0x8cc".into(),
        "_malloc 0x814".into(),
        // 0x6539: DirectDrawCreateEx(record +0x10 = NULL)
        format!("DirectDrawCreateEx 0x0 {IID_DIRECT_DRAW7:x?} 0x0"),
        // 0x6620
        format!("GetClientRect {WINDOW:#x}"),
        format!("SetCooperativeLevel {DRAW:#x} {WINDOW:#x} 0x808"),
        // 0x8c50
        format!("CreateSurface {DRAW:#x} {primary:x?} 0x0"),
        format!("CreateClipper {DRAW:#x} 0x0 0x0"),
        format!("SetHWnd {CLIPPER:#x} 0x0 {WINDOW:#x}"),
        format!("SetClipper {PRIMARY:#x} {CLIPPER:#x}"),
        format!("ReleaseClipper {CLIPPER:#x}"),
        format!("CreateSurface {DRAW:#x} {back:x?} 0x0"),
        // 0x8e70
        format!("QueryInterface {DRAW:#x} {IID_DIRECT3D7:x?}"),
        format!("CreateDevice {D3D:#x} {TNL_HAL_DEVICE:x?} {BACK:#x}"),
        format!(
            "SetViewport {DEVICE:#x} {:x?}",
            [0, 0, 800, 600, 0, 0x3f80_0000_u32]
        ),
        format!("EnumTextureFormats {DEVICE:#x} 0x10008fa0 0x0"),
    ];
    calls.extend((0..26).map(|_| "  callback 1".to_string()));
    calls.extend([
        format!("SetTransform {DEVICE:#x} 3 {PROJECTION:x?}"),
        // 0x9010
        format!("GetSurfaceDesc {BACK:#x} {request:x?}"),
        format!("EnumZBufferFormats {D3D:#x} {TNL_HAL_DEVICE:x?} 0x10009130 {context:x?}"),
        "  callback 1".into(),
        "  callback 1".into(),
        "  callback 0".into(),
        format!("CreateSurface {DRAW:#x} {z_request:x?} 0x0"),
        format!("AddAttachedSurface {BACK:#x} {Z:#x}"),
        format!("SetRenderTarget {DEVICE:#x} {BACK:#x} 0x0"),
    ]);

    // 0x6940: technique → descriptor and filter row of each ValidateDevice
    // (the VALIDATE_A lines in order); technique 6 has no supported descriptor.
    let first = [5, 3, 3];
    let last = [1, 1, 1];
    for (descriptor, row) in [
        (0, first),
        (1, first),
        (2, first),
        (4, first),
        (6, first),
        (8, first),
        (11, first),
        (13, last),
        (14, first),
        (16, first),
        (17, first),
        (18, first),
        (19, first),
    ] {
        let list = records(descriptor);
        calls.extend(replay(DEVICE, &list, row));
        calls.push(validate(DEVICE));
        calls.extend(record(DEVICE, &list, row));
    }

    // 0x6be0: GetRenderState per managed state, SetRenderState where the
    // answer differs from the cache.
    let differs: [(u32, u32); 21] = [
        (2, 0),
        (7, 1),
        (16, 0),
        (22, 1),
        (24, 1),
        (26, 1),
        (29, 1),
        (36, 0x3f80_0000),
        (37, 0x42c8_0000),
        (40, 0),
        (60, 0),
        (137, 0),
        (141, 0),
        (142, 0),
        (145, 0),
        (146, 0),
        (149, 1),
        (150, 1),
        (153, 1),
        (154, 1),
        (155, 1),
    ];
    for &(state, _) in &GET_RENDER_STATES {
        calls.push(get_rs(DEVICE, state));
        if let Some(&(_, value)) = differs.iter().find(|&&(s, _)| s == state) {
            calls.push(rs(DEVICE, state, value));
        }
    }
    for stage in 0..8 {
        for kind in 1..=24 {
            calls.push(get_tss(DEVICE, stage, kind));
        }
    }
    calls
}

#[test]
#[ignore = "requires the GOG Ngi32.dll (FPARKAN_GOG_ROOT)"]
fn technique_tables_match_gog_dll() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let image = std::fs::read(root.join("Ngi32.dll")).unwrap();
    // .data lies at the same file offset as its RVA in this DLL.
    let word =
        |rva: u32| u32::from_le_bytes(image[rva as usize..rva as usize + 4].try_into().unwrap());
    let data = CtorData::default();
    for (k, &w) in data.record_lists.iter().enumerate() {
        assert_eq!(
            w,
            word(0x347d0 + 4 * k as u32),
            "record lists +{:#x}",
            4 * k
        );
    }
    for (i, descriptor) in data.descriptors.iter().enumerate() {
        for (k, &w) in descriptor.iter().enumerate() {
            assert_eq!(
                w,
                word(0x36a30 + 0x2c * i as u32 + 4 * k as u32),
                "descriptor {i} word {k}"
            );
        }
    }
    for (i, row) in data.filter_rows.iter().enumerate() {
        for (k, &w) in row.iter().enumerate() {
            assert_eq!(
                w,
                word(0x36da0 + 16 * i as u32 + 4 * k as u32),
                "filter row {i}"
            );
        }
    }
    for (k, &(state, value)) in BLEND_PAIRS.iter().enumerate() {
        assert_eq!(
            [state, value],
            [word(0x346b8 + 8 * k as u32), word(0x346bc + 8 * k as u32)],
            "blend pair {k}"
        );
    }
    // Renderer vtable: slot +0x04 Release 0x7d80, slot +0x08 AddRef 0x10180.
    assert_eq!(word(0x315e0), 0x1000_7db0);
    assert_eq!(word(0x315e4), 0x1000_7d80);
    assert_eq!(word(0x315e8), 0x1001_0180);
    assert_eq!(RENDERER_VTABLE, 0x1003_15e0);
    // IID_IDirect3DHALDevice at .rdata 0x31378.
    let hal: [u32; 4] = std::array::from_fn(|k| word(0x31378 + 4 * k as u32));
    assert_eq!(hal, HAL_DEVICE);
}

// ---------------------------------------------------------------------------
// Synthetic vectors from here on: expected values follow the ASM reading.

const REC: u32 = 0x0100_0000;
const REC2: u32 = 0x0100_1000;
const MODE: u32 = 0x0100_2000;
const OBJ: u32 = 0x0200_0000;

// A driver record with one display mode (w, h, bpp) and the captured caps.
fn small_world(windowed: u32, mode: (u32, u32, u32)) -> (Globals, Drivers, Heap) {
    let mut heap = Heap::default();
    let mut record = RECORD_WORDS[..0x147].to_vec();
    record[0x14 / 4] = REC + 0x4dc;
    record[0x508 / 4] = windowed;
    record[0x514 / 4] = MODE;
    record[0x518 / 4] = 0;
    heap.blocks.insert(REC, record);
    let mut node = vec![0; 0x21];
    node[0xc / 4] = mode.0;
    node[8 / 4] = mode.1;
    node[0x54 / 4] = mode.2;
    heap.blocks.insert(MODE, node);
    let drivers = Drivers {
        selected: 0,
        use_first_card: 1,
        create_ex: CREATE_EX,
        enumerate: ENUMERATE,
        enumerate_ex: ENUMERATE_EX,
        hardware: REC,
        count: 1,
        ..Drivers::default()
    };
    (new_globals(), drivers, heap)
}

#[test]
fn create_returns_existing_renderer_after_add_ref() {
    let (mut globals, mut drivers, mut heap) = small_world(1, (640, 480, 16));
    let mut object = vec![FILL; 0x8cc / 4];
    object[0] = RENDERER_VTABLE;
    object[1] = 1;
    heap.blocks.insert(OBJ, object);
    drivers.renderer = OBJ;
    let mut com = Mock::default();
    let r = create_3d_render_5660(
        &mut globals,
        &mut drivers,
        &mut data(),
        &mut heap,
        &mut com,
        &mut 0x1f80,
        &mut { X87Stack::EMPTY },
        640,
        480,
        16,
        0x10,
        WINDOW,
    );
    assert_eq!(r, OBJ);
    assert_eq!(heap.word(OBJ + 4, 0), 2);
    assert_eq!(globals.driver_ptr, 0);
    assert_eq!(com.log.len(), 1, "only RegOpenKeyExA");

    // A singleton whose vtable is not the renderer's faults at the call.
    heap.set_word(OBJ, 0x1234, 0);
    let text = panic_text(|| {
        create_3d_render_5660(
            &mut globals,
            &mut drivers,
            &mut data(),
            &mut heap,
            &mut Mock::default(),
            &mut 0x1f80,
            &mut { X87Stack::EMPTY },
            0,
            0,
            0,
            0,
            0,
        );
    });
    assert!(text.contains("RVA 0x5776"), "{text}");
}

#[test]
fn create_enumerates_hardware_when_the_list_is_empty() {
    for (enumerate_ex, enumerate, window, expected) in [
        (
            ENUMERATE_EX,
            ENUMERATE,
            0,
            vec!["GetActiveWindow", "DirectDrawEnumerateExA 0x10004c70 0x0 5"],
        ),
        (
            0,
            ENUMERATE,
            WINDOW,
            vec!["DirectDrawEnumerateA 0x100053f0 0x0"],
        ),
        (0, 0, WINDOW, vec![]),
    ] {
        let mut globals = new_globals();
        globals.draw = 0x55;
        let mut drivers = Drivers {
            enumerate_ex,
            enumerate,
            count: 7,
            ..Drivers::default()
        };
        let mut heap = Heap::default();
        let mut com = Mock::default();
        let r = create_3d_render_5660(
            &mut globals,
            &mut drivers,
            &mut data(),
            &mut heap,
            &mut com,
            &mut 0x1f80,
            &mut { X87Stack::EMPTY },
            800,
            600,
            32,
            0x10,
            window,
        );
        assert_eq!(r, 0);
        assert_eq!(com.log[1..], expected);
        // 0x570d, 0x5742..0x574e
        assert_eq!(drivers.count, 0);
        assert_eq!((globals.draw, globals.window, drivers.filter), (0, 0, 0));
        assert_eq!(drivers.renderer, 0);
    }
}

#[test]
fn create_software_enumerates_with_enumerate_a() {
    for (enumerate, window, expected) in [
        (
            ENUMERATE,
            0,
            vec!["GetActiveWindow", "DirectDrawEnumerateA 0x100053f0 0x0"],
        ),
        (0, 0, vec!["GetActiveWindow"]),
        // 0x568b: a non-zero window argument skips GetActiveWindow.
        (
            ENUMERATE,
            WINDOW,
            vec!["DirectDrawEnumerateA 0x100053f0 0x0"],
        ),
    ] {
        let mut globals = new_globals();
        // The hardware list does not count for a software request.
        let mut drivers = Drivers {
            enumerate_ex: ENUMERATE_EX,
            enumerate,
            hardware: REC,
            count: 1,
            ..Drivers::default()
        };
        let mut com = Mock::default();
        let r = create_3d_render_5660(
            &mut globals,
            &mut drivers,
            &mut data(),
            &mut Heap::default(),
            &mut com,
            &mut 0x1f80,
            &mut { X87Stack::EMPTY },
            640,
            480,
            16,
            2,
            window,
        );
        assert_eq!(r, 0);
        assert_eq!(com.log[1..], expected);
        // The software branch leaves the hardware count alone.
        assert_eq!(drivers.count, 1);
        assert_eq!((globals.window, drivers.filter), (0, 0));
    }
}

#[test]
fn create_mode_check_and_new_failures() {
    // Fullscreen: the arguments are the mode, no Win32 metrics.
    let run = |mode: (u32, u32, u32), list: bool, new: Option<u32>| {
        let (mut globals, mut drivers, mut heap) = small_world(1, mode);
        if !list {
            heap.set_word(REC + 0x514, 0, 0);
        }
        drivers.renderer = 0;
        let mut com = Mock::default();
        com.news.extend(new);
        let r = create_3d_render_5660(
            &mut globals,
            &mut drivers,
            &mut data(),
            &mut heap,
            &mut com,
            &mut 0x1f80,
            &mut { X87Stack::EMPTY },
            1024,
            768,
            16,
            0,
            WINDOW,
        );
        (r, globals, drivers, com.log)
    };
    // No mode list: NULL, the singleton is not written.
    let (r, globals, _, log) = run((1024, 768, 16), false, None);
    assert_eq!((r, globals.driver_ptr), (0, REC));
    assert_eq!(log.len(), 1);
    // Width, height or depth differs: NULL.
    for mode in [(1024, 600, 16), (800, 768, 16), (1024, 768, 32)] {
        let (r, _, _, log) = run(mode, true, None);
        assert_eq!(r, 0);
        assert_eq!(log.len(), 1, "{mode:?}");
    }
    // Match, operator new fails at 0x58b2: NULL stored in the singleton.
    let (r, _, drivers, log) = run((1024, 768, 16), true, Some(0));
    assert_eq!((r, drivers.renderer), (0, 0));
    assert_eq!(log[1..], ["new 0x8cc"]);
}

#[test]
fn create_default_index_walks_the_hardware_list() {
    let (mut globals, mut drivers, mut heap) = small_world(1, (1024, 768, 16));
    // Second record without modes; UseFirstCard 0 picks count - 1 = 1.
    let mut second = vec![0; 0x147];
    second[0x508 / 4] = 1;
    heap.blocks.insert(REC2, second);
    heap.set_word(REC + 0x518, REC2, 0);
    drivers.selected = -1;
    drivers.use_first_card = 0;
    drivers.count = 2;
    let mut com = Mock::default();
    let r = create_3d_render_5660(
        &mut globals,
        &mut drivers,
        &mut data(),
        &mut heap,
        &mut com,
        &mut 0x1f80,
        &mut { X87Stack::EMPTY },
        1024,
        768,
        16,
        0,
        0,
    );
    assert_eq!((r, globals.driver_ptr), (0, REC2));
    // UseFirstCard 1: index 0.
    drivers.use_first_card = 1;
    create_3d_render_5660(
        &mut globals,
        &mut drivers,
        &mut data(),
        &mut heap,
        &mut com,
        &mut 0x1f80,
        &mut { X87Stack::EMPTY },
        1,
        1,
        1,
        0,
        0,
    );
    assert_eq!(globals.driver_ptr, REC);
    // Index 2 ends on the NULL link and faults at the mode list; index 3
    // faults in the walk itself.
    for (selected, rva) in [(2, "RVA 0x587e"), (3, "RVA 0x57b8")] {
        drivers.selected = selected;
        let text = panic_text(|| {
            create_3d_render_5660(
                &mut globals,
                &mut drivers,
                &mut data(),
                &mut heap,
                &mut Mock::default(),
                &mut 0x1f80,
                &mut { X87Stack::EMPTY },
                1,
                1,
                1,
                0,
                0,
            );
        });
        assert!(text.contains(rva), "{text}");
    }
}

#[test]
fn create_software_list_skips_the_index() {
    let (mut globals, mut drivers, mut heap) = small_world(1, (640, 480, 16));
    drivers.software = REC;
    drivers.hardware = 0;
    drivers.selected = 5;
    let mut com = Mock::default();
    // flags 2 | 0x10: windowed software request; the desktop is not in the list.
    let r = create_3d_render_5660(
        &mut globals,
        &mut drivers,
        &mut data(),
        &mut heap,
        &mut com,
        &mut 0x1f80,
        &mut { X87Stack::EMPTY },
        640,
        480,
        16,
        0x12,
        WINDOW,
    );
    assert_eq!((r, globals.driver_ptr), (0, REC));
    assert_eq!(
        com.log[1..],
        [
            "GetSystemMetrics 0",
            "GetSystemMetrics 1",
            &format!("GetDC {WINDOW:#x}"),
            &format!("GetDeviceCaps {DC:#x} 12"),
            &format!("ReleaseDC {WINDOW:#x} {DC:#x}"),
        ]
    );
}

#[test]
fn create_with_disable_d3d_calls_skips_the_mode_check() {
    let (mut globals, mut drivers, mut heap) = small_world(1, (1, 1, 1));
    heap.set_word(REC + 0x514, 0, 0);
    let mut data = data();
    data.dispatch[DISABLE_D3D_CALLS] = 1;
    let mut com = Mock {
        news: VecDeque::from([OBJ]),
        mallocs: VecDeque::from([0x0300_0000]),
        ..Mock::default()
    };
    let r = create_3d_render_5660(
        &mut globals,
        &mut drivers,
        &mut data,
        &mut heap,
        &mut com,
        &mut 0x1f80,
        &mut { X87Stack::EMPTY },
        640,
        480,
        16,
        0x10,
        WINDOW,
    );
    assert_eq!((r, drivers.renderer), (OBJ, OBJ));
    // No metrics, no DirectDraw: the constructor returns after the filter rows.
    assert_eq!(com.log[1..], ["new 0x8cc", "_malloc 0x814"]);
    let object = load_renderer(&heap, OBJ, 0);
    assert_eq!(object[0x28 / 4..0x2c / 4 + 1], [640, 480]);
    assert_eq!(object[0x64 / 4], 0x10);
    assert_eq!(object[0x0c / 4], 0);
    assert_eq!(
        (globals.draw, globals.device, globals.window),
        (0, 0, WINDOW)
    );
    // p = (raw + 0x14) & ~0xf
    assert_eq!(data.dispatch[ALIGNED_BLOCK], 0x0300_0010);

    // operator new fails at 0x57d2: NULL.
    drivers.renderer = 0;
    let mut com = Mock::default();
    let r = create_3d_render_5660(
        &mut globals,
        &mut drivers,
        &mut data,
        &mut heap,
        &mut com,
        &mut 0x1f80,
        &mut { X87Stack::EMPTY },
        640,
        480,
        16,
        0x10,
        WINDOW,
    );
    assert_eq!((r, drivers.renderer), (0, 0));
    assert_eq!(com.log[1..], ["new 0x8cc"]);
}

// A whole fullscreen (or not windowed-capable) creation with default answers.
fn full_run(windowed_driver: u32, flags: u32) -> (Renderer, Globals, Mock) {
    let (mut globals, mut drivers, mut heap) = small_world(windowed_driver, (1024, 768, 16));
    let mut com = Mock {
        news: VecDeque::from([OBJ]),
        mallocs: VecDeque::from([0x0300_0000]),
        surfaces: VecDeque::from([PRIMARY, Z]),
        attached: BACK,
        ..Mock::default()
    };
    let r = create_3d_render_5660(
        &mut globals,
        &mut drivers,
        &mut data(),
        &mut heap,
        &mut com,
        &mut 0x1f80,
        &mut { X87Stack::EMPTY },
        1024,
        768,
        16,
        flags,
        WINDOW,
    );
    assert_eq!(r, OBJ);
    (load_renderer(&heap, OBJ, 0), globals, com)
}

#[test]
fn create_fullscreen() {
    let (object, globals, com) = full_run(1, 0);
    assert_eq!(object[0x18 / 4..0x30 / 4], [0, 0, 1024, 768, 1024, 768]);
    assert_eq!((object[0x60 / 4], object[0x64 / 4]), (16, 0));
    assert_eq!((object[0x110 / 4], object[0x114 / 4]), (1, 0));
    assert_eq!(object[0x118 / 4], 0x0100_0001);
    assert_eq!(object[0x10 / 4], BACK);
    assert_eq!(globals.window, WINDOW);
    let mut flip = [0; 31];
    flip[0] = 0x7c;
    flip[1] = 0x21;
    flip[5] = 1;
    flip[18] = 0x20;
    flip[26] = 0x2218;
    assert_eq!(
        com.log[1..8],
        [
            "new 0x8cc".to_string(),
            "_malloc 0x814".into(),
            format!("DirectDrawCreateEx 0x0 {IID_DIRECT_DRAW7:x?} 0x0"),
            format!("SetCooperativeLevel {DRAW:#x} {WINDOW:#x} 0x813"),
            format!("SetDisplayMode {DRAW:#x} 1024 768 16 0 0x0"),
            format!("CreateSurface {DRAW:#x} {flip:x?} 0x0"),
            format!("GetAttachedSurface {PRIMARY:#x} [4, 0, 0, 0]"),
        ]
    );
}

#[test]
fn create_windowed_request_on_a_fullscreen_only_driver() {
    // +0x508 = 0: 0x5827 clears flag 0x10; the arguments stay, no metrics.
    let (object, _, com) = full_run(0, 0x10);
    assert_eq!((object[0x64 / 4], object[0x114 / 4]), (0, 0));
    assert!(!com.log.iter().any(|c| c.starts_with("GetSystemMetrics")));
    assert!(com
        .log
        .contains(&format!("SetCooperativeLevel {DRAW:#x} {WINDOW:#x} 0x813")));
}

// ---------------------------------------------------------------------------
// Constructor 0x5e10

fn construct(
    heap: &mut Heap,
    drivers: &Drivers,
    data: &mut CtorData,
    this: u32,
    flags: u32,
) -> (Renderer, Globals, Mock) {
    let mut globals = new_globals();
    globals.driver_ptr = REC;
    let mut com = Mock {
        mallocs: VecDeque::from([0x0300_0000]),
        ..Mock::default()
    };
    let mut renderer = [FILL; 0x8cc / 4];
    let eax = construct_5e10(
        &mut renderer,
        &mut globals,
        drivers,
        data,
        heap,
        &mut com,
        this,
        &mut 0x1f80,
        &mut { X87Stack::EMPTY },
        640,
        480,
        16,
        flags,
        WINDOW,
    );
    assert_eq!(eax, this);
    (renderer, globals, com)
}

#[test]
fn constructor_driver_dependent_words() {
    let (_, mut drivers, mut heap) = small_world(1, (1, 1, 1));
    drivers.create_ex = 0;
    // HAL device GUID: VB slots 0, 1, 4, 5 get D3DVBCAPS 0x800.
    for (k, &w) in HAL_DEVICE.iter().enumerate() {
        heap.set_word(REC + 0x4dc + 4 * k as u32, w, 0);
    }
    // this % 16 = 8: +0x7f0 = this + 0x7f8, +0x840 = this + 0x848.
    let this = OBJ + 8;
    let (r, globals, com) = construct(&mut heap, &drivers, &mut data(), this, 0x12);
    let vb: Vec<u32> = (0..6).map(|k| r[(0x750 + 0x1c * k) / 4]).collect();
    assert_eq!(vb, [0x10800, 0x10800, 0x10000, 0x10000, 0x10800, 0x10800]);
    assert_eq!((r[0x7f0 / 4], r[0x840 / 4]), (this + 0x7f8, this + 0x848));
    let basis: Vec<u32> = r[0x848 / 4..0x888 / 4].to_vec();
    let mut expected = vec![0; 16];
    expected[0] = 0x3f80_0000;
    expected[5] = 0x3f80_0000;
    expected[11] = FILL;
    expected[15] = 0x3f80_0000;
    assert_eq!(basis, expected);
    assert_eq!(
        (r[0x844 / 4], r[0x888 / 4], r[0x88c / 4]),
        (FILL, FILL, FILL)
    );
    // Software (flags & 2) and windowed: +0x110 = 0, RS 4 and 26 = 0.
    assert_eq!((r[0x110 / 4], r[0x114 / 4]), (0, 1));
    assert_eq!((r[(0x11c + 4 * 4) / 4], r[(0x11c + 4 * 26) / 4]), (0, 0));
    // DirectDrawCreateEx missing: draw and device zeroed, no COM call.
    assert_eq!((globals.draw, globals.device), (0, 0));
    assert_eq!(com.log, ["_malloc 0x814"]);

    // Stage count: WORD +0x4d0, 8 for class 4, 1 for multitexturing off or a
    // 3dfx chip (checked in this order, the last match wins).
    let stages = |class: u32, multi: u32, chips: [u8; 3]| {
        let (_, mut drivers, mut heap) = small_world(1, (1, 1, 1));
        drivers.create_ex = 0;
        drivers.chips = chips;
        heap.set_word(REC + 0x4d0, 0x0003_0005, 0);
        heap.set_word(REC + 0x50c, class, 0);
        let mut data = data();
        data.dispatch[DISABLE_MULTITEXTURING] = multi;
        construct(&mut heap, &drivers, &mut data, OBJ, 0).0[0x7c / 4]
    };
    assert_eq!(stages(1, 0, [0; 3]), 5);
    assert_eq!(stages(4, 0, [0; 3]), 8);
    assert_eq!(stages(4, 1, [0; 3]), 1);
    assert_eq!(stages(1, 0, [1, 0, 0]), 1);
    assert_eq!(stages(1, 0, [0, 1, 0]), 1);
    assert_eq!(stages(1, 0, [0, 0, 1]), 5);
}

#[test]
fn constructor_filter_rows_follow_the_filter_caps() {
    let ok = |caps: u32| {
        let (_, mut drivers, mut heap) = small_world(1, (1, 1, 1));
        drivers.create_ex = 0;
        heap.set_word(REC + 0x478, caps, 0);
        let mut data = data();
        // Row ok flags start cleared: the constructor recomputes every one.
        for row in &mut data.filter_rows {
            row[3] = 7;
        }
        construct(&mut heap, &drivers, &mut data, OBJ, 0);
        data.filter_rows.map(|row| row[3])
    };
    // Rows {5,3,3} {2,2,3} {2,1,3} {2,2,2} {2,2,1} {2,1,2} {2,1,1} {1,1,2} {1,1,1}.
    assert_eq!(ok(0x0703_073f), [1; 9]);
    assert_eq!(ok(0), [0, 0, 0, 0, 0, 0, 0, 0, 1]);
    // MAGFLINEAR, MINFLINEAR, MIPFPOINT only.
    assert_eq!(ok(0x0201_0200), [0, 0, 0, 1, 1, 1, 1, 1, 1]);
    // Everything but MIPFLINEAR.
    assert_eq!(ok(0x0601_0600), [0, 0, 0, 1, 1, 1, 1, 1, 1]);
    // Everything but MAGFANISOTROPIC.
    assert_eq!(ok(0x0203_0600), [0, 1, 1, 1, 1, 1, 1, 1, 1]);
}

#[test]
fn constructor_without_direct_draw_faults_in_0x6620() {
    let (_, drivers, mut heap) = small_world(1, (1, 1, 1));
    let text = panic_text(|| {
        let mut globals = new_globals();
        globals.driver_ptr = REC;
        let mut com = Mock {
            mallocs: VecDeque::from([0x0300_0000]),
            create_hr: 0x8876_0005,
            ..Mock::default()
        };
        let mut renderer = [FILL; 0x8cc / 4];
        construct_5e10(
            &mut renderer,
            &mut globals,
            &drivers,
            &mut data(),
            &mut heap,
            &mut com,
            OBJ,
            &mut 0x1f80,
            &mut { X87Stack::EMPTY },
            640,
            480,
            16,
            0,
            WINDOW,
        );
    });
    assert!(text.contains("RVA 0x66a3"), "{text}");
}

// ---------------------------------------------------------------------------
// 0x6940

// The captured record and a renderer with +0x7c = 8.
fn technique_setup() -> (Renderer, Globals, Heap) {
    let (_, _, heap) = small_world(1, (1, 1, 1));
    let mut globals = new_globals();
    globals.driver_ptr = REC;
    globals.device = DEVICE;
    let mut renderer = [0; 0x8cc / 4];
    renderer[0x7c / 4] = 8;
    (renderer, globals, heap)
}

// Data with only descriptors 0 and 1 for technique 0 (others moved to 14).
fn two_descriptors() -> CtorData {
    let mut data = data();
    for (i, descriptor) in data.descriptors.iter_mut().enumerate() {
        descriptor[0] = match i {
            0 | 1 => 0,
            _ => 14,
        };
    }
    data
}

#[test]
fn techniques_validation_failure_tries_the_next_row() {
    let (mut renderer, mut globals, heap) = technique_setup();
    let mut data = two_descriptors();
    // Rows 1 and 2 unusable; row 0 fails. The retry after the stage
    // disables answers S_OK, which 0x6ad9 stores and ignores: row 3 is next.
    data.filter_rows[1][3] = 0;
    data.filter_rows[2][3] = 0;
    let fail = 0x8876_0819;
    let mut com = Mock {
        validate: VecDeque::from([fail, 0, 0]),
        ..Mock::default()
    };
    select_techniques_6940(&mut renderer, &mut globals, &mut data, &heap, &mut com);

    let list = records(0);
    let mut expected = replay(DEVICE, &list, [5, 3, 3]);
    expected.push(validate(DEVICE));
    for stage in 0..8 {
        expected.push(tss(DEVICE, stage, 1, 1));
        expected.push(tss(DEVICE, stage, 4, 1));
    }
    expected.push(validate(DEVICE));
    // Row 3 {2, 2, 2} validates.
    expected.extend(replay(DEVICE, &list, [2, 2, 2]));
    expected.push(validate(DEVICE));
    expected.extend(record(DEVICE, &list, [2, 2, 2]));
    assert_eq!(com.log, expected);
    assert_eq!(renderer[0x80 / 4], DESCRIPTORS_VA);
    assert_eq!(renderer[0xb8 / 4], 1);
    // The record list keeps row 3's filters; the cache the replayed values.
    assert_eq!(
        &data.record_lists[..9],
        &[0, 0x12, 2, 0, 0x11, 2, 0, 0x10, 2]
    );
    // Texture-stage cache stores @0x6a36 (0x6be0 overwrites them in the launch).
    assert_eq!(renderer[(0x428 + 4 * 18) / 4], 2);
    // Render-state cache stores @0x6a61 of the list's RS 15 = 1 and RS 25 = 7
    // (0x6be0 resets both in the launch).
    assert_eq!(list[3..5], [[u32::MAX, 15, 1], [u32::MAX, 25, 7]]);
    assert_eq!(renderer[(0x11c + 4 * 15) / 4], 1);
    assert_eq!(renderer[(0x11c + 4 * 25) / 4], 7);
    // COLOROP/ALPHAOP disables are not cached: stage 1 COLOROP keeps the
    // replayed 1 of the list.
    assert_eq!(renderer[(0x428 + 4 * 26) / 4], 1);
    assert_eq!(globals.hresult, 0);
    // Techniques 1..13 have no descriptor: pointers and handles 0.
    assert!(renderer[0x84 / 4..0xb8 / 4].iter().all(|&w| w == 0));
    assert!(renderer[0xbc / 4..0xf0 / 4].iter().all(|&w| w == 0));
}

#[test]
fn techniques_all_rows_fail_then_the_next_descriptor() {
    let (mut renderer, mut globals, heap) = technique_setup();
    let mut data = two_descriptors();
    let fail = 0x8876_0819;
    // Descriptor 0: 9 rows, each validate + validate after the disables.
    let mut com = Mock {
        validate: std::iter::repeat_n(fail, 18).chain([0]).collect(),
        ..Mock::default()
    };
    renderer[0x80 / 4] = 0x77;
    renderer[0xb8 / 4] = 0x77;
    select_techniques_6940(&mut renderer, &mut globals, &mut data, &heap, &mut com);
    assert_eq!(
        com.log.iter().filter(|c| c.starts_with("Validate")).count(),
        19
    );
    assert_eq!(renderer[0x80 / 4], DESCRIPTORS_VA + 0x2c);
    assert_eq!(renderer[0xb8 / 4], 1);
    // Descriptor 0's list ends with the last row {1, 1, 1}.
    assert_eq!(
        &data.record_lists[..9],
        &[0, 0x12, 1, 0, 0x11, 1, 0, 0x10, 1]
    );
    let tail = &com.log[com.log.len() - 2 - records(1).len()..];
    assert_eq!(tail, record(DEVICE, &records(1), [5, 3, 3]));
}

#[test]
fn techniques_row_index_and_empty_list() {
    let (mut renderer, mut globals, heap) = technique_setup();
    let mut data = two_descriptors();
    // Descriptor 0: row index 9, never tried. Descriptor 1: no records.
    data.descriptors[0][5] = 9;
    data.descriptors[1][3] = 0;
    let mut com = Mock::default();
    select_techniques_6940(&mut renderer, &mut globals, &mut data, &heap, &mut com);
    let begin = format!("BeginStateBlock {DEVICE:#x}");
    let end = format!("EndStateBlock {DEVICE:#x}");
    assert_eq!(com.log, [validate(DEVICE), begin, end]);
    assert_eq!(renderer[0x80 / 4], DESCRIPTORS_VA + 0x2c);
}

#[test]
fn techniques_unsupported_descriptors_are_skipped() {
    let (mut renderer, mut globals, heap) = technique_setup();
    let mut data = two_descriptors();
    // Class mask 0 for both: 0x66c0 returns 0, no call for technique 0.
    data.descriptors[0][4] = 0;
    data.descriptors[1][4] = 0;
    let mut com = Mock::default();
    select_techniques_6940(&mut renderer, &mut globals, &mut data, &heap, &mut com);
    assert!(com.log.is_empty());
    assert_eq!((data.descriptors[0][10], data.descriptors[1][10]), (0, 0));
    assert_eq!(globals.hresult, CANARY);
}

#[test]
fn techniques_null_device_faults() {
    let (mut renderer, mut globals, heap) = technique_setup();
    globals.device = 0;
    let mut data = two_descriptors();
    // The first record is a texture-stage state: the cache is written, then
    // the vtable load faults.
    let text = panic_text(|| {
        select_techniques_6940(
            &mut renderer,
            &mut globals,
            &mut data,
            &heap,
            &mut Mock::default(),
        );
    });
    assert!(text.contains("RVA 0x6a43"), "{text}");
    // A render-state record faults before its cache write.
    let (mut renderer, mut globals, heap) = technique_setup();
    globals.device = 0;
    let mut data = two_descriptors();
    let start = ((data.descriptors[0][2] - 0x1003_47d0) / 4) as usize;
    data.record_lists[start] = u32::MAX;
    data.record_lists[start + 1] = 9;
    let text = panic_text(|| {
        select_techniques_6940(
            &mut renderer,
            &mut globals,
            &mut data,
            &heap,
            &mut Mock::default(),
        );
    });
    assert!(text.contains("RVA 0x6a5c"), "{text}");
}

// ---------------------------------------------------------------------------
// 0x6be0

#[test]
fn resync_compares_with_a_stale_local() {
    let mut renderer = [0; 0x8cc / 4];
    renderer[0x110 / 4] = 1;
    // Only states 1 and 2 managed.
    for state in 3..156 {
        let offset = 0x38c + state;
        renderer[offset / 4] |= 1 << (offset % 4 * 8);
    }
    renderer[(0x11c + 4) / 4] = OBJ;
    renderer[(0x11c + 8) / 4] = 5;
    renderer[0x7c / 4] = 2;
    let mut globals = new_globals();
    globals.device = DEVICE;
    let mut com = Mock {
        // GetRenderState(1) fails without writing: v is still `this`, equal
        // to the cache. GetRenderState(2) fails too: v still `this` ≠ 5.
        render_states: VecDeque::from([(1, 0x8000_4005, None), (2, 0x8000_4005, None)]),
        ..Mock::default()
    };
    resync_states_6be0(&mut renderer, &mut globals, &mut com, OBJ);
    let mut expected = vec![get_rs(DEVICE, 1), get_rs(DEVICE, 2), rs(DEVICE, 2, 5)];
    for stage in 0..2 {
        for kind in 1..=24 {
            expected.push(get_tss(DEVICE, stage, kind));
        }
    }
    assert_eq!(com.log, expected);
    assert_eq!(globals.hresult, 0);
    // The resets: RS 7, 15, 16, 19, 20, 22, 24, 25, 26 (= +0x110), 27, 29, 137 and +0xf4.
    let rs_of = |s: usize| renderer[(0x11c + 4 * s) / 4];
    let resets: Vec<u32> = [7, 15, 16, 19, 20, 22, 24, 25, 26, 27, 29, 137]
        .iter()
        .map(|&s| rs_of(s))
        .collect();
    assert_eq!(resets, [1, 1, 0, 2, 1, 1, 1, 7, 1, 0, 1, 0]);

    // +0x7c = 0: no GetTextureStageState.
    renderer[0x7c / 4] = 0;
    let mut com = Mock::default();
    resync_states_6be0(&mut renderer, &mut globals, &mut com, OBJ);
    assert!(com.log.iter().all(|c| !c.starts_with("GetTexture")));
}

// ---------------------------------------------------------------------------
// Release 0x7d80, 0x6580, 0x9160

// A constructed-looking renderer in the heap with every releasable part.
fn live_renderer(fullscreen: bool) -> (Globals, Drivers, CtorData, Heap) {
    let mut heap = Heap::default();
    let mut object = vec![0; 0x8cc / 4];
    object[0] = 0x1234;
    object[1] = 1;
    object[0x08 / 4] = Z;
    object[0x0c / 4] = PRIMARY;
    object[0x10 / 4] = BACK;
    object[0x14 / 4] = D3D;
    object[0x68 / 4] = 0x0500_0068;
    object[0x74 / 4] = 0x0500_0074;
    // Techniques 0, 3 (handle 0 still deleted) and 13; 5 has a handle only.
    object[0x80 / 4] = DESCRIPTORS_VA;
    object[0xb8 / 4] = 1;
    object[0x8c / 4] = DESCRIPTORS_VA + 0x58;
    object[0xc4 / 4] = 0;
    object[0xb4 / 4] = DESCRIPTORS_VA + 0x34c;
    object[0xec / 4] = 13;
    object[0xcc / 4] = 6;
    // VB slots 1 and 4.
    object[(0x748 + 0x1c) / 4] = 0x0600_0001;
    object[(0x748 + 0x70) / 4] = 0x0600_0004;
    for k in 0..6 {
        object[(0x748 + 0x1c * k + 0x10) / 4] = 0x99;
        object[(0x748 + 0x1c * k + 0x18) / 4] = 0x99;
    }
    // Aligned blocks +0x898 and +0x8a0 with their raw addresses in front.
    object[0x898 / 4] = 0x0400_0010;
    object[0x8a0 / 4] = 0x0410_0010;
    heap.blocks
        .insert(0x0400_0000, vec![0, 0, 0, 0x0400_0000, 0]);
    heap.blocks
        .insert(0x0410_0000, vec![0, 0, 0, 0x0410_0000, 0]);
    object[0x114 / 4] = u32::from(!fullscreen);
    object[0x118 / 4] = if fullscreen { 0x0100_0001 } else { 1 };
    heap.blocks.insert(OBJ, object);
    // .data 0x3a198 block (raw 0x03000000, p 0x03000020) and the mode array.
    heap.blocks.insert(0x0300_0000, vec![0; 0x814 / 4]);
    heap.set_word(0x0300_001c, 0x0300_0000, 0);
    heap.blocks.insert(MODE_ARRAY_AT, MODE_ARRAY.to_vec());
    let mut globals = new_globals();
    globals.draw = DRAW;
    globals.device = DEVICE;
    globals.window = WINDOW;
    let drivers = Drivers {
        renderer: OBJ,
        modes: MODE_ARRAY_AT,
        ..Drivers::default()
    };
    let mut data = data();
    data.dispatch[ALIGNED_BLOCK] = 0x0300_0020;
    (globals, drivers, data, heap)
}

#[test]
fn release_above_zero_only_counts() {
    let (mut globals, mut drivers, mut data, mut heap) = live_renderer(false);
    heap.set_word(OBJ + 4, 2, 0);
    let mut com = Mock::default();
    let n = release_7d80(
        &mut globals,
        &mut drivers,
        &mut data,
        &mut heap,
        &mut ResourceLists::default(),
        &mut com,
        OBJ,
    );
    assert_eq!(n, 1);
    assert_eq!(heap.word(OBJ + 4, 0), 1);
    assert!(com.log.is_empty());
    assert_eq!(drivers.renderer, OBJ);
}

#[test]
fn release_to_zero_tears_everything_down() {
    for fullscreen in [false, true] {
        let (mut globals, mut drivers, mut data, mut heap) = live_renderer(fullscreen);
        let mut com = Mock::default();
        let n = release_7d80(
            &mut globals,
            &mut drivers,
            &mut data,
            &mut heap,
            &mut ResourceLists::default(),
            &mut com,
            OBJ,
        );
        assert_eq!(n, 0);
        let mut expected = vec![
            // 0x6580: the two aligned blocks by their raw address.
            "free 0x4000000".to_string(),
            "free 0x4100000".into(),
            // 0x9160: textures +0x74, +0x70 (0), +0x6c (0), +0x68 (stand-in
            // for Release 0x10120)
            "TextureReleaseStandIn 0x5000074".into(),
            "TextureReleaseStandIn 0x5000068".into(),
            // state blocks of techniques with a pointer
            format!("DeleteStateBlock {DEVICE:#x} 1"),
            format!("DeleteStateBlock {DEVICE:#x} 0"),
            format!("DeleteStateBlock {DEVICE:#x} 13"),
            format!("ReleaseDevice {DEVICE:#x}"),
            format!("DeleteAttachedSurface {BACK:#x} 0x0 {Z:#x}"),
            format!("ReleaseSurface {Z:#x}"),
            format!("ReleaseSurface {BACK:#x}"),
            format!("ReleaseSurface {PRIMARY:#x}"),
            "ReleaseVertexBuffer 0x6000001".into(),
            "ReleaseVertexBuffer 0x6000004".into(),
            format!("ReleaseD3D {D3D:#x}"),
        ];
        if fullscreen {
            expected.push(format!("RestoreDisplayMode {DRAW:#x}"));
            expected.push(format!("SetCooperativeLevel {DRAW:#x} {WINDOW:#x} 0x8"));
        }
        expected.extend([
            format!("ReleaseDraw {DRAW:#x}"),
            // 0x2b50 of .data 0x3a198, operator delete of 0x3a498 and of this.
            "free 0x3000000".into(),
            format!("delete {MODE_ARRAY_AT:#x}"),
            format!("delete {OBJ:#x}"),
        ]);
        assert_eq!(com.log, expected, "fullscreen {fullscreen}");
        assert!(heap.blocks.is_empty());
        assert_eq!((globals.draw, globals.device), (0, 0));
        assert_eq!(
            (
                drivers.renderer,
                drivers.modes,
                data.dispatch[ALIGNED_BLOCK]
            ),
            (0, 0, 0)
        );
        assert_eq!(globals.hresult, 0);
    }
}

#[test]
fn device_teardown_keeps_technique_pointers() {
    let (mut globals, _, _, mut heap) = live_renderer(true);
    let mut renderer = load_renderer(&heap, OBJ, 0);
    let mut com = Mock::default();
    release_device_9160(
        &mut renderer,
        &mut globals,
        &mut heap,
        &mut ResourceLists::default(),
        &mut com,
    );
    // Handles cleared, pointers kept (5 had a handle but no pointer).
    assert_eq!(renderer[0x80 / 4], DESCRIPTORS_VA);
    assert_eq!(renderer[0xb4 / 4], DESCRIPTORS_VA + 0x34c);
    assert_eq!(
        (renderer[0xb8 / 4], renderer[0xec / 4], renderer[0xcc / 4]),
        (0, 0, 6)
    );
    // Byte +0x11b stays after RestoreDisplayMode.
    assert_eq!(renderer[0x118 / 4], 0x0100_0001);
    for k in 0..6 {
        let base = (0x748 + 0x1c * k) / 4;
        assert_eq!(
            (renderer[base], renderer[base + 4], renderer[base + 6]),
            (0, 0, 0)
        );
    }
    assert_eq!(renderer[0x08 / 4..0x18 / 4], [0; 4]);
    assert_eq!(globals.draw, DRAW);
}

#[test]
fn destroy_with_disable_d3d_calls_and_nothing_left() {
    let (mut globals, mut drivers, mut data, mut heap) = live_renderer(false);
    data.dispatch[DISABLE_D3D_CALLS] = 1;
    data.dispatch[ALIGNED_BLOCK] = 0;
    globals.draw = 0;
    drivers.modes = 0;
    let mut renderer = load_renderer(&heap, OBJ, 0);
    let mut com = Mock::default();
    destroy_6580(
        &mut renderer,
        &mut globals,
        &mut drivers,
        &mut data,
        &mut heap,
        &mut ResourceLists::default(),
        &mut com,
    );
    assert_eq!(com.log, ["free 0x4000000", "free 0x4100000", "delete 0x0"]);
    assert_eq!(renderer[0], RENDERER_VTABLE);
    assert_eq!((renderer[0x898 / 4], renderer[0x8a0 / 4]), (0, 0));
    // 0x9160 skipped: the device objects stay.
    assert_eq!(renderer[0x08 / 4], Z);
    assert_eq!(globals.device, DEVICE);
}

#[test]
fn device_teardown_null_pointers_fault() {
    let (mut globals, _, _, mut heap) = live_renderer(false);
    let mut renderer = load_renderer(&heap, OBJ, 0);
    globals.device = 0;
    let text = panic_text(|| {
        release_device_9160(
            &mut renderer,
            &mut globals,
            &mut heap,
            &mut ResourceLists::default(),
            &mut Mock::default(),
        );
    });
    assert!(text.contains("RVA 0x91bc"), "{text}");
    let (mut globals, _, _, mut heap) = live_renderer(false);
    let mut renderer = load_renderer(&heap, OBJ, 0);
    renderer[0x10 / 4] = 0;
    let text = panic_text(|| {
        release_device_9160(
            &mut renderer,
            &mut globals,
            &mut heap,
            &mut ResourceLists::default(),
            &mut Mock::default(),
        );
    });
    assert!(text.contains("RVA 0x91f2"), "{text}");
}

// 0x9160 on live_renderer(true) without technique pointers: the full call
// list, from which each skipped branch removes its calls.
fn teardown_calls() -> Vec<String> {
    vec![
        "TextureReleaseStandIn 0x5000074".into(),
        "TextureReleaseStandIn 0x5000068".into(),
        format!("ReleaseDevice {DEVICE:#x}"),
        format!("DeleteAttachedSurface {BACK:#x} 0x0 {Z:#x}"),
        format!("ReleaseSurface {Z:#x}"),
        format!("ReleaseSurface {BACK:#x}"),
        format!("ReleaseSurface {PRIMARY:#x}"),
        "ReleaseVertexBuffer 0x6000001".into(),
        "ReleaseVertexBuffer 0x6000004".into(),
        format!("ReleaseD3D {D3D:#x}"),
        format!("RestoreDisplayMode {DRAW:#x}"),
        format!("SetCooperativeLevel {DRAW:#x} {WINDOW:#x} 0x8"),
    ]
}

#[test]
fn device_teardown_skips_null_objects() {
    let device_calls = [format!("ReleaseDevice {DEVICE:#x}")];
    let z_calls = [
        format!("DeleteAttachedSurface {BACK:#x} 0x0 {Z:#x}"),
        format!("ReleaseSurface {Z:#x}"),
    ];
    let back_calls = [format!("ReleaseSurface {BACK:#x}")];
    let primary_calls = [format!("ReleaseSurface {PRIMARY:#x}")];
    let d3d_calls = [format!("ReleaseD3D {D3D:#x}")];
    // (case, cleared words of the object, device 0, draw 0, calls removed)
    let cases: [(&str, &[usize], bool, bool, Vec<String>); 6] = [
        // 0x91da: no device, no ReleaseDevice (no technique pointers, so the
        // DeleteStateBlock loop does not load the device).
        ("device", &[], true, false, device_calls.to_vec()),
        // 0x91ed: no Z buffer, the back buffer is not dereferenced for it.
        ("z", &[0x08], false, false, z_calls.to_vec()),
        // 0x920c: no back buffer (and no Z buffer, which would fault @0x91f2).
        (
            "back",
            &[0x08, 0x10],
            false,
            false,
            [z_calls.to_vec(), back_calls.to_vec()].concat(),
        ),
        // 0x921c: no primary surface.
        ("primary", &[0x0c], false, false, primary_calls.to_vec()),
        // 0x9253: no IDirect3D7.
        ("d3d", &[0x14], false, false, d3d_calls.to_vec()),
        // 0x9265: no IDirectDraw7, return before RestoreDisplayMode and
        // SetCooperativeLevel although +0x11b is set and +0x114 is 0.
        (
            "draw",
            &[],
            false,
            true,
            vec![
                format!("RestoreDisplayMode {DRAW:#x}"),
                format!("SetCooperativeLevel {DRAW:#x} {WINDOW:#x} 0x8"),
            ],
        ),
    ];
    for (case, cleared, no_device, no_draw, removed) in cases {
        let (mut globals, _, _, mut heap) = live_renderer(true);
        let mut renderer = load_renderer(&heap, OBJ, 0);
        renderer[0x80 / 4..0xb8 / 4].fill(0);
        for &offset in cleared {
            renderer[offset / 4] = 0;
        }
        if no_device {
            globals.device = 0;
        }
        if no_draw {
            globals.draw = 0;
        }
        let mut com = Mock::default();
        release_device_9160(
            &mut renderer,
            &mut globals,
            &mut heap,
            &mut ResourceLists::default(),
            &mut com,
        );
        let expected: Vec<String> = teardown_calls()
            .into_iter()
            .filter(|call| !removed.contains(call))
            .collect();
        assert_eq!(com.log, expected, "{case}");
        assert_eq!(renderer[0x08 / 4..0x18 / 4], [0; 4], "{case}");
        assert_eq!(globals.device, 0, "{case}");
        // No technique pointer: the handles stay (5 has one).
        assert_eq!(renderer[0xcc / 4], 6, "{case}");
        if no_draw {
            // 0x9265 returns before any store to 0x3a464.
            assert_eq!(globals.hresult, CANARY, "{case}");
            assert_eq!(globals.draw, 0, "{case}");
        } else {
            assert_eq!(globals.hresult, 0, "{case}");
            assert_eq!(globals.draw, DRAW, "{case}");
        }
    }
}

#[test]
fn destroy_frees_only_the_aligned_blocks_present() {
    // 0x6594: +0x898 = 0; 0x65b0: +0x8a0 = 0.
    for (first, second, expected) in [
        (0, 0x0410_0010, vec!["free 0x4100000", "delete 0x0"]),
        (0x0400_0010, 0, vec!["free 0x4000000", "delete 0x0"]),
        (0, 0, vec!["delete 0x0"]),
    ] {
        let (mut globals, mut drivers, mut data, mut heap) = live_renderer(false);
        data.dispatch[DISABLE_D3D_CALLS] = 1;
        data.dispatch[ALIGNED_BLOCK] = 0;
        globals.draw = 0;
        drivers.modes = 0;
        let mut renderer = load_renderer(&heap, OBJ, 0);
        renderer[0] = 0x1234;
        renderer[0x898 / 4] = first;
        renderer[0x8a0 / 4] = second;
        let mut com = Mock::default();
        destroy_6580(
            &mut renderer,
            &mut globals,
            &mut drivers,
            &mut data,
            &mut heap,
            &mut ResourceLists::default(),
            &mut com,
        );
        assert_eq!(com.log, expected, "{first:#x} {second:#x}");
        // The vtable store @0x658e comes before both tests.
        assert_eq!(renderer[0], RENDERER_VTABLE);
        assert_eq!((renderer[0x898 / 4], renderer[0x8a0 / 4]), (0, 0));
        // A block that was not freed stays in the heap.
        assert_eq!(heap.blocks.contains_key(&0x0400_0000), first == 0);
        assert_eq!(heap.blocks.contains_key(&0x0410_0000), second == 0);
    }
}

// ---------------------------------------------------------------------------
// Captured dumps (launch.log, Ngi32 at base 0x02600000).

// ==RECORD_LISTS: .data 0x347d0..0x36a30 after the constructor.
const RECORD_LISTS: [u32; 0x898] = [
    0x00000000, 0x00000012, 0x00000003, 0x00000000, 0x00000011, 0x00000003, 0x00000000, 0x00000010,
    0x00000005, 0xffffffff, 0x0000000f, 0x00000001, 0xffffffff, 0x00000019, 0x00000007, 0x00000000,
    0x00000004, 0x00000001, 0x00000000, 0x00000001, 0x00000001, 0x00000001, 0x00000004, 0x00000001,
    0x00000001, 0x00000001, 0x00000001, 0x00000002, 0x00000004, 0x00000001, 0x00000002, 0x00000001,
    0x00000001, 0x00000003, 0x00000004, 0x00000001, 0x00000003, 0x00000001, 0x00000001, 0x00000004,
    0x00000004, 0x00000001, 0x00000004, 0x00000001, 0x00000001, 0x00000005, 0x00000004, 0x00000001,
    0x00000005, 0x00000001, 0x00000001, 0x00000006, 0x00000004, 0x00000001, 0x00000006, 0x00000001,
    0x00000001, 0x00000007, 0x00000004, 0x00000001, 0x00000007, 0x00000001, 0x00000001, 0x00000000,
    0x00000000, 0x00000012, 0x00000003, 0x00000000, 0x00000011, 0x00000003, 0x00000000, 0x00000010,
    0x00000005, 0xffffffff, 0x0000000f, 0x00000001, 0xffffffff, 0x00000019, 0x00000007, 0x00000000,
    0x00000005, 0x00000002, 0x00000000, 0x00000006, 0x00000000, 0x00000000, 0x00000004, 0x00000002,
    0x00000000, 0x00000002, 0x00000002, 0x00000000, 0x00000003, 0x00000000, 0x00000000, 0x00000001,
    0x00000004, 0x00000001, 0x00000004, 0x00000001, 0x00000001, 0x00000001, 0x00000001, 0x00000002,
    0x00000004, 0x00000001, 0x00000002, 0x00000001, 0x00000001, 0x00000003, 0x00000004, 0x00000001,
    0x00000003, 0x00000001, 0x00000001, 0x00000004, 0x00000004, 0x00000001, 0x00000004, 0x00000001,
    0x00000001, 0x00000005, 0x00000004, 0x00000001, 0x00000005, 0x00000001, 0x00000001, 0x00000006,
    0x00000004, 0x00000001, 0x00000006, 0x00000001, 0x00000001, 0x00000007, 0x00000004, 0x00000001,
    0x00000007, 0x00000001, 0x00000001, 0x00000000, 0x00000000, 0x00000012, 0x00000001, 0x00000000,
    0x00000011, 0x00000001, 0x00000000, 0x00000010, 0x00000001, 0xffffffff, 0x0000000f, 0x00000001,
    0xffffffff, 0x00000019, 0x00000007, 0x00000000, 0x00000005, 0x00000002, 0x00000000, 0x00000006,
    0x00000000, 0x00000000, 0x00000004, 0x00000002, 0x00000000, 0x00000002, 0x00000002, 0x00000000,
    0x00000003, 0x00000000, 0x00000000, 0x00000001, 0x00000004, 0x00000001, 0x00000004, 0x00000001,
    0x00000001, 0x00000001, 0x00000001, 0x00000002, 0x00000004, 0x00000001, 0x00000002, 0x00000001,
    0x00000001, 0x00000003, 0x00000004, 0x00000001, 0x00000003, 0x00000001, 0x00000001, 0x00000004,
    0x00000004, 0x00000001, 0x00000004, 0x00000001, 0x00000001, 0x00000005, 0x00000004, 0x00000001,
    0x00000005, 0x00000001, 0x00000001, 0x00000006, 0x00000004, 0x00000001, 0x00000006, 0x00000001,
    0x00000001, 0x00000007, 0x00000004, 0x00000001, 0x00000007, 0x00000001, 0x00000001, 0x00000000,
    0x00000000, 0x00000012, 0x00000001, 0x00000000, 0x00000011, 0x00000001, 0x00000000, 0x00000010,
    0x00000001, 0xffffffff, 0x0000000f, 0x00000001, 0xffffffff, 0x00000019, 0x00000007, 0x00000000,
    0x00000005, 0x00000002, 0x00000000, 0x00000006, 0x00000000, 0x00000000, 0x00000004, 0x00000002,
    0x00000000, 0x00000002, 0x00000002, 0x00000000, 0x00000003, 0x00000000, 0x00000000, 0x00000001,
    0x00000002, 0x00000001, 0x00000012, 0x00000001, 0x00000001, 0x00000011, 0x00000001, 0x00000001,
    0x00000010, 0x00000001, 0x00000001, 0x00000005, 0x00000001, 0x00000001, 0x00000006, 0x00000000,
    0x00000001, 0x00000004, 0x00000004, 0x00000001, 0x00000002, 0x00000001, 0x00000001, 0x00000003,
    0x00000000, 0x00000001, 0x00000001, 0x00000004, 0x00000002, 0x00000004, 0x00000001, 0x00000002,
    0x00000001, 0x00000001, 0x00000003, 0x00000004, 0x00000001, 0x00000003, 0x00000001, 0x00000001,
    0x00000004, 0x00000004, 0x00000001, 0x00000004, 0x00000001, 0x00000001, 0x00000005, 0x00000004,
    0x00000001, 0x00000005, 0x00000001, 0x00000001, 0x00000006, 0x00000004, 0x00000001, 0x00000006,
    0x00000001, 0x00000001, 0x00000007, 0x00000004, 0x00000001, 0x00000007, 0x00000001, 0x00000001,
    0x00000000, 0x00000012, 0x00000003, 0x00000000, 0x00000011, 0x00000003, 0x00000000, 0x00000010,
    0x00000005, 0xffffffff, 0x0000000f, 0x00000001, 0xffffffff, 0x00000019, 0x00000007, 0x00000000,
    0x00000005, 0x00000002, 0x00000000, 0x00000006, 0x00000000, 0x00000000, 0x00000004, 0x00000004,
    0x00000000, 0x00000002, 0x00000002, 0x00000000, 0x00000003, 0x00000000, 0x00000000, 0x00000001,
    0x00000004, 0x00000001, 0x00000004, 0x00000001, 0x00000001, 0x00000001, 0x00000001, 0x00000002,
    0x00000004, 0x00000001, 0x00000002, 0x00000001, 0x00000001, 0x00000003, 0x00000004, 0x00000001,
    0x00000003, 0x00000001, 0x00000001, 0x00000004, 0x00000004, 0x00000001, 0x00000004, 0x00000001,
    0x00000001, 0x00000005, 0x00000004, 0x00000001, 0x00000005, 0x00000001, 0x00000001, 0x00000006,
    0x00000004, 0x00000001, 0x00000006, 0x00000001, 0x00000001, 0x00000007, 0x00000004, 0x00000001,
    0x00000007, 0x00000001, 0x00000001, 0x00000000, 0x00000000, 0x00000012, 0x00000003, 0x00000000,
    0x00000011, 0x00000003, 0x00000000, 0x00000010, 0x00000005, 0xffffffff, 0x0000000f, 0x00000000,
    0xffffffff, 0x00000019, 0x00000008, 0x00000000, 0x00000005, 0x00000002, 0x00000000, 0x00000006,
    0x00000000, 0x00000000, 0x00000004, 0x00000003, 0x00000000, 0x00000002, 0x00000002, 0x00000000,
    0x00000003, 0x00000000, 0x00000000, 0x00000001, 0x00000004, 0x00000001, 0x00000012, 0x00000003,
    0x00000001, 0x00000011, 0x00000003, 0x00000001, 0x00000010, 0x00000005, 0x00000001, 0x00000005,
    0x00000002, 0x00000001, 0x00000006, 0x00000001, 0x00000001, 0x00000004, 0x00000003, 0x00000001,
    0x00000002, 0x00000002, 0x00000001, 0x00000003, 0x00000001, 0x00000001, 0x00000001, 0x00000004,
    0x00000002, 0x00000004, 0x00000001, 0x00000002, 0x00000001, 0x00000001, 0x00000003, 0x00000004,
    0x00000001, 0x00000003, 0x00000001, 0x00000001, 0x00000004, 0x00000004, 0x00000001, 0x00000004,
    0x00000001, 0x00000001, 0x00000005, 0x00000004, 0x00000001, 0x00000005, 0x00000001, 0x00000001,
    0x00000006, 0x00000004, 0x00000001, 0x00000006, 0x00000001, 0x00000001, 0x00000007, 0x00000004,
    0x00000001, 0x00000007, 0x00000001, 0x00000001, 0x00000000, 0x00000012, 0x00000001, 0x00000000,
    0x00000011, 0x00000001, 0x00000000, 0x00000010, 0x00000001, 0xffffffff, 0x0000000f, 0x00000000,
    0xffffffff, 0x00000019, 0x00000008, 0x00000000, 0x00000005, 0x00000002, 0x00000000, 0x00000006,
    0x00000000, 0x00000000, 0x00000004, 0x00000002, 0x00000000, 0x00000002, 0x00000002, 0x00000000,
    0x00000003, 0x00000000, 0x00000000, 0x00000001, 0x00000002, 0x00000001, 0x00000012, 0x00000001,
    0x00000001, 0x00000011, 0x00000001, 0x00000001, 0x00000010, 0x00000001, 0x00000001, 0x00000005,
    0x00000002, 0x00000001, 0x00000006, 0x00000001, 0x00000001, 0x00000004, 0x00000002, 0x00000001,
    0x00000002, 0x00000002, 0x00000001, 0x00000003, 0x00000001, 0x00000001, 0x00000001, 0x00000004,
    0x00000002, 0x00000012, 0x00000001, 0x00000002, 0x00000011, 0x00000001, 0x00000002, 0x00000010,
    0x00000001, 0x00000002, 0x00000005, 0x00000001, 0x00000002, 0x00000006, 0x00000000, 0x00000002,
    0x00000004, 0x00000002, 0x00000002, 0x00000002, 0x00000001, 0x00000002, 0x00000003, 0x00000000,
    0x00000002, 0x00000001, 0x00000004, 0x00000003, 0x00000004, 0x00000001, 0x00000003, 0x00000001,
    0x00000001, 0x00000004, 0x00000004, 0x00000001, 0x00000004, 0x00000001, 0x00000001, 0x00000005,
    0x00000004, 0x00000001, 0x00000005, 0x00000001, 0x00000001, 0x00000006, 0x00000004, 0x00000001,
    0x00000006, 0x00000001, 0x00000001, 0x00000007, 0x00000004, 0x00000001, 0x00000007, 0x00000001,
    0x00000001, 0x00000000, 0x00000000, 0x00000012, 0x00000003, 0x00000000, 0x00000011, 0x00000003,
    0x00000000, 0x00000010, 0x00000005, 0xffffffff, 0x0000000f, 0x00000000, 0xffffffff, 0x00000019,
    0x00000008, 0x00000000, 0x00000005, 0x00000002, 0x00000000, 0x00000006, 0x00000000, 0x00000000,
    0x00000004, 0x00000002, 0x00000000, 0x00000002, 0x00000002, 0x00000000, 0x00000003, 0x00000000,
    0x00000000, 0x00000001, 0x00000002, 0x00000001, 0x00000012, 0x00000003, 0x00000001, 0x00000011,
    0x00000003, 0x00000001, 0x00000010, 0x00000005, 0x00000001, 0x00000005, 0x00000002, 0x00000001,
    0x00000006, 0x00000001, 0x00000001, 0x00000004, 0x00000002, 0x00000001, 0x00000002, 0x00000002,
    0x00000001, 0x00000003, 0x00000001, 0x00000001, 0x00000001, 0x0000000d, 0x00000002, 0x00000012,
    0x00000003, 0x00000002, 0x00000011, 0x00000003, 0x00000002, 0x00000010, 0x00000005, 0x00000002,
    0x00000005, 0x00000000, 0x00000001, 0x00000006, 0x00000001, 0x00000002, 0x00000004, 0x00000002,
    0x00000002, 0x00000002, 0x00000001, 0x00000002, 0x00000003, 0x00000000, 0x00000002, 0x00000001,
    0x00000004, 0x00000003, 0x00000004, 0x00000001, 0x00000003, 0x00000001, 0x00000001, 0x00000004,
    0x00000004, 0x00000001, 0x00000004, 0x00000001, 0x00000001, 0x00000005, 0x00000004, 0x00000001,
    0x00000005, 0x00000001, 0x00000001, 0x00000006, 0x00000004, 0x00000001, 0x00000006, 0x00000001,
    0x00000001, 0x00000007, 0x00000004, 0x00000001, 0x00000007, 0x00000001, 0x00000001, 0x00000000,
    0x00000000, 0x00000012, 0x00000001, 0x00000000, 0x00000011, 0x00000001, 0x00000000, 0x00000010,
    0x00000001, 0xffffffff, 0x0000000f, 0x00000001, 0xffffffff, 0x00000019, 0x00000007, 0x00000000,
    0x00000005, 0x00000002, 0x00000000, 0x00000006, 0x00000000, 0x00000000, 0x00000004, 0x00000004,
    0x00000000, 0x00000002, 0x00000002, 0x00000000, 0x00000003, 0x00000000, 0x00000000, 0x00000001,
    0x00000004, 0x00000001, 0x00000012, 0x00000001, 0x00000001, 0x00000011, 0x00000001, 0x00000001,
    0x00000010, 0x00000001, 0x00000001, 0x00000005, 0x00000013, 0x00000001, 0x00000006, 0x00000003,
    0x00000001, 0x00000004, 0x00000007, 0x00000001, 0x00000002, 0x00000032, 0x00000001, 0x00000003,
    0x00000002, 0x00000001, 0x00000001, 0x00000007, 0x00000002, 0x00000012, 0x00000001, 0x00000002,
    0x00000011, 0x00000001, 0x00000002, 0x00000010, 0x00000001, 0x00000002, 0x00000005, 0x00000003,
    0x00000002, 0x00000006, 0x00000003, 0x00000002, 0x00000004, 0x00000004, 0x00000002, 0x00000002,
    0x00000002, 0x00000002, 0x00000003, 0x00000002, 0x00000002, 0x00000001, 0x00000004, 0x00000003,
    0x00000012, 0x00000001, 0x00000003, 0x00000011, 0x00000001, 0x00000003, 0x00000010, 0x00000001,
    0x00000003, 0x00000005, 0x00000003, 0x00000003, 0x00000006, 0x00000003, 0x00000003, 0x00000004,
    0x00000002, 0x00000003, 0x00000002, 0x00000022, 0x00000003, 0x00000003, 0x00000002, 0x00000003,
    0x00000001, 0x00000002, 0x00000004, 0x00000012, 0x00000001, 0x00000004, 0x00000011, 0x00000001,
    0x00000004, 0x00000010, 0x00000001, 0x00000004, 0x00000005, 0x00000013, 0x00000004, 0x00000006,
    0x00000003, 0x00000004, 0x00000004, 0x00000004, 0x00000004, 0x00000002, 0x00000001, 0x00000004,
    0x00000003, 0x00000000, 0x00000004, 0x00000001, 0x00000004, 0x00000005, 0x00000012, 0x00000001,
    0x00000005, 0x00000011, 0x00000001, 0x00000005, 0x00000010, 0x00000001, 0x00000005, 0x00000005,
    0x00000013, 0x00000005, 0x00000006, 0x00000003, 0x00000005, 0x00000004, 0x00000007, 0x00000005,
    0x00000002, 0x00000000, 0x00000005, 0x00000003, 0x00000000, 0x00000005, 0x00000001, 0x00000007,
    0x00000006, 0x00000012, 0x00000001, 0x00000006, 0x00000011, 0x00000001, 0x00000006, 0x00000010,
    0x00000001, 0x00000006, 0x00000005, 0x00000003, 0x00000006, 0x00000006, 0x00000003, 0x00000006,
    0x00000004, 0x00000004, 0x00000006, 0x00000002, 0x00000003, 0x00000006, 0x00000003, 0x00000003,
    0x00000006, 0x00000001, 0x00000004, 0x00000007, 0x00000012, 0x00000001, 0x00000007, 0x00000011,
    0x00000001, 0x00000007, 0x00000010, 0x00000001, 0x00000007, 0x00000005, 0x00000003, 0x00000007,
    0x00000006, 0x00000003, 0x00000007, 0x00000004, 0x00000002, 0x00000007, 0x00000002, 0x00000003,
    0x00000007, 0x00000003, 0x00000003, 0x00000007, 0x00000001, 0x00000002, 0x00000000, 0x00000012,
    0x00000003, 0x00000000, 0x00000011, 0x00000003, 0x00000000, 0x00000010, 0x00000005, 0xffffffff,
    0x0000000f, 0x00000000, 0xffffffff, 0x00000019, 0x00000008, 0x00000000, 0x00000005, 0x00000002,
    0x00000000, 0x00000006, 0x00000000, 0x00000000, 0x00000004, 0x00000002, 0x00000000, 0x00000002,
    0x00000002, 0x00000000, 0x00000003, 0x00000000, 0x00000000, 0x00000001, 0x00000002, 0x00000001,
    0x00000012, 0x00000003, 0x00000001, 0x00000011, 0x00000003, 0x00000001, 0x00000010, 0x00000005,
    0x00000001, 0x00000005, 0x00000002, 0x00000001, 0x00000006, 0x00000001, 0x00000001, 0x00000004,
    0x00000002, 0x00000001, 0x00000002, 0x00000002, 0x00000001, 0x00000003, 0x00000001, 0x00000001,
    0x00000001, 0x0000000c, 0x00000002, 0x00000012, 0x00000003, 0x00000002, 0x00000011, 0x00000003,
    0x00000002, 0x00000010, 0x00000005, 0x00000002, 0x00000005, 0x00000000, 0x00000002, 0x00000006,
    0x00000001, 0x00000002, 0x00000004, 0x00000002, 0x00000002, 0x00000002, 0x00000001, 0x00000002,
    0x00000003, 0x00000000, 0x00000002, 0x00000001, 0x00000004, 0x00000003, 0x00000004, 0x00000001,
    0x00000003, 0x00000001, 0x00000001, 0x00000004, 0x00000004, 0x00000001, 0x00000004, 0x00000001,
    0x00000001, 0x00000005, 0x00000004, 0x00000001, 0x00000005, 0x00000001, 0x00000001, 0x00000006,
    0x00000004, 0x00000001, 0x00000006, 0x00000001, 0x00000001, 0x00000007, 0x00000004, 0x00000001,
    0x00000007, 0x00000001, 0x00000001, 0x00000000, 0x00000000, 0x00000012, 0x00000001, 0x00000000,
    0x00000011, 0x00000001, 0x00000000, 0x00000010, 0x00000001, 0xffffffff, 0x0000000f, 0x00000001,
    0xffffffff, 0x00000019, 0x00000007, 0x00000000, 0x00000005, 0x00000002, 0x00000000, 0x00000006,
    0x00000000, 0x00000000, 0x00000004, 0x00000004, 0x00000000, 0x00000002, 0x00000002, 0x00000000,
    0x00000003, 0x00000000, 0x00000000, 0x00000001, 0x00000004, 0x00000001, 0x00000012, 0x00000001,
    0x00000001, 0x00000011, 0x00000001, 0x00000001, 0x00000010, 0x00000001, 0x00000001, 0x00000005,
    0x00000013, 0x00000001, 0x00000006, 0x00000003, 0x00000001, 0x00000004, 0x00000007, 0x00000001,
    0x00000002, 0x00000030, 0x00000001, 0x00000003, 0x00000000, 0x00000001, 0x00000001, 0x00000007,
    0x00000002, 0x00000012, 0x00000001, 0x00000002, 0x00000011, 0x00000001, 0x00000002, 0x00000010,
    0x00000001, 0x00000002, 0x00000005, 0x00000003, 0x00000002, 0x00000006, 0x00000003, 0x00000002,
    0x00000004, 0x00000004, 0x00000002, 0x00000002, 0x00000002, 0x00000002, 0x00000003, 0x00000002,
    0x00000002, 0x00000001, 0x00000004, 0x00000003, 0x00000012, 0x00000001, 0x00000003, 0x00000011,
    0x00000001, 0x00000003, 0x00000010, 0x00000001, 0x00000003, 0x00000005, 0x00000003, 0x00000003,
    0x00000006, 0x00000003, 0x00000003, 0x00000004, 0x00000002, 0x00000003, 0x00000002, 0x00000020,
    0x00000003, 0x00000003, 0x00000000, 0x00000003, 0x00000001, 0x00000002, 0x00000004, 0x00000012,
    0x00000001, 0x00000004, 0x00000011, 0x00000001, 0x00000004, 0x00000010, 0x00000001, 0x00000004,
    0x00000005, 0x00000001, 0x00000004, 0x00000006, 0x00000000, 0x00000004, 0x00000004, 0x00000004,
    0x00000004, 0x00000002, 0x00000001, 0x00000004, 0x00000003, 0x00000000, 0x00000004, 0x00000001,
    0x00000004, 0x00000005, 0x00000012, 0x00000001, 0x00000005, 0x00000011, 0x00000001, 0x00000005,
    0x00000010, 0x00000001, 0x00000005, 0x00000005, 0x00000013, 0x00000005, 0x00000006, 0x00000003,
    0x00000005, 0x00000004, 0x00000007, 0x00000005, 0x00000002, 0x00000000, 0x00000005, 0x00000003,
    0x00000000, 0x00000005, 0x00000001, 0x00000007, 0x00000006, 0x00000012, 0x00000001, 0x00000006,
    0x00000011, 0x00000001, 0x00000006, 0x00000010, 0x00000001, 0x00000006, 0x00000005, 0x00000003,
    0x00000006, 0x00000006, 0x00000003, 0x00000006, 0x00000004, 0x00000004, 0x00000006, 0x00000002,
    0x00000003, 0x00000006, 0x00000003, 0x00000003, 0x00000006, 0x00000001, 0x00000004, 0x00000007,
    0x00000012, 0x00000001, 0x00000007, 0x00000011, 0x00000001, 0x00000007, 0x00000010, 0x00000001,
    0x00000007, 0x00000005, 0x00000003, 0x00000007, 0x00000006, 0x00000003, 0x00000007, 0x00000004,
    0x00000002, 0x00000007, 0x00000002, 0x00000003, 0x00000007, 0x00000003, 0x00000003, 0x00000007,
    0x00000001, 0x00000002, 0x00000000, 0x00000012, 0x00000001, 0x00000000, 0x00000011, 0x00000001,
    0x00000000, 0x00000010, 0x00000001, 0xffffffff, 0x0000000f, 0x00000000, 0xffffffff, 0x00000019,
    0x00000008, 0x00000000, 0x0000000b, 0x00000000, 0x00000000, 0x00000005, 0x00000012, 0x00000000,
    0x00000004, 0x00000002, 0x00000000, 0x00000002, 0x00000002, 0x00000000, 0x00000001, 0x00000002,
    0x00000001, 0x00000012, 0x00000001, 0x00000001, 0x00000011, 0x00000001, 0x00000001, 0x00000010,
    0x00000001, 0x00000001, 0x0000000b, 0x00000001, 0x00000001, 0x00000005, 0x00000002, 0x00000001,
    0x00000006, 0x00000001, 0x00000001, 0x00000004, 0x00000008, 0x00000001, 0x00000002, 0x00000002,
    0x00000001, 0x00000001, 0x00000002, 0x00000002, 0x00000012, 0x00000001, 0x00000002, 0x00000011,
    0x00000001, 0x00000002, 0x00000010, 0x00000001, 0x00000002, 0x00000004, 0x00000001, 0x00000002,
    0x00000002, 0x00000031, 0x00000002, 0x00000003, 0x00000000, 0x00000002, 0x00000001, 0x00000009,
    0x00000003, 0x00000012, 0x00000001, 0x00000003, 0x00000011, 0x00000001, 0x00000003, 0x00000010,
    0x00000001, 0x00000003, 0x0000000b, 0x00000000, 0x00000003, 0x00000002, 0x00000002, 0x00000003,
    0x00000003, 0x00000001, 0x00000003, 0x00000001, 0x00000004, 0x00000004, 0x00000004, 0x00000001,
    0x00000004, 0x00000001, 0x00000001, 0x00000005, 0x00000004, 0x00000001, 0x00000005, 0x00000001,
    0x00000001, 0x00000006, 0x00000004, 0x00000001, 0x00000006, 0x00000001, 0x00000001, 0x00000007,
    0x00000004, 0x00000001, 0x00000007, 0x00000001, 0x00000001, 0x00000000, 0x00000000, 0x00000012,
    0x00000003, 0x00000000, 0x00000011, 0x00000003, 0x00000000, 0x00000010, 0x00000005, 0xffffffff,
    0x0000000f, 0x00000001, 0xffffffff, 0x00000019, 0x00000007, 0x00000000, 0x00000005, 0x00000002,
    0x00000000, 0x00000006, 0x00000000, 0x00000000, 0x00000004, 0x00000003, 0x00000000, 0x00000002,
    0x00000002, 0x00000000, 0x00000003, 0x00000000, 0x00000000, 0x00000001, 0x00000004, 0x00000001,
    0x00000004, 0x00000001, 0x00000001, 0x00000001, 0x00000001, 0x00000002, 0x00000004, 0x00000001,
    0x00000002, 0x00000001, 0x00000001, 0x00000003, 0x00000004, 0x00000001, 0x00000003, 0x00000001,
    0x00000001, 0x00000004, 0x00000004, 0x00000001, 0x00000004, 0x00000001, 0x00000001, 0x00000005,
    0x00000004, 0x00000001, 0x00000005, 0x00000001, 0x00000001, 0x00000006, 0x00000004, 0x00000001,
    0x00000006, 0x00000001, 0x00000001, 0x00000007, 0x00000004, 0x00000001, 0x00000007, 0x00000001,
    0x00000001, 0x00000000, 0x00000000, 0x00000012, 0x00000001, 0x00000000, 0x00000011, 0x00000001,
    0x00000000, 0x00000010, 0x00000001, 0xffffffff, 0x0000000f, 0x00000001, 0xffffffff, 0x00000019,
    0x00000007, 0x00000000, 0x00000005, 0x00000000, 0x00000000, 0x00000006, 0x00000002, 0x00000000,
    0x00000004, 0x00000002, 0x00000000, 0x00000002, 0x00000002, 0x00000000, 0x00000003, 0x00000000,
    0x00000000, 0x00000001, 0x00000004, 0x00000001, 0x00000004, 0x00000001, 0x00000001, 0x00000001,
    0x00000001, 0x00000002, 0x00000004, 0x00000001, 0x00000002, 0x00000001, 0x00000001, 0x00000003,
    0x00000004, 0x00000001, 0x00000003, 0x00000001, 0x00000001, 0x00000004, 0x00000004, 0x00000001,
    0x00000004, 0x00000001, 0x00000001, 0x00000005, 0x00000004, 0x00000001, 0x00000005, 0x00000001,
    0x00000001, 0x00000006, 0x00000004, 0x00000001, 0x00000006, 0x00000001, 0x00000001, 0x00000007,
    0x00000004, 0x00000001, 0x00000007, 0x00000001, 0x00000001, 0x00000000, 0x00000000, 0x00000012,
    0x00000003, 0x00000000, 0x00000011, 0x00000003, 0x00000000, 0x00000010, 0x00000005, 0xffffffff,
    0x0000000f, 0x00000000, 0xffffffff, 0x00000019, 0x00000008, 0x00000000, 0x00000005, 0x00000002,
    0x00000000, 0x00000006, 0x00000000, 0x00000000, 0x00000004, 0x00000003, 0x00000000, 0x00000002,
    0x00000002, 0x00000000, 0x00000003, 0x00000000, 0x00000000, 0x00000001, 0x00000004, 0x00000001,
    0x00000012, 0x00000003, 0x00000001, 0x00000011, 0x00000003, 0x00000001, 0x00000010, 0x00000005,
    0x00000001, 0x00000005, 0x00000002, 0x00000001, 0x00000006, 0x00000001, 0x00000001, 0x00000004,
    0x00000003, 0x00000001, 0x00000002, 0x00000002, 0x00000001, 0x00000003, 0x00000001, 0x00000001,
    0x00000001, 0x00000005, 0x00000002, 0x00000004, 0x00000001, 0x00000002, 0x00000001, 0x00000001,
    0x00000003, 0x00000004, 0x00000001, 0x00000003, 0x00000001, 0x00000001, 0x00000004, 0x00000004,
    0x00000001, 0x00000004, 0x00000001, 0x00000001, 0x00000005, 0x00000004, 0x00000001, 0x00000005,
    0x00000001, 0x00000001, 0x00000006, 0x00000004, 0x00000001, 0x00000006, 0x00000001, 0x00000001,
    0x00000007, 0x00000004, 0x00000001, 0x00000007, 0x00000001, 0x00000001, 0x00000000, 0x00000012,
    0x00000001, 0x00000000, 0x00000011, 0x00000001, 0x00000000, 0x00000010, 0x00000001, 0xffffffff,
    0x0000000f, 0x00000000, 0xffffffff, 0x00000019, 0x00000008, 0x00000000, 0x00000005, 0x00000002,
    0x00000000, 0x00000006, 0x00000000, 0x00000000, 0x00000004, 0x00000002, 0x00000000, 0x00000002,
    0x00000002, 0x00000000, 0x00000003, 0x00000000, 0x00000000, 0x00000001, 0x00000002, 0x00000001,
    0x00000012, 0x00000001, 0x00000001, 0x00000011, 0x00000001, 0x00000001, 0x00000010, 0x00000001,
    0x00000001, 0x00000005, 0x00000002, 0x00000001, 0x00000006, 0x00000001, 0x00000001, 0x00000004,
    0x00000002, 0x00000001, 0x00000002, 0x00000002, 0x00000001, 0x00000003, 0x00000001, 0x00000001,
    0x00000001, 0x00000005, 0x00000002, 0x00000012, 0x00000001, 0x00000002, 0x00000011, 0x00000001,
    0x00000002, 0x00000010, 0x00000001, 0x00000002, 0x00000005, 0x00000001, 0x00000002, 0x00000006,
    0x00000000, 0x00000002, 0x00000004, 0x00000002, 0x00000002, 0x00000002, 0x00000001, 0x00000002,
    0x00000003, 0x00000000, 0x00000002, 0x00000001, 0x00000004, 0x00000003, 0x00000004, 0x00000001,
    0x00000003, 0x00000001, 0x00000001, 0x00000004, 0x00000004, 0x00000001, 0x00000004, 0x00000001,
    0x00000001, 0x00000005, 0x00000004, 0x00000001, 0x00000005, 0x00000001, 0x00000001, 0x00000006,
    0x00000004, 0x00000001, 0x00000006, 0x00000001, 0x00000001, 0x00000007, 0x00000004, 0x00000001,
    0x00000007, 0x00000001, 0x00000001, 0x00000000, 0x00000000, 0x00000012, 0x00000003, 0x00000000,
    0x00000011, 0x00000003, 0x00000000, 0x00000010, 0x00000005, 0xffffffff, 0x0000000f, 0x00000001,
    0xffffffff, 0x00000019, 0x00000007, 0x00000000, 0x00000005, 0x00000002, 0x00000000, 0x00000006,
    0x00000001, 0x00000000, 0x00000004, 0x00000002, 0x00000000, 0x00000002, 0x00000002, 0x00000000,
    0x00000003, 0x00000001, 0x00000000, 0x00000001, 0x00000016, 0x00000001, 0x00000012, 0x00000003,
    0x00000001, 0x00000011, 0x00000003, 0x00000001, 0x00000010, 0x00000005, 0x00000001, 0x00000005,
    0x00000002, 0x00000001, 0x00000006, 0x00000000, 0x00000001, 0x00000004, 0x00000003, 0x00000001,
    0x00000002, 0x00000002, 0x00000001, 0x00000003, 0x00000000, 0x00000001, 0x00000001, 0x00000004,
    0x00000002, 0x00000004, 0x00000001, 0x00000002, 0x00000001, 0x00000001, 0x00000003, 0x00000004,
    0x00000001, 0x00000003, 0x00000001, 0x00000001, 0x00000004, 0x00000004, 0x00000001, 0x00000004,
    0x00000001, 0x00000001, 0x00000005, 0x00000004, 0x00000001, 0x00000005, 0x00000001, 0x00000001,
    0x00000006, 0x00000004, 0x00000001, 0x00000006, 0x00000001, 0x00000001, 0x00000007, 0x00000004,
    0x00000001, 0x00000007, 0x00000001, 0x00000001, 0x00000000, 0x00000012, 0x00000003, 0x00000000,
    0x00000011, 0x00000003, 0x00000000, 0x00000010, 0x00000005, 0xffffffff, 0x0000000f, 0x00000001,
    0xffffffff, 0x00000019, 0x00000007, 0x00000000, 0x00000005, 0x00000002, 0x00000000, 0x00000006,
    0x00000001, 0x00000000, 0x00000004, 0x00000002, 0x00000000, 0x00000002, 0x00000002, 0x00000000,
    0x00000003, 0x00000001, 0x00000000, 0x00000001, 0x00000017, 0x00000001, 0x00000012, 0x00000003,
    0x00000001, 0x00000011, 0x00000003, 0x00000001, 0x00000010, 0x00000005, 0x00000001, 0x00000005,
    0x00000002, 0x00000001, 0x00000006, 0x00000000, 0x00000001, 0x00000004, 0x00000003, 0x00000001,
    0x00000002, 0x00000002, 0x00000001, 0x00000003, 0x00000000, 0x00000001, 0x00000001, 0x00000004,
    0x00000002, 0x00000004, 0x00000001, 0x00000002, 0x00000001, 0x00000001, 0x00000003, 0x00000004,
    0x00000001, 0x00000003, 0x00000001, 0x00000001, 0x00000004, 0x00000004, 0x00000001, 0x00000004,
    0x00000001, 0x00000001, 0x00000005, 0x00000004, 0x00000001, 0x00000005, 0x00000001, 0x00000001,
    0x00000006, 0x00000004, 0x00000001, 0x00000006, 0x00000001, 0x00000001, 0x00000007, 0x00000004,
    0x00000001, 0x00000007, 0x00000001, 0x00000001, 0x00000000, 0x00000012, 0x00000003, 0x00000000,
    0x00000011, 0x00000003, 0x00000000, 0x00000010, 0x00000005, 0xffffffff, 0x0000000f, 0x00000001,
    0xffffffff, 0x00000019, 0x00000007, 0x00000000, 0x00000005, 0x00000002, 0x00000000, 0x00000006,
    0x00000000, 0x00000000, 0x00000004, 0x00000002, 0x00000000, 0x00000002, 0x00000002, 0x00000000,
    0x00000003, 0x00000000, 0x00000000, 0x00000001, 0x00000004, 0x00000001, 0x00000012, 0x00000003,
    0x00000001, 0x00000011, 0x00000003, 0x00000001, 0x00000010, 0x00000005, 0x00000001, 0x00000005,
    0x00000002, 0x00000001, 0x00000006, 0x00000001, 0x00000001, 0x00000004, 0x00000002, 0x00000001,
    0x00000002, 0x00000002, 0x00000001, 0x00000003, 0x00000001, 0x00000001, 0x00000001, 0x00000016,
    0x00000002, 0x00000012, 0x00000003, 0x00000002, 0x00000011, 0x00000003, 0x00000002, 0x00000010,
    0x00000005, 0x00000002, 0x00000005, 0x00000001, 0x00000002, 0x00000006, 0x00000000, 0x00000002,
    0x00000004, 0x00000002, 0x00000002, 0x00000002, 0x00000002, 0x00000002, 0x00000003, 0x00000000,
    0x00000002, 0x00000001, 0x00000007, 0x00000003, 0x00000004, 0x00000001, 0x00000003, 0x00000001,
    0x00000001, 0x00000004, 0x00000004, 0x00000001, 0x00000004, 0x00000001, 0x00000001, 0x00000005,
    0x00000004, 0x00000001, 0x00000005, 0x00000001, 0x00000001, 0x00000006, 0x00000004, 0x00000001,
    0x00000006, 0x00000001, 0x00000001, 0x00000007, 0x00000004, 0x00000001, 0x00000007, 0x00000001,
    0x00000001, 0x00000000, 0x00000000, 0x00000012, 0x00000003, 0x00000000, 0x00000011, 0x00000003,
    0x00000000, 0x00000010, 0x00000005, 0xffffffff, 0x0000000f, 0x00000001, 0xffffffff, 0x00000019,
    0x00000007, 0x00000000, 0x00000005, 0x00000002, 0x00000000, 0x00000006, 0x00000000, 0x00000000,
    0x00000004, 0x00000002, 0x00000000, 0x00000002, 0x00000002, 0x00000000, 0x00000003, 0x00000000,
    0x00000000, 0x00000001, 0x00000004, 0x00000001, 0x00000012, 0x00000003, 0x00000001, 0x00000011,
    0x00000003, 0x00000001, 0x00000010, 0x00000005, 0x00000001, 0x00000005, 0x00000002, 0x00000001,
    0x00000006, 0x00000001, 0x00000001, 0x00000004, 0x00000002, 0x00000001, 0x00000002, 0x00000002,
    0x00000001, 0x00000003, 0x00000001, 0x00000001, 0x00000001, 0x00000016, 0x00000002, 0x00000012,
    0x00000003, 0x00000002, 0x00000011, 0x00000003, 0x00000002, 0x00000010, 0x00000005, 0x00000002,
    0x00000005, 0x00000001, 0x00000002, 0x00000006, 0x00000000, 0x00000002, 0x00000004, 0x00000002,
    0x00000002, 0x00000002, 0x00000002, 0x00000002, 0x00000003, 0x00000000, 0x00000002, 0x00000001,
    0x00000007, 0x00000003, 0x00000004, 0x00000001, 0x00000003, 0x00000001, 0x00000001, 0x00000004,
    0x00000004, 0x00000001, 0x00000004, 0x00000001, 0x00000001, 0x00000005, 0x00000004, 0x00000001,
    0x00000005, 0x00000001, 0x00000001, 0x00000006, 0x00000004, 0x00000001, 0x00000006, 0x00000001,
    0x00000001, 0x00000007, 0x00000004, 0x00000001, 0x00000007, 0x00000001, 0x00000001, 0x00000000,
];

// ==DESCRIPTORS: .data 0x36a30, 20 x 0x2c bytes, list VAs relocated to BASE.
const DESCRIPTORS: [u32; 0xdc] = [
    0x00000000, 0x00000000, 0x026347d0, 0x00000015, 0x0000003f, 0x00000000, 0x00000003, 0x00000003,
    0x00000003, 0x00000003, 0x00000001, 0x00000001, 0x00000001, 0x026348d0, 0x00000019, 0x0000003f,
    0x00000000, 0x00000000, 0x00000003, 0x00000003, 0x00000003, 0x00000001, 0x00000002, 0x00000001,
    0x02634cb0, 0x00000019, 0x0000001f, 0x00000000, 0x00000000, 0x00000003, 0x00000003, 0x00000003,
    0x00000001, 0x00000002, 0x00000001, 0x02634b30, 0x00000020, 0x00000021, 0x00000000, 0x00000000,
    0x00000003, 0x00000003, 0x00000003, 0x00000001, 0x00000003, 0x00000002, 0x02634de0, 0x00000020,
    0x0000001d, 0x00000000, 0x00000000, 0x00000001, 0x00000003, 0x00000003, 0x00000001, 0x00000003,
    0x00000002, 0x02634f60, 0x00000027, 0x00000021, 0x00000000, 0x00000000, 0x00000001, 0x00000003,
    0x00000003, 0x00000001, 0x00000004, 0x00000002, 0x02635138, 0x00000027, 0x00000021, 0x00000000,
    0x00000000, 0x00000001, 0x00000003, 0x00000003, 0x00000001, 0x00000004, 0x00000002, 0x02635310,
    0x0000004a, 0x0000001c, 0x00000000, 0x00000000, 0x00000001, 0x00000003, 0x00000003, 0x00000000,
    0x00000005, 0x00000002, 0x02635688, 0x00000027, 0x00000001, 0x00000000, 0x00000000, 0x00000001,
    0x00000003, 0x00000003, 0x00000001, 0x00000005, 0x00000002, 0x02635860, 0x0000004a, 0x0000001c,
    0x00000000, 0x00000000, 0x00000001, 0x00000003, 0x00000003, 0x00000000, 0x00000006, 0x00000002,
    0x02635bd8, 0x00000029, 0x0000001c, 0x00000000, 0x00000000, 0x00000000, 0x00000003, 0x00000000,
    0x00000000, 0x00000007, 0x00000001, 0x02635dc8, 0x00000019, 0x0000001f, 0x00000000, 0x00000000,
    0x00000003, 0x00000003, 0x00000003, 0x00000001, 0x00000007, 0x00000001, 0x02635ef8, 0x00000019,
    0x00000023, 0x00000000, 0x00000000, 0x00000003, 0x00000003, 0x00000003, 0x00000001, 0x00000008,
    0x00000001, 0x02634a00, 0x00000019, 0x0000003f, 0x00000008, 0x00000000, 0x00000003, 0x00000003,
    0x00000003, 0x00000001, 0x00000009, 0x00000002, 0x02636028, 0x00000020, 0x0000001d, 0x00000000,
    0x00000000, 0x00000001, 0x00000003, 0x00000003, 0x00000001, 0x00000009, 0x00000002, 0x026361a8,
    0x00000027, 0x00000021, 0x00000000, 0x00000000, 0x00000001, 0x00000003, 0x00000003, 0x00000001,
    0x0000000a, 0x00000002, 0x02636380, 0x00000020, 0x00000001, 0x00000000, 0x00000000, 0x00000001,
    0x00000003, 0x00000003, 0x00000001, 0x0000000b, 0x00000002, 0x02636500, 0x00000020, 0x00000001,
    0x00000000, 0x00000000, 0x00000001, 0x00000003, 0x00000003, 0x00000001, 0x0000000c, 0x00000003,
    0x02636680, 0x00000027, 0x00000001, 0x00000000, 0x00000000, 0x00000001, 0x00000002, 0x00000003,
    0x00000001, 0x0000000d, 0x00000003, 0x02636858, 0x00000027, 0x00000001, 0x00000000, 0x00000000,
    0x00000001, 0x00000002, 0x00000003, 0x00000001,
];

// ==FILTER_ROWS: .data 0x36da0, 9 x 16 bytes.
const FILTER_ROWS: [u32; 0x24] = [
    0x00000005, 0x00000003, 0x00000003, 0x00000001, 0x00000002, 0x00000002, 0x00000003, 0x00000001,
    0x00000002, 0x00000001, 0x00000003, 0x00000001, 0x00000002, 0x00000002, 0x00000002, 0x00000001,
    0x00000002, 0x00000002, 0x00000001, 0x00000001, 0x00000002, 0x00000001, 0x00000002, 0x00000001,
    0x00000002, 0x00000001, 0x00000001, 0x00000001, 0x00000001, 0x00000001, 0x00000002, 0x00000001,
    0x00000001, 0x00000001, 0x00000001, 0x00000001,
];

// ==BLEND_TABLE: .data 0x346e0, 0x3c dwords.
const BLEND_TABLE: [u32; 0x3c] = [
    0x00000013, 0x00000002, 0x00000014, 0x00000001, 0x00000019, 0x00000008, 0x0000000f, 0x00000000,
    0x0000001b, 0x00000000, 0x00000013, 0x00000005, 0x00000014, 0x00000001, 0x00000019, 0x00000007,
    0x0000000f, 0x00000001, 0x0000001b, 0x00000001, 0x00000013, 0x00000005, 0x00000014, 0x00000002,
    0x00000019, 0x00000007, 0x0000000f, 0x00000001, 0x0000001b, 0x00000001, 0x00000013, 0x00000001,
    0x00000014, 0x00000003, 0x00000019, 0x00000007, 0x0000000f, 0x00000001, 0x0000001b, 0x00000001,
    0x00000013, 0x00000005, 0x00000014, 0x00000006, 0x00000019, 0x00000007, 0x0000000f, 0x00000001,
    0x0000001b, 0x00000001, 0x00000013, 0x00000009, 0x00000014, 0x00000003, 0x00000019, 0x00000007,
    0x0000000f, 0x00000001, 0x0000001b, 0x00000001,
];

// GETRS: (state, value) GetRenderState returned at 0x6c6e, in order (hr 0 each).
const GET_RENDER_STATES: [(u32, u32); 62] = [
    (2, 0xffffffff),
    (4, 0x1),
    (7, 0x0),
    (8, 0x3),
    (9, 0x2),
    (14, 0x1),
    (15, 0x1),
    (16, 0x1),
    (19, 0x2),
    (20, 0x1),
    (22, 0x3),
    (23, 0x4),
    (24, 0x0),
    (25, 0x7),
    (26, 0x0),
    (27, 0x0),
    (28, 0x0),
    (29, 0x0),
    (34, 0x0),
    (35, 0x0),
    (36, 0x0),
    (37, 0x3f800000),
    (38, 0x3f800000),
    (40, 0xffffffff),
    (48, 0x0),
    (52, 0x0),
    (53, 0x1),
    (54, 0x1),
    (55, 0x1),
    (56, 0x8),
    (57, 0x0),
    (58, 0xffffffff),
    (59, 0xffffffff),
    (60, 0xffffffff),
    (128, 0x0),
    (129, 0x0),
    (130, 0x0),
    (131, 0x0),
    (132, 0x0),
    (133, 0x0),
    (134, 0x0),
    (135, 0x0),
    (136, 0x1),
    (137, 0x1),
    (138, 0x0),
    (139, 0x0),
    (140, 0x0),
    (141, 0x1),
    (142, 0x1),
    (143, 0x0),
    (144, 0x0),
    (145, 0x1),
    (146, 0x2),
    (147, 0x0),
    (148, 0x0),
    (149, 0xffffffff),
    (150, 0xffffffff),
    (151, 0x0),
    (152, 0x0),
    (153, 0xffffffff),
    (154, 0xffffffff),
    (155, 0xffffffff),
];

// GETTSS: value GetTextureStageState returned at 0x6cd1 for stage 0..7, type 1..24 (hr 0 each).
const GET_STAGE_STATES: [[u32; 24]; 8] = [
    [
        0x4, 0x2, 0x0, 0x2, 0x2, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x1, 0x1, 0x1, 0x0, 0x5, 0x3, 0x3,
        0x0, 0x0, 0x1, 0x0, 0x0, 0x0,
    ],
    [
        0x16, 0x2, 0x1, 0x2, 0x2, 0x1, 0x0, 0x0, 0x0, 0x0, 0x0, 0x1, 0x1, 0x1, 0x0, 0x5, 0x3, 0x3,
        0x0, 0x0, 0x1, 0x0, 0x0, 0x0,
    ],
    [
        0x7, 0x2, 0x0, 0x2, 0x1, 0x0, 0x0, 0x0, 0x0, 0x0, 0x0, 0x1, 0x1, 0x1, 0x0, 0x5, 0x3, 0x3,
        0x0, 0x0, 0x1, 0x0, 0x0, 0x0,
    ],
    [
        0x1, 0x2, 0x1, 0x1, 0x2, 0x1, 0x0, 0x0, 0x0, 0x0, 0x0, 0x1, 0x1, 0x1, 0x0, 0x1, 0x1, 0x1,
        0x0, 0x0, 0x1, 0x0, 0x0, 0x0,
    ],
    [
        0x1, 0x2, 0x1, 0x1, 0x2, 0x1, 0x0, 0x0, 0x0, 0x0, 0x0, 0x1, 0x1, 0x1, 0x0, 0x1, 0x1, 0x1,
        0x0, 0x0, 0x1, 0x0, 0x0, 0x0,
    ],
    [
        0x1, 0x2, 0x1, 0x1, 0x2, 0x1, 0x0, 0x0, 0x0, 0x0, 0x0, 0x1, 0x1, 0x1, 0x0, 0x1, 0x1, 0x1,
        0x0, 0x0, 0x1, 0x0, 0x0, 0x0,
    ],
    [
        0x1, 0x2, 0x1, 0x1, 0x2, 0x1, 0x0, 0x0, 0x0, 0x0, 0x0, 0x1, 0x1, 0x1, 0x0, 0x1, 0x1, 0x1,
        0x0, 0x0, 0x1, 0x0, 0x0, 0x0,
    ],
    [
        0x1, 0x2, 0x1, 0x1, 0x2, 0x1, 0x0, 0x0, 0x0, 0x0, 0x0, 0x1, 0x1, 0x1, 0x0, 0x1, 0x1, 0x1,
        0x0, 0x0, 0x1, 0x0, 0x0, 0x0,
    ],
];

#[test]
fn device_teardown_releases_heap_textures_in_stage_order() {
    use crate::ngi32::texture_object::{release_heap, LOCKABLE_VTABLE, TEXTURE_VTABLE};

    const A: u32 = 0x0710_0000;
    const B: u32 = 0x0710_0100;
    let (mut globals, _, _, mut heap) = live_renderer(false);
    let mut renderer = load_renderer(&heap, OBJ, 0);
    renderer[0x68 / 4..0x78 / 4].fill(0);
    renderer[0x74 / 4] = B;
    renderer[0x68 / 4] = A;
    for (address, refs, next, vtable, bytes) in [
        (A, 2, 0, TEXTURE_VTABLE, 0x60),
        (B, 1, A, LOCKABLE_VTABLE, 0x88),
    ] {
        let mut words = vec![0; bytes / 4];
        words[0] = vtable;
        words[1] = refs;
        words[0x1c / 4] = next;
        heap.blocks.insert(address, words);
    }
    let mut lists = ResourceLists {
        textures: B,
        ..ResourceLists::default()
    };
    let mut com = Mock::default();
    release_device_9160(&mut renderer, &mut globals, &mut heap, &mut lists, &mut com);
    let releases: Vec<_> = com
        .log
        .iter()
        .filter(|line| line.starts_with("HeapTextureRelease"))
        .map(String::as_str)
        .collect();
    assert_eq!(
        releases,
        [
            "HeapTextureRelease 0x7100100",
            "HeapTextureRelease 0x7100000"
        ]
    );
    assert_eq!(renderer[0x68 / 4..0x78 / 4], [0; 4]);
    assert!(!heap.blocks.contains_key(&B));
    assert_eq!(lists.textures, A);
    assert_eq!(heap.word(A + 4, 0), 1);
    assert_eq!(release_heap(&mut lists, &mut heap, &mut com, A), 0);
    assert_eq!(lists.textures, 0);
    assert!(!heap.blocks.contains_key(&A));
}
