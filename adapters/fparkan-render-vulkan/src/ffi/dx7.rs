//! A DirectDraw 7 / Direct3D 7 / Win32 model that answers the Ngi32.dll
//! startup calls (`DriverCom`, `CtorCom`, `CpuWin32`) the way the original's
//! runtime answered them on this machine ([`super::dx7_profile`]).
//!
//! The model keeps state only: live COM objects with their reference
//! counts, the surfaces' descriptions and attachments, the device's render
//! and texture-stage states, transforms, viewport and state blocks. It does
//! no Vulkan work. Every call checks its arguments against what the profile
//! can answer and panics with the Ngi32 RVA of the call site when asked
//! something the capture does not cover.
//!
//! Two sets of Win32 answers: [`Dx7::captured`] answers every Win32 call
//! from the capture (the replay tests), [`Dx7::live`] makes the calls whose
//! answer depends on the running system (the game): the window rectangles,
//! ClipCursor, GetActiveWindow, the desktop metrics and depth, the registry
//! key HKCU\Software\Nikita\NgiTool, GetVersionExA, and IDirectDraw7::
//! GetDisplayMode, which answers the current desktop mode. Everything else
//! (DirectDraw caps, identifier, devices, modes, texture and Z formats, the
//! device's state answers, ValidateDevice) is the profile in both; the heap
//! blocks and COM handles are the windowed or the fullscreen launch's, by
//! the Iron_3D.ini WINDOW_MODE ([`Dx7::launch_answers`]). The live model
//! stands only at 96 DPI. It releases the cursor clip where World3D DllMain
//! 0x2820's detach does in a normal shutdown ([`Dx7::release_cursor_clip`]),
//! or when it is dropped on an error.
//!
//! Direct3D 7 state blocks (proven on this machine, docs/reference/oracle.md
//! «Блоки состояний Direct3D 7»): a Set between BeginStateBlock and
//! EndStateBlock is recorded and not applied, a Get during recording returns
//! the value from before it, and a Set equal to the current value is
//! recorded too.

use std::collections::{BTreeMap, VecDeque};

use fparkan_x87::ngi32::construct::{
    CtorCom, EnumTextureFormat, EnumZFormat, PixelFormat, ENUM_TEXTURE_FORMAT, ENUM_Z_FORMAT,
};
#[cfg(test)]
use fparkan_x87::ngi32::cpu::Processor;
use fparkan_x87::ngi32::cpu::{CpuWin32, OsVersionInfoA, SystemInfo};
use fparkan_x87::ngi32::driver::{
    Caps, DriverCom, EnumDevice, EnumDriverA, EnumDriverEx, EnumMode, Heap, Identifier,
    SurfaceDesc, ENUM_DEVICE, ENUM_DRIVER, ENUM_MODE, IID_DIRECT3D7, IID_DIRECT_DRAW7,
};

use super::dx7_files::Files;
use super::dx7_profile as profile;
use super::win32;

mod mixer;
mod sound;

/// First address of the CRT blocks the profile does not name.
const FRESH_BLOCK: u32 = 0x0a00_0000;
/// First COM handle the profile does not name.
const FRESH_HANDLE: u32 = 0x0b00_0000;
// DDSCAPS
const DDSCAPS_FLIP: u32 = 0x10;
const DDSCAPS_OFFSCREENPLAIN: u32 = 0x40;
const DDSCAPS_PRIMARYSURFACE: u32 = 0x200;
const DDSCAPS_3DDEVICE: u32 = 0x2000;
const DDSCAPS_ZBUFFER: u32 = 0x2_0000;
const DDSCAPS_BACKBUFFER: u32 = 0x4;
const DDSCAPS_COMPLEX: u32 = 0x8;
const DDSCAPS_SYSTEMMEMORY: u32 = 0x800;
const DDSCAPS_TEXTURE: u32 = 0x1000;
const DDSCAPS_MIPMAP: u32 = 0x40_0000;
// DDSCAPS2
const DDSCAPS2_MIPMAPSUBLEVEL: u32 = 0x1_0000;
// DDSD
const DDSD_PITCH: u32 = 0x8;
/// DDERR_NOTFOUND: GetAttachedSurface after the last mip level.
pub(super) const DDERR_NOTFOUND: u32 = 0x8876_00ff;
/// The Lock flags of both texture-surface callers (0xfa4c, 0x107f4):
/// DDLOCK_WAIT | DDLOCK_WRITEONLY | DDLOCK_NOSYSLOCK.
pub(super) const TEXTURE_LOCK_FLAGS: u32 = 0x821;
/// The DDSCAPS2 of GetAttachedSurface for the next mip level (0xfaf9):
/// DDSCAPS_TEXTURE | DDSCAPS_MIPMAP.
pub(super) const MIP_CAPS: [u32; 4] = [DDSCAPS_TEXTURE | DDSCAPS_MIPMAP, 0, 0, 0];
/// dwFlags of the texture description 0x101f0 writes: CAPS, HEIGHT, WIDTH,
/// PIXELFORMAT, MIPMAPCOUNT, TEXTURESTAGE.
const TEXTURE_REQUEST_FLAGS: u32 = 0x0012_1007;
/// dwCaps of that description: COMPLEX, TEXTURE, MIPMAP.
const TEXTURE_REQUEST_CAPS: u32 = DDSCAPS_COMPLEX | DDSCAPS_TEXTURE | DDSCAPS_MIPMAP;
/// Texture and vertex buffer memory at a VA fixed at creation, 16-aligned
/// (the captured lps 0x0c6d6cc0 and 0x0b4c6050 are), below
/// [`SURFACE_MEMORY_END`]. The CRT
/// blocks start at [`FRESH_BLOCK`], the COM handles at [`FRESH_HANDLE`],
/// the file views at 0x40000000..0x50000000 and the foreign blocks at
/// 0x50000000.
const FIRST_SURFACE_MEMORY: u32 = 0x6000_0000;
const SURFACE_MEMORY_END: u32 = 0x7000_0000;
// The kinds of [`Dx7::release_log`], the codes of `dx7_launch::SHUTDOWN_CALLS`.
const LOG_FREE: u32 = 1;
const LOG_DELETE: u32 = 2;
const LOG_DELETE_STATE_BLOCK: u32 = 4;
const LOG_DEVICE_RELEASE: u32 = 5;
const LOG_DELETE_ATTACHED: u32 = 6;
const LOG_SURFACE_RELEASE: u32 = 7;
const LOG_VERTEX_BUFFER_RELEASE: u32 = 8;
const LOG_D3D_RELEASE: u32 = 9;
const LOG_RESTORE_DISPLAY_MODE: u32 = 10;
const LOG_SET_COOPERATIVE_LEVEL: u32 = 11;
const LOG_DRAW_RELEASE: u32 = 12;
const LOG_CLIP_CURSOR_NULL: u32 = 13;
const LOG_FREE_LIBRARY: u32 = 14;
const LOG_CO_UNINITIALIZE: u32 = 15;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Object {
    DirectDraw {
        driver: usize,
    },
    /// IDirect3D7 from QueryInterface on `draw`: an interface of the same
    /// DirectDraw object, which counts its references (the capture's
    /// `==NGI 9160 obj14 Release_ret=1` before `==NGI 6580 DD7 Release_ret=0`).
    /// Its own `refs` only tell whether the interface is still held.
    Direct3D {
        driver: usize,
        draw: u32,
    },
    Device {
        d3d: u32,
    },
    VertexBuffer {
        draw: u32,
        desc: [u32; 4],
        va: u32,
        words: Option<Vec<u32>>,
    },
    /// `clipper`: the clipper SetClipper attached, released with the surface.
    Surface {
        desc: SurfaceDesc,
        attached: Option<u32>,
        clipper: Option<u32>,
    },
    Clipper,
    DirectSound,
    SoundPrimary,
    SoundListener,
}

#[derive(Clone, Debug)]
struct Live {
    object: Object,
    refs: u32,
}

/// The texels of one texture-surface level. They are in [`Heap`] only
/// between Lock and Unlock (`words == None`: the Vec is the heap block at
/// `va`); the model keeps them otherwise, because CreateSurface and Release
/// (`CtorCom`) take no heap. The content survives an Unlock and the next
/// Lock hands out the same `va` (captured for the lockable texture of
/// iron3d 0x5c370, locked 2283 times through 0x107b0 at one lp). A write
/// after Unlock faults in the model, where the original's memory stays
/// writable; no Ngi32 code writes after Unlock (0xf9b0 stops at 0xfab9, the
/// lockable writes between 0x107b0 and 0x10b30).
#[derive(Clone, Debug)]
struct TextureMemory {
    va: u32,
    words: Option<Vec<u32>>,
    /// The Unlocks of this level so far: a Vulkan image made from the
    /// texels tells by it whether a later Lock may have changed them.
    unlocks: u32,
}

/// One state command recorded into a Direct3D 7 state block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StateCommand {
    Render(u32, u32),
    Stage(u32, u32, u32),
}

/// The live cursor clip of World3D stdNewScreenSize 0x142a0: dropping it
/// makes ClipCursor(NULL). A normal shutdown drops it at the place of World3D
/// DllMain 0x2820's DLL_PROCESS_DETACH ClipCursor(NULL) at 0x287d
/// ([`Dx7::release_cursor_clip`], after stdNewScreenSize released the
/// renderer and before Ngi32's DllMain detach, the order of the capture
/// batch). When the renderer is dropped on an error, the shutdown stand-ins
/// do not run (the original does not reach deleteSubsystems either) and the
/// clip is released with the model.
#[derive(Debug)]
struct CursorRelease;

impl Drop for CursorRelease {
    fn drop(&mut self) {
        win32::release_cursor_clip();
    }
}

/// The DirectDraw 7, Direct3D 7, Win32 and CRT answers of the profile.
pub(super) struct Dx7 {
    /// The game window as Ngi32 holds it (.data 0x3a49c, 32 bits).
    window: u32,
    /// [`Dx7::live`]: the full HWND the live Win32 calls take. The one owner
    /// of the game window in the adapter.
    hwnd: Option<isize>,
    /// The device context of the live GetDC, until ReleaseDC.
    live_dc: Option<isize>,
    /// The key of the live RegOpenKeyExA, until RegCloseKey.
    live_key: Option<usize>,
    desktop: (u32, u32, u32),
    client_rect: [i32; 4],
    window_rect: [i32; 4],
    dc: u32,
    reg_open_key: u32,
    /// The key RegOpenKeyExA handed out and RegCloseKey has not closed.
    opened_key: Option<u32>,
    /// Registry values of HKCU\Software\Nikita\NgiTool by name.
    registry: BTreeMap<Vec<u8>, Vec<u8>>,
    news: VecDeque<Option<u32>>,
    mallocs: VecDeque<u32>,
    fresh_block: u32,
    draws: VecDeque<u32>,
    d3ds: VecDeque<u32>,
    surfaces: VecDeque<u32>,
    devices: VecDeque<u32>,
    clippers: VecDeque<u32>,
    fresh_handle: u32,
    objects: BTreeMap<u32, Live>,
    render_states: BTreeMap<u32, u32>,
    stage_states: BTreeMap<(u32, u32), u32>,
    initial_render: BTreeMap<u32, u32>,
    initial_stage: BTreeMap<(u32, u32), u32>,
    transforms: BTreeMap<u32, [u32; 16]>,
    viewport: Option<[u32; 6]>,
    #[cfg(test)]
    pub(super) view_log: Vec<(u32, Vec<u32>)>,
    recording: Option<Vec<StateCommand>>,
    blocks: BTreeMap<u32, Vec<StateCommand>>,
    next_block: u32,
    validate: VecDeque<(u32, u32)>,
    z_enumerations: u32,
    /// The device GUID of the last CreateDevice.
    device_guid: Option<[u32; 4]>,
    /// The 3D back buffer: the windowed offscreen surface or the flip chain's
    /// attached one.
    back: Option<u32>,
    /// The primary surface (windowed) or the flip chain's front surface.
    primary: Option<u32>,
    cooperative: Option<(u32, u32)>,
    display_mode: Option<[u32; 3]>,
    render_target: Option<u32>,
    /// FPU control word and MXCSR the runtime leaves on the thread.
    fpu: (u16, u32),
    clip: Option<[i32; 4]>,
    /// Set by the live ClipCursor: releases the cursor when the model (and
    /// with it the renderer, or a startup that failed after ClipCursor) is
    /// dropped.
    cursor_release: Option<CursorRelease>,
    /// The device-state calls in order, encoded as
    /// `dx7_launch::STATE_CALLS` (kind 2 for every SetRenderState), plus
    /// kind 9 for ApplyStateBlock.
    #[cfg(test)]
    pub(super) state_log: Vec<[u32; 4]>,
    /// GetRenderState / GetTextureStageState answers taken from the
    /// profile's initial values.
    pub(super) initial_answers: usize,
    /// The release-side calls in order, encoded as
    /// `dx7_launch::SHUTDOWN_CALLS`: free and operator delete, DeleteStateBlock,
    /// the Release calls, DeleteAttachedSurface, RestoreDisplayMode,
    /// SetCooperativeLevel, and the DllMain detach calls (ClipCursor(NULL),
    /// FreeLibrary, CoUninitialize).
    pub(super) release_log: Vec<[u32; 4]>,
    /// The resource files: source, clock, file and mapping handles, views
    /// ([`super::dx7_files`]).
    pub(super) files: Files,
    /// The texels of each live texture-surface level, by surface handle.
    texture_memory: BTreeMap<u32, TextureMemory>,
    /// The VA the next texture-surface level or vertex buffer gets.
    next_surface_memory: u32,
    mixer_values: [[u32; 2]; 3],
    sound_enumeration_window: Option<u32>,
}

impl Dx7 {
    /// The answers of the windowed 800x600 launch captured on this machine.
    pub(super) fn captured() -> Self {
        Dx7 {
            window: profile::WINDOW,
            hwnd: None,
            live_dc: None,
            live_key: None,
            desktop: profile::DESKTOP,
            client_rect: profile::CLIENT_RECT,
            window_rect: profile::WINDOW_RECT,
            dc: profile::DC,
            reg_open_key: profile::REG_OPEN_KEY,
            opened_key: None,
            registry: BTreeMap::new(),
            news: profile::NEW_SEQUENCE.into_iter().collect(),
            mallocs: VecDeque::from([profile::MALLOC]),
            fresh_block: FRESH_BLOCK,
            draws: profile::DRIVERS
                .iter()
                .map(|d| d.draw)
                .chain([profile::DRAW])
                .collect(),
            d3ds: profile::DRIVERS
                .iter()
                .map(|d| d.d3d)
                .chain([profile::D3D])
                .collect(),
            surfaces: profile::SURFACES.into_iter().collect(),
            devices: VecDeque::from([profile::DEVICE]),
            clippers: VecDeque::from([profile::CLIPPER]),
            fresh_handle: FRESH_HANDLE,
            objects: BTreeMap::new(),
            render_states: BTreeMap::new(),
            stage_states: BTreeMap::new(),
            initial_render: profile::RENDER_STATE_INITIAL.into_iter().collect(),
            initial_stage: profile::STAGE_STATE_INITIAL
                .iter()
                .map(|&(stage, kind, value)| ((stage, kind), value))
                .collect(),
            transforms: BTreeMap::new(),
            viewport: None,
            #[cfg(test)]
            view_log: Vec::new(),
            recording: None,
            blocks: BTreeMap::new(),
            next_block: 1,
            validate: profile::VALIDATE.into_iter().collect(),
            z_enumerations: 0,
            device_guid: None,
            back: None,
            primary: None,
            cooperative: None,
            display_mode: None,
            render_target: None,
            fpu: profile::ATTACH_FPU,
            clip: None,
            cursor_release: None,
            #[cfg(test)]
            state_log: Vec::new(),
            initial_answers: 0,
            release_log: Vec::new(),
            files: Files::new(),
            texture_memory: BTreeMap::new(),
            next_surface_memory: FIRST_SURFACE_MEMORY,
            mixer_values: [[0x3333; 2]; 3],
            sound_enumeration_window: None,
        }
    }

    /// The answers of the fullscreen 800x600x32 launch captured on this
    /// machine: the machine answers of [`Dx7::captured`] with that launch's
    /// window, heap blocks and COM objects (`dx7_profile::fullscreen`).
    pub(super) fn captured_fullscreen() -> Self {
        use profile::fullscreen as launch;
        Dx7 {
            window: launch::WINDOW,
            window_rect: launch::WINDOW_RECT,
            news: launch::NEW_SEQUENCE.into_iter().collect(),
            mallocs: VecDeque::from([launch::MALLOC]),
            draws: launch::DRIVER_OBJECTS
                .iter()
                .map(|&(draw, _)| draw)
                .chain([launch::DRAW])
                .collect(),
            d3ds: launch::DRIVER_OBJECTS
                .iter()
                .map(|&(_, d3d)| d3d)
                .chain([launch::D3D])
                .collect(),
            surfaces: launch::SURFACES.into_iter().collect(),
            devices: VecDeque::from([launch::DEVICE]),
            // The fullscreen path creates no clipper.
            clippers: VecDeque::new(),
            ..Self::captured()
        }
    }

    /// The captured answers [`Dx7::live`] starts from for the Iron_3D.ini
    /// `window_mode`, with the game window held as `window`: the windowed
    /// launch's heap blocks and COM handles for WINDOW_MODE != 0, the
    /// fullscreen launch's ([`Dx7::captured_fullscreen`]) for 0. The two
    /// startups ask for different blocks and objects (the flip chain, no
    /// clipper), each in its captured order. services 0x1340 also forces
    /// fullscreen when the driver lacks the windowed caps bit 0x100000; the
    /// profile's driver has it, so WINDOW_MODE alone decides.
    pub(super) fn launch_answers(window_mode: u32, window: u32) -> Self {
        let answers = if window_mode != 0 {
            Self::captured()
        } else {
            Self::captured_fullscreen()
        };
        Dx7 { window, ..answers }
    }

    /// The answers of this machine for the running game: the profile, with
    /// the Win32 calls whose answer depends on the running system made on
    /// `window` (see the module). The heap blocks and COM handles are those
    /// of the captured launch with the same window mode
    /// ([`Dx7::launch_answers`]); the startup asks for them in the same
    /// order.
    ///
    /// `gpu` is the Vulkan physical device's (vendorID, deviceID): the profile
    /// answers for the adapter it was captured on, so another one is an
    /// explicit error. A window on a monitor scaled other than 100% (96 DPI)
    /// is an explicit error too: the DPI-unaware original sees logical
    /// pixels in GetClientRect, GetWindowRect, ClientToScreen and ClipCursor,
    /// which the per-monitor-aware winit thread does not.
    pub(super) fn live(window: isize, gpu: (u32, u32), window_mode: u32) -> Result<Self, String> {
        let identified = (profile::IDENTIFIER[258], profile::IDENTIFIER[259]);
        if gpu != identified {
            return Err(format!(
                "the Ngi32.dll device profile (dx7_profile.rs, IDENTIFIER) answers for \
                 vendor {:#06x} device {:#06x} (AMD Radeon Pro WX 3200 Series); the Vulkan \
                 device is vendor {:#06x} device {:#06x}",
                identified.0, identified.1, gpu.0, gpu.1
            ));
        }
        // .data 0x3a49c and every HWND argument of Ngi32 are 32 bits; a Win32
        // HWND is sign-extended from them.
        let held = window as u32;
        if window == 0 || held as i32 as isize != window {
            return Err(format!(
                "Ngi32.dll: the game window {window:#x} is not a 32-bit Win32 HWND"
            ));
        }
        let dpi = win32::get_dpi_for_window(window);
        if dpi != 96 {
            return Err(format!(
                "the game window is at {dpi} DPI: DPI scaling other than 100% is not modelled: \
                 the DPI-unaware original sees logical pixels"
            ));
        }
        Ok(Dx7 {
            hwnd: Some(window),
            ..Self::launch_answers(window_mode, held)
        })
    }

    /// The game window as Ngi32 holds it.
    pub(super) fn window(&self) -> u32 {
        self.window
    }

    /// The D3DVIEWPORT7 of the last SetViewport.
    pub(super) fn viewport(&self) -> Option<[u32; 6]> {
        self.viewport
    }

    pub(super) fn transform(&self, kind: u32) -> Option<[u32; 16]> {
        self.transforms.get(&kind).copied()
    }

    /// The live IDirectDraw7 objects.
    pub(super) fn is_draw(&self, handle: u32) -> bool {
        matches!(
            self.objects.get(&handle).map(|l| &l.object),
            Some(Object::DirectDraw { .. })
        )
    }

    /// The live IDirect3DDevice7.
    pub(super) fn is_device(&self, handle: u32) -> bool {
        matches!(
            self.objects.get(&handle).map(|l| &l.object),
            Some(Object::Device { .. })
        )
    }

    /// The primary surface and the 3D back buffer while they are live.
    pub(super) fn primary(&self) -> Option<u32> {
        self.primary.filter(|h| self.objects.contains_key(h))
    }

    pub(super) fn back(&self) -> Option<u32> {
        self.back.filter(|h| self.objects.contains_key(h))
    }

    /// GetSurfaceDesc of the 3D back buffer: what Ngi32 learns of it.
    pub(super) fn back_desc(&mut self) -> Option<SurfaceDesc> {
        let back = self.back()?;
        let mut desc = [0; 0x7c / 4];
        desc[0] = 0x7c;
        self.surface_get_desc(back, &mut desc);
        Some(desc)
    }

    /// The description the Z-buffer was created with (its pixel format is
    /// the one 0x9130 chose).
    pub(super) fn z_desc(&self) -> Option<SurfaceDesc> {
        self.objects.values().find_map(|l| match l.object {
            Object::Surface { desc, .. } if desc[26] & DDSCAPS_ZBUFFER != 0 => Some(desc),
            _ => None,
        })
    }

    /// The window and flags of the last SetCooperativeLevel.
    #[cfg(test)]
    pub(super) fn cooperative(&self) -> Option<(u32, u32)> {
        self.cooperative
    }

    /// The width, height and bpp of the last SetDisplayMode (until
    /// RestoreDisplayMode).
    pub(super) fn display_mode(&self) -> Option<[u32; 3]> {
        self.display_mode
    }

    /// The description a live surface was created with (the flip chain's back
    /// buffer: the one the runtime gives it).
    #[cfg(test)]
    pub(super) fn surface(&self, surface: u32) -> Option<(SurfaceDesc, Option<u32>)> {
        match self.objects.get(&surface).map(|l| &l.object) {
            Some(Object::Surface { desc, attached, .. }) => Some((*desc, *attached)),
            _ => None,
        }
    }

    /// The thread's FPU control word and MXCSR as the runtime left them.
    pub(super) fn fpu(&self) -> (u16, u32) {
        self.fpu
    }

    /// The rectangle the last ClipCursor confined the cursor to.
    #[cfg(test)]
    pub(super) fn clip(&self) -> Option<[i32; 4]> {
        self.clip
    }

    /// The state blocks by handle.
    #[cfg(test)]
    pub(super) fn state_blocks(&self) -> &BTreeMap<u32, Vec<StateCommand>> {
        &self.blocks
    }

    /// Profile answers not yet handed out (heap blocks, COM handles,
    /// ValidateDevice outcomes).
    #[cfg(test)]
    pub(super) fn answers_left(&self) -> usize {
        self.news.len()
            + self.mallocs.len()
            + self.draws.len()
            + self.d3ds.len()
            + self.surfaces.len()
            + self.devices.len()
            + self.clippers.len()
            + self.validate.len()
    }

    /// The live COM objects as (handle, reference count).
    #[cfg(test)]
    pub(super) fn live_objects(&self) -> Vec<(u32, u32)> {
        self.objects.iter().map(|(&h, l)| (h, l.refs)).collect()
    }

    #[cfg(test)]
    pub(super) fn queue_news(&mut self, blocks: impl IntoIterator<Item = u32>) {
        assert!(self.news.is_empty());
        self.news.extend(blocks.into_iter().map(Some));
    }

    /// LoadLibraryA (DllMain 0x2da3, 0x2dfe).
    pub(super) fn load_library(&mut self, name: &[u8]) -> u32 {
        match name {
            b"DDRAW" => profile::MODULES[0],
            b"DSOUND" => profile::MODULES[1],
            _ => panic!(
                "Ngi32.dll DllMain: LoadLibraryA({}) is not in the profile",
                String::from_utf8_lossy(name)
            ),
        }
    }

    /// GetProcAddress (DllMain 0x2dba..0x2e22).
    pub(super) fn get_proc_address(&mut self, module: u32, name: &[u8]) -> u32 {
        let procs: &[(&[u8], u32)] = if module == profile::MODULES[0] {
            &[
                (b"DirectDrawCreate", profile::DIRECT_DRAW_PROCS[0]),
                (b"DirectDrawCreateEx", profile::DIRECT_DRAW_PROCS[1]),
                (b"DirectDrawEnumerateA", profile::DIRECT_DRAW_PROCS[2]),
                (b"DirectDrawEnumerateExA", profile::DIRECT_DRAW_PROCS[3]),
            ]
        } else if module == profile::MODULES[1] {
            &[
                (b"DirectSoundCreate", profile::DIRECT_SOUND_PROCS[0]),
                (b"DirectSoundEnumerateA", profile::DIRECT_SOUND_PROCS[1]),
            ]
        } else {
            &[]
        };
        procs
            .iter()
            .find(|(n, _)| *n == name)
            .map(|&(_, address)| address)
            .unwrap_or_else(|| {
                panic!(
                    "Ngi32.dll DllMain: GetProcAddress({module:#x}, {}) is not in the profile",
                    String::from_utf8_lossy(name)
                )
            })
    }

    /// GetWindowRect (World3D stdNewScreenSize 0x142a0).
    pub(super) fn get_window_rect(&mut self, window: u32, rect: &mut [i32; 4]) -> u32 {
        self.check_window(window, "World3D.dll RVA 0x142a0 GetWindowRect");
        if let Some(hwnd) = self.hwnd {
            return win32::get_window_rect(hwnd, rect);
        }
        *rect = self.window_rect;
        1
    }

    /// ClipCursor (World3D stdNewScreenSize 0x142a0).
    pub(super) fn clip_cursor(&mut self, rect: &[i32; 4]) -> u32 {
        self.clip = Some(*rect);
        match self.hwnd {
            Some(_) => {
                self.cursor_release.get_or_insert(CursorRelease);
                win32::clip_cursor(rect)
            }
            None => 1,
        }
    }

    /// ClipCursor(NULL) of World3D DllMain 0x2820, DLL_PROCESS_DETACH 0x287d.
    pub(super) fn release_cursor_clip(&mut self) {
        self.clip = None;
        self.release_log.push([LOG_CLIP_CURSOR_NULL, 0, 0, 0]);
        if self.hwnd.is_some() && self.cursor_release.take().is_none() {
            // No live clip was armed; the original makes the call anyway.
            win32::release_cursor_clip();
        }
    }

    /// FreeLibrary of Ngi32 DllMain 0x2f43 / 0x2f59 (DLL_PROCESS_DETACH) on
    /// the modules of [`Dx7::load_library`]. A model call also in
    /// [`Dx7::live`]: the profile's DDRAW and DSOUND handles are the
    /// original's, this process never loaded them.
    pub(super) fn free_module(&mut self, module: u32) -> u32 {
        assert!(
            profile::MODULES.contains(&module),
            "Ngi32.dll DllMain: FreeLibrary({module:#x}) of a module LoadLibraryA did not return"
        );
        self.release_log.push([LOG_FREE_LIBRARY, module, 0, 0]);
        1
    }

    /// CoUninitialize of Ngi32 DllMain 0x2f7e. A model call also in
    /// [`Dx7::live`], like the CoInitialize of the attach (0x2d92), which is
    /// not made: no COM object of this process comes from it.
    pub(super) fn co_uninitialize(&mut self) {
        self.release_log.push([LOG_CO_UNINITIALIZE, 0, 0, 0]);
    }

    /// ClientToScreen of the frame path (Ngi32 0x6d00).
    pub(super) fn client_to_screen(&mut self, window: u32, point: &mut [i32; 2]) -> u32 {
        self.check_window(window, "Ngi32.dll RVA 0x6d00 ClientToScreen");
        let hwnd = self
            .hwnd
            .expect("Ngi32.dll RVA 0x6d00: ClientToScreen is answered only on the live window");
        win32::client_to_screen(hwnd, point)
    }

    /// The desktop as SM_CXSCREEN, SM_CYSCREEN and BITSPIXEL (DPI-unaware).
    fn desktop(&mut self) -> (u32, u32, u32) {
        if self.hwnd.is_some() {
            self.desktop = win32::desktop();
        }
        self.desktop
    }

    fn check_window(&self, window: u32, call: &str) {
        assert_eq!(window, self.window, "{call}: not the game window");
    }

    fn fresh_handle(&mut self) -> u32 {
        self.fresh_handle += 0x100;
        self.fresh_handle
    }

    fn fresh_block_candidate(&self, size: u32) -> Option<(u32, u32)> {
        let block = self.fresh_block;
        if block == 0 {
            return None;
        }
        let end = u64::from(block) + u64::from(size).div_ceil(16).max(1) * 16;
        if end > 1u64 << 32 {
            return None;
        }
        Some((block, end as u32))
    }

    fn fresh_block(&mut self, size: u32) -> u32 {
        let Some((block, end)) = self.fresh_block_candidate(size) else {
            return 0;
        };
        // Zero marks the end of the 32-bit address space.
        self.fresh_block = end;
        block
    }

    fn create(&mut self, handle: u32, object: Object) -> u32 {
        let previous = self.objects.insert(handle, Live { object, refs: 1 });
        assert!(
            previous.is_none(),
            "COM handle {handle:#x} handed out twice"
        );
        handle
    }

    fn object(&self, handle: u32, call: &str) -> &Object {
        &self
            .objects
            .get(&handle)
            .unwrap_or_else(|| panic!("{call}: {handle:#x} is not a live object"))
            .object
    }

    fn add_ref(&mut self, handle: u32, call: &str) {
        self.objects
            .get_mut(&handle)
            .unwrap_or_else(|| panic!("{call}: {handle:#x} is not a live object"))
            .refs += 1;
    }

    fn release(&mut self, handle: u32, call: &str, kind: fn(&Object) -> bool) -> u32 {
        let live = self
            .objects
            .get_mut(&handle)
            .unwrap_or_else(|| panic!("{call}: Release of {handle:#x}, not a live object"));
        assert!(
            kind(&live.object),
            "{call}: {handle:#x} is {:?}",
            live.object
        );
        live.refs -= 1;
        let refs = live.refs;
        if refs == 0 {
            if let Some(memory) = self.texture_memory.remove(&handle) {
                assert!(
                    memory.words.is_some(),
                    "Ngi32.dll RVA 0xf526 / 0xfb0c: {call}: Release of the texture surface \
                     {handle:#x} while it is locked is not captured"
                );
            }
            let live = self.objects.remove(&handle).expect("live object");
            if let Object::Surface {
                attached, clipper, ..
            } = live.object
            {
                if let Some(attached) = attached {
                    self.release(attached, call, |o| matches!(o, Object::Surface { .. }));
                }
                if let Some(clipper) = clipper {
                    self.release(clipper, call, |o| matches!(o, Object::Clipper));
                }
            }
        }
        refs
    }

    fn driver_of(&self, handle: u32, call: &str) -> &'static profile::DriverAnswers {
        match self.object(handle, call) {
            Object::DirectDraw { driver } | Object::Direct3D { driver, .. } => {
                &profile::DRIVERS[*driver]
            }
            other => panic!("{call}: {handle:#x} is {other:?}"),
        }
    }

    fn device(&self, device: u32, call: &str) {
        assert!(
            matches!(self.object(device, call), Object::Device { .. }),
            "{call}: {device:#x} is not the device"
        );
    }

    fn surface_desc(&self, surface: u32, call: &str) -> SurfaceDesc {
        match self.object(surface, call) {
            Object::Surface { desc, .. } => *desc,
            other => panic!("{call}: {surface:#x} is {other:?}"),
        }
    }

    fn set_state(&mut self, command: StateCommand) {
        match &mut self.recording {
            Some(block) => block.push(command),
            None => match command {
                StateCommand::Render(state, value) => {
                    self.render_states.insert(state, value);
                }
                StateCommand::Stage(stage, kind, value) => {
                    self.stage_states.insert((stage, kind), value);
                }
            },
        }
    }

    // IDirect3DDevice7::ApplyStateBlock, Ngi32.dll RVA 0x8750.
    pub(super) fn apply_state_block(&mut self, device: u32, handle: u32) -> u32 {
        self.device(device, "IDirect3DDevice7::ApplyStateBlock");
        assert!(self.recording.is_none(), "ApplyStateBlock while recording");
        let commands = self
            .blocks
            .get(&handle)
            .unwrap_or_else(|| panic!("ApplyStateBlock: no state block {handle}"))
            .clone();
        #[cfg(test)]
        self.state_log.push([9, handle, 0, 0]);
        for command in commands {
            self.set_state(command);
        }
        0
    }
}

/// CPUID and the SSE probe as the profile answers them.
#[cfg(test)]
pub(super) struct CapturedCpu;

#[cfg(test)]
impl Processor for CapturedCpu {
    fn cpuid(&mut self, leaf: u32) -> [u32; 4] {
        profile::CPUID
            .iter()
            .find(|(l, _)| *l == leaf)
            .map(|&(_, answer)| answer)
            .unwrap_or_else(|| panic!("Ngi32.dll RVA 0x15a90: CPUID leaf {leaf:#x} not captured"))
    }

    fn movlhps_probe(&mut self) -> bool {
        profile::SSE_PROBE_COMPLETES
    }
}

impl CpuWin32 for Dx7 {
    /// The profile's answer also in [`Dx7::live`]: the original sees the
    /// WOW64 view of a 32-bit process (dwProcessorType 586), which a 64-bit
    /// process cannot obtain; its own GetSystemInfo answers the x64 view
    /// (PROCESSOR_AMD_X8664, 8664).
    fn get_system_info(&mut self, info: &mut SystemInfo) {
        *info = profile::SYSTEM_INFO;
    }

    /// Live in [`Dx7::live`]: a 64-bit process gets the same version answer
    /// as the 32-bit original under the same compatibility manifest.
    fn get_version_ex_a(&mut self, info: &mut OsVersionInfoA) -> u32 {
        assert_eq!(info[0], 0x94, "Ngi32.dll RVA 0x15a90: OSVERSIONINFOA size");
        if self.hwnd.is_some() {
            return win32::get_version_ex_a(info);
        }
        info[..5].copy_from_slice(&profile::OS_VERSION);
        1
    }
}

impl DriverCom for Dx7 {
    fn get_active_window(&mut self) -> u32 {
        match self.hwnd {
            // The HWND's low 32 bits, as the 32-bit original receives it.
            Some(_) => win32::get_active_window() as u32,
            None => self.window,
        }
    }

    fn direct_draw_enumerate_ex(
        &mut self,
        callback: u32,
        context: u32,
        flags: u32,
        each: &mut EnumDriverEx<'_, Self>,
    ) -> u32 {
        assert_eq!(
            (callback, flags),
            (ENUM_DRIVER, 5),
            "Ngi32.dll RVA 0x4b9f: DirectDrawEnumerateExA arguments"
        );
        for driver in &profile::DRIVERS {
            let go = each(
                self,
                driver.guid,
                &driver.guid_data,
                driver.description,
                driver.name,
                context,
                driver.monitor,
            );
            if go == 0 {
                break;
            }
        }
        0
    }

    fn direct_draw_enumerate(&mut self, _: u32, _: u32, _: &mut EnumDriverA<'_, Self>) -> u32 {
        panic!(
            "Ngi32.dll RVA 0x4b60/0x5660: DirectDrawEnumerateA fallback not answered: \
             DDRAW exports DirectDrawEnumerateExA"
        )
    }

    fn direct_draw_create_ex(
        &mut self,
        guid: u32,
        out: &mut u32,
        iid: &[u32; 4],
        outer: u32,
    ) -> u32 {
        assert_eq!(
            (*iid, outer),
            (IID_DIRECT_DRAW7, 0),
            "DirectDrawCreateEx arguments"
        );
        let driver = profile::DRIVERS
            .iter()
            .position(|d| d.guid == guid)
            .unwrap_or_else(|| panic!("DirectDrawCreateEx: no driver with lpGUID {guid:#x}"));
        let handle = match self.draws.pop_front() {
            Some(handle) => handle,
            None => self.fresh_handle(),
        };
        *out = self.create(handle, Object::DirectDraw { driver });
        0
    }

    fn draw_query_interface(&mut self, draw: u32, iid: &[u32; 4], out: &mut u32) -> u32 {
        assert_eq!(*iid, IID_DIRECT3D7, "IDirectDraw7::QueryInterface iid");
        let driver = match self.object(draw, "IDirectDraw7::QueryInterface") {
            Object::DirectDraw { driver } => *driver,
            other => panic!("IDirectDraw7::QueryInterface on {other:?}"),
        };
        let handle = match self.d3ds.pop_front() {
            Some(handle) => handle,
            None => self.fresh_handle(),
        };
        self.add_ref(draw, "IDirectDraw7::QueryInterface");
        *out = self.create(handle, Object::Direct3D { driver, draw });
        0
    }

    fn draw_release(&mut self, draw: u32) -> u32 {
        let count = self.release(draw, "IDirectDraw7::Release", |o| {
            matches!(o, Object::DirectDraw { .. })
        });
        self.release_log.push([LOG_DRAW_RELEASE, draw, count, 0]);
        count
    }

    fn draw_enum_display_modes(
        &mut self,
        draw: u32,
        flags: u32,
        desc: Option<&SurfaceDesc>,
        context: u32,
        callback: u32,
        each: &mut EnumMode<'_, Self>,
    ) -> u32 {
        assert_eq!(
            (flags, desc.is_none(), callback),
            (0, true, ENUM_MODE),
            "Ngi32.dll RVA 0x5125: EnumDisplayModes arguments"
        );
        let driver = self.driver_of(draw, "IDirectDraw7::EnumDisplayModes");
        for mode in driver.modes {
            if each(self, mode, context) == 0 {
                break;
            }
        }
        0
    }

    fn draw_get_caps(
        &mut self,
        draw: u32,
        driver: Option<&mut Caps>,
        hel: Option<&mut Caps>,
    ) -> u32 {
        let answers = self.driver_of(draw, "IDirectDraw7::GetCaps");
        assert!(hel.is_none(), "Ngi32.dll RVA 0x4e50: HEL caps not captured");
        if let Some(caps) = driver {
            assert_eq!(caps[0], 0x17c, "Ngi32.dll RVA 0x4e50: DDCAPS size");
            *caps = *answers.caps;
        }
        0
    }

    fn draw_get_display_mode(&mut self, draw: u32, desc: &mut SurfaceDesc) -> u32 {
        let answers = self.driver_of(draw, "IDirectDraw7::GetDisplayMode");
        assert_eq!(desc[0], 0x7c, "Ngi32.dll RVA 0x4d87: DDSURFACEDESC2 size");
        *desc = *answers.display;
        if self.hwnd.is_some() {
            // The current desktop mode (both drivers answered the desktop in
            // the capture). Only the 32-bit description is captured.
            let (width, height, bpp) = self.desktop();
            assert_eq!(
                bpp, 32,
                "Ngi32.dll RVA 0x4d8a: GetDisplayMode of a {bpp}-bit desktop is not captured"
            );
            desc[2] = height;
            desc[3] = width;
            // lPitch: not read by Ngi32 (0x4bd0 reads the depth, height and
            // width); the captured one is width * 4.
            desc[4] = width * 4;
        }
        0
    }

    fn draw_get_available_vid_mem(
        &mut self,
        draw: u32,
        caps: &[u32; 4],
        total: &mut u32,
        free: &mut u32,
    ) -> u32 {
        let answers = self.driver_of(draw, "IDirectDraw7::GetAvailableVidMem");
        assert_eq!(
            *caps,
            [0x1000_5000, 0, 0, 0],
            "Ngi32.dll RVA 0x4d33: GetAvailableVidMem caps"
        );
        *total = answers.vid_mem[0];
        *free = answers.vid_mem[1];
        0
    }

    fn draw_get_device_identifier(&mut self, draw: u32, ident: &mut Identifier, _: u32) -> u32 {
        let answers = self.driver_of(draw, "IDirectDraw7::GetDeviceIdentifier");
        *ident = *answers.identifier;
        0
    }

    fn d3d_enum_devices(
        &mut self,
        d3d: u32,
        callback: u32,
        context: u32,
        each: &mut EnumDevice<'_, Self>,
    ) -> u32 {
        assert_eq!(
            callback, ENUM_DEVICE,
            "Ngi32.dll RVA 0x4e88: EnumDevices callback"
        );
        let answers = self.driver_of(d3d, "IDirect3D7::EnumDevices");
        for (description, name, desc) in answers.devices {
            if each(self, description, name, desc, context) == 0 {
                break;
            }
        }
        0
    }

    /// Returns the DirectDraw object's count (see [`Object::Direct3D`]).
    fn d3d_release(&mut self, d3d: u32) -> u32 {
        let draw = match self.object(d3d, "IDirect3D7::Release") {
            Object::Direct3D { draw, .. } => *draw,
            other => panic!("IDirect3D7::Release of {d3d:#x}, {other:?}"),
        };
        self.release(d3d, "IDirect3D7::Release", |o| {
            matches!(o, Object::Direct3D { .. })
        });
        let count = self.release(draw, "IDirect3D7::Release", |o| {
            matches!(o, Object::DirectDraw { .. })
        });
        self.release_log.push([LOG_D3D_RELEASE, d3d, count, 0]);
        count
    }

    fn operator_new(&mut self, size: u32) -> u32 {
        match self.news.pop_front() {
            Some(Some(block)) => block,
            _ => self.fresh_block(size),
        }
    }

    fn operator_new_with_storage(
        &mut self,
        size: u32,
        storage: impl FnOnce(usize) -> Option<Vec<u32>>,
    ) -> Option<(u32, Vec<u32>)> {
        let candidate = match self.news.front() {
            Some(Some(block)) => *block,
            _ => self
                .fresh_block_candidate(size)
                .map_or(0, |(block, _)| block),
        };
        if candidate == 0 {
            self.news.pop_front();
            return None;
        }
        let words = storage((size as usize).div_ceil(4))?;
        let committed = self.operator_new(size);
        assert_eq!(committed, candidate);
        Some((committed, words))
    }

    fn operator_delete(&mut self, block: u32) {
        self.release_log.push([LOG_DELETE, block, 0, 0]);
    }
}

impl CtorCom for Dx7 {
    fn reg_open_key_ex(
        &mut self,
        key: u32,
        sub_key: &[u8],
        options: u32,
        sam: u32,
        out: &mut u32,
    ) -> u32 {
        assert_eq!(
            (key, sub_key, options, sam),
            (0x8000_0001, &b"Software\\Nikita\\NgiTool"[..], 0, 0x2_0019),
            "Ngi32.dll RVA 0x2b70: RegOpenKeyExA arguments"
        );
        if self.hwnd.is_some() {
            let (status, live) = win32::reg_open_current_user(sub_key, sam);
            if status == 0 {
                // An HKEY's low 32 bits, as the 32-bit original stores it.
                *out = live as u32;
                self.opened_key = Some(live as u32);
                self.live_key = Some(live);
            }
            return status;
        }
        if self.reg_open_key == 0 {
            *out = profile::REG_KEY;
            self.opened_key = Some(profile::REG_KEY);
        }
        self.reg_open_key
    }

    fn reg_query_value_ex(
        &mut self,
        key: u32,
        name: &[u8],
        _: u32,
        kind: Option<&mut u32>,
        data: &mut u32,
        size: &mut u32,
    ) -> u32 {
        assert_eq!(
            Some(key),
            self.opened_key,
            "Ngi32.dll RVA 0x2b70: RegQueryValueExA on {key:#x}, not the opened key"
        );
        // A bounce buffer of the requested size; the 4-byte local of 0x2b70
        // cannot take more (the original overwrites its stack frame).
        if let Some(live) = self.live_key {
            let mut bounce = vec![0; *size as usize];
            let status = win32::reg_query_value(live, name, kind, &mut bounce, size);
            if status == 0 {
                assert!(
                    *size <= 4,
                    "Ngi32.dll RVA 0x2b70: registry value {} has {} bytes, more than the 4-byte \
                     local (the original overwrites its stack frame)",
                    String::from_utf8_lossy(name),
                    *size
                );
                let mut bytes = data.to_le_bytes();
                bytes[..*size as usize].copy_from_slice(&bounce[..*size as usize]);
                *data = u32::from_le_bytes(bytes);
            }
            return status;
        }
        let Some(value) = self.registry.get(name) else {
            return 2;
        };
        if value.len() > *size as usize {
            *size = value.len() as u32;
            return 234;
        }
        assert!(
            value.len() <= 4,
            "Ngi32.dll RVA 0x2b70: registry value {} has {} bytes, more than the 4-byte local",
            String::from_utf8_lossy(name),
            value.len()
        );
        let mut bytes = data.to_le_bytes();
        bytes[..value.len()].copy_from_slice(value);
        *data = u32::from_le_bytes(bytes);
        *size = value.len() as u32;
        0
    }

    fn reg_close_key(&mut self, key: u32) -> u32 {
        assert_eq!(
            Some(key),
            self.opened_key.take(),
            "Ngi32.dll RVA 0x2b70: RegCloseKey of {key:#x}, not the opened key"
        );
        match self.live_key.take() {
            Some(live) => win32::reg_close_key(live),
            None => 0,
        }
    }

    fn malloc(&mut self, size: u32) -> u32 {
        match self.mallocs.pop_front() {
            Some(block) => block,
            None => self.fresh_block(size),
        }
    }

    fn free(&mut self, block: u32) {
        self.release_log.push([LOG_FREE, block, 0, 0]);
    }

    fn wsprintf_a(&mut self, _: &mut [u8], _: &[u8], _: u32) -> u32 {
        error_branch_2a10()
    }

    fn free_library(&mut self, _: u32) -> u32 {
        error_branch_2a10()
    }

    /// The read-only open of niOpenResFileEx 0x11a80 ([`super::dx7_files`]).
    fn create_file_a(
        &mut self,
        name: &[u8],
        access: u32,
        share: u32,
        security: u32,
        disposition: u32,
        attributes: u32,
        template: u32,
    ) -> u32 {
        self.files_create_file_a(
            name,
            (access, share, security, disposition, attributes, template),
        )
    }

    fn write_file(&mut self, _: u32, _: &[u8], _: u32, _: &mut u32, _: u32) -> u32 {
        error_branch_2a10()
    }

    /// The file and mapping handles of niOpenResFileEx 0x11a80
    /// ([`super::dx7_files`]).
    fn close_handle(&mut self, handle: u32) -> u32 {
        self.files_close_handle(handle)
    }

    fn message_box_a(&mut self, _: u32, _: &[u8], _: &[u8], _: u32) -> u32 {
        error_branch_2a10()
    }

    fn exit_process(&mut self, _: u32) -> ! {
        error_branch_2a10()
    }

    /// Also the frame path's GetClientRect (Ngi32 0x6d00, 0x7170).
    fn get_client_rect(&mut self, window: u32, rect: &mut [i32; 4]) -> u32 {
        self.check_window(window, "Ngi32.dll GetClientRect");
        if let Some(hwnd) = self.hwnd {
            let result = win32::get_client_rect(hwnd, rect);
            // The windowed back buffer that 0x8c50 asks for next has this size.
            self.client_rect = *rect;
            return result;
        }
        *rect = self.client_rect;
        1
    }

    fn draw_create_clipper(&mut self, draw: u32, flags: u32, out: &mut u32, outer: u32) -> u32 {
        self.driver_of(draw, "IDirectDraw7::CreateClipper");
        assert_eq!(
            (flags, outer),
            (0, 0),
            "Ngi32.dll RVA 0x8c50: CreateClipper"
        );
        let handle = match self.clippers.pop_front() {
            Some(handle) => handle,
            None => self.fresh_handle(),
        };
        *out = self.create(handle, Object::Clipper);
        0
    }

    fn draw_create_surface(
        &mut self,
        draw: u32,
        desc: &SurfaceDesc,
        out: &mut u32,
        outer: u32,
    ) -> u32 {
        self.driver_of(draw, "IDirectDraw7::CreateSurface");
        assert_eq!(
            (desc[0], outer),
            (0x7c, 0),
            "IDirectDraw7::CreateSurface size"
        );
        let caps = desc[26];
        let next = |dx7: &mut Self| match dx7.surfaces.pop_front() {
            Some(handle) => handle,
            None => dx7.fresh_handle(),
        };
        let handle = if caps & DDSCAPS_PRIMARYSURFACE != 0 && caps & DDSCAPS_FLIP != 0 {
            // Fullscreen flip chain (0x8d65): the primary and one attached
            // back buffer of the display mode.
            let mode = self
                .display_mode
                .expect("Ngi32.dll RVA 0x8d65: flip chain without SetDisplayMode");
            assert_eq!(
                *desc,
                profile::FLIP_CHAIN_REQUEST,
                "Ngi32.dll RVA 0x8d65: flip chain description not captured"
            );
            assert_eq!(
                mode[2], 32,
                "Ngi32.dll RVA 0x8d65: a {}-bit flip chain is not captured",
                mode[2]
            );
            let primary = next(self);
            self.primary = Some(primary);
            let back = next(self);
            // The back buffer as the runtime describes it (GetSurfaceDesc),
            // for this display mode.
            let mut back_desc = profile::FLIP_BACK_DESC;
            back_desc[2] = mode[1];
            back_desc[3] = mode[0];
            back_desc[4] = mode[0] * (mode[2] / 8);
            self.create(
                back,
                Object::Surface {
                    desc: back_desc,
                    attached: None,
                    clipper: None,
                },
            );
            self.back = Some(back);
            self.create(
                primary,
                Object::Surface {
                    desc: *desc,
                    attached: Some(back),
                    clipper: None,
                },
            )
        } else if caps == DDSCAPS_PRIMARYSURFACE {
            assert_eq!(
                *desc,
                profile::PRIMARY_REQUEST,
                "Ngi32.dll RVA 0x8dba: primary description not captured"
            );
            let primary = next(self);
            self.primary = Some(primary);
            self.create(
                primary,
                Object::Surface {
                    desc: *desc,
                    attached: None,
                    clipper: None,
                },
            )
        } else if caps == DDSCAPS_3DDEVICE | DDSCAPS_OFFSCREENPLAIN {
            // The windowed back buffer has the client rectangle's size.
            let [left, top, right, bottom] = self.client_rect;
            let mut expected = profile::BACK_REQUEST;
            expected[2] = bottom.wrapping_sub(top) as u32;
            expected[3] = right.wrapping_sub(left) as u32;
            assert_eq!(
                *desc, expected,
                "Ngi32.dll RVA 0x8e4b: back buffer description not captured"
            );
            let back = next(self);
            self.back = Some(back);
            self.create(
                back,
                Object::Surface {
                    desc: *desc,
                    attached: None,
                    clipper: None,
                },
            )
        } else if caps & DDSCAPS_ZBUFFER != 0 {
            assert_eq!(desc[1], 0x1007, "Ngi32.dll RVA 0x9010: Z-buffer flags");
            let back = self
                .back
                .expect("Ngi32.dll RVA 0x90e9: Z-buffer before a back buffer");
            let back_desc = self.surface_desc(back, "IDirectDraw7::CreateSurface");
            assert_eq!(
                desc[2..4],
                back_desc[2..4],
                "Ngi32.dll RVA 0x90e9: Z-buffer size is not the back buffer's"
            );
            let z = next(self);
            self.create(
                z,
                Object::Surface {
                    desc: *desc,
                    attached: None,
                    clipper: None,
                },
            )
        } else if caps & DDSCAPS_TEXTURE != 0 {
            self.create_texture_surface(desc)
        } else {
            panic!("IDirectDraw7::CreateSurface: caps {caps:#x} not in the profile")
        };
        *out = handle;
        0
    }

    /// The Windows desktop mode is not touched, also in [`Dx7::live`]: winit
    /// owns the window mode.
    fn draw_restore_display_mode(&mut self, draw: u32) -> u32 {
        self.driver_of(draw, "IDirectDraw7::RestoreDisplayMode");
        self.display_mode = None;
        self.release_log
            .push([LOG_RESTORE_DISPLAY_MODE, draw, 0, 0]);
        0
    }

    /// 0x6620 asks for 0x808 (windowed) or 0x813 (fullscreen), 0x9160 for
    /// DDSCL_NORMAL (8) when it gives the window back. Model only, also in
    /// [`Dx7::live`].
    fn draw_set_cooperative_level(&mut self, draw: u32, window: u32, flags: u32) -> u32 {
        self.driver_of(draw, "IDirectDraw7::SetCooperativeLevel");
        self.check_window(window, "Ngi32.dll SetCooperativeLevel");
        assert!(
            matches!(flags, 0x808 | 0x813 | 8),
            "Ngi32.dll RVA 0x6620 / 0x9293: SetCooperativeLevel flags {flags:#x} not captured"
        );
        self.cooperative = Some((window, flags));
        self.release_log
            .push([LOG_SET_COOPERATIVE_LEVEL, window, flags, 0]);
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
        let answers = self.driver_of(draw, "IDirectDraw7::SetDisplayMode");
        assert_eq!((refresh, flags), (0, 0), "SetDisplayMode refresh and flags");
        assert!(
            answers
                .modes
                .iter()
                .any(|m| (m[3], m[2], m[0x54 / 4]) == (width, height, bpp)),
            "SetDisplayMode {width}x{height}x{bpp}: not an enumerated mode"
        );
        self.display_mode = Some([width, height, bpp]);
        0
    }

    fn clipper_release(&mut self, clipper: u32) -> u32 {
        self.release(clipper, "IDirectDrawClipper::Release", |o| {
            matches!(o, Object::Clipper)
        })
    }

    fn clipper_set_hwnd(&mut self, clipper: u32, flags: u32, window: u32) -> u32 {
        assert_eq!(
            *self.object(clipper, "IDirectDrawClipper::SetHWnd"),
            Object::Clipper
        );
        assert_eq!(flags, 0, "IDirectDrawClipper::SetHWnd flags");
        self.check_window(window, "Ngi32.dll RVA 0x8c50 SetHWnd");
        0
    }

    fn surface_add_attached(&mut self, surface: u32, attached: u32) -> u32 {
        self.surface_desc(attached, "IDirectDrawSurface7::AddAttachedSurface");
        match self.objects.get_mut(&surface).map(|l| &mut l.object) {
            Some(Object::Surface { attached: slot, .. }) => {
                assert!(
                    slot.is_none(),
                    "AddAttachedSurface: {surface:#x} already has one"
                );
                *slot = Some(attached);
            }
            other => panic!("IDirectDrawSurface7::AddAttachedSurface on {other:?}"),
        }
        self.add_ref(attached, "IDirectDrawSurface7::AddAttachedSurface");
        0
    }

    fn surface_get_attached(&mut self, surface: u32, caps: &[u32; 4], out: &mut u32) -> u32 {
        if *caps == profile::ATTACHED_CAPS {
            // The flip chain's back buffer (0x8d8c).
            let attached = match self.object(surface, "IDirectDrawSurface7::GetAttachedSurface") {
                Object::Surface {
                    attached: Some(attached),
                    ..
                } => *attached,
                other => panic!("GetAttachedSurface: {surface:#x} is {other:?}"),
            };
            self.add_ref(attached, "IDirectDrawSurface7::GetAttachedSurface");
            *out = attached;
            return 0;
        }
        assert!(
            *caps == MIP_CAPS,
            "IDirectDrawSurface7::GetAttachedSurface caps {caps:x?} not captured"
        );
        // The next mip level (0xfaf9 in 0xf9b0). DirectX 7 AddRefs the
        // surface it returns; 0xf9b0 releases it at once (0xfb0c), whose
        // return value is not captured. After the last level the capture
        // has DDERR_NOTFOUND with the out word 0 (273 of 273 calls, the
        // caller's local held the surface before the call).
        let attached = match self.object(surface, "Ngi32.dll RVA 0xfaf9") {
            Object::Surface { desc, attached, .. } if desc[26] & DDSCAPS_TEXTURE != 0 => *attached,
            _ => panic!(
                "Ngi32.dll RVA 0xfaf9: GetAttachedSurface(MIPMAP) on {surface:#x}, not a texture"
            ),
        };
        match attached {
            Some(next) => {
                self.add_ref(next, "IDirectDrawSurface7::GetAttachedSurface");
                *out = next;
                0
            }
            None => {
                *out = 0;
                DDERR_NOTFOUND
            }
        }
    }

    fn surface_get_desc(&mut self, surface: u32, desc: &mut SurfaceDesc) -> u32 {
        let stored = self.surface_desc(surface, "IDirectDrawSurface7::GetSurfaceDesc");
        assert_eq!(desc[0], 0x7c, "Ngi32.dll RVA 0x9047: DDSURFACEDESC2 size");
        // The captured answers are those of the two kinds of back buffer.
        let flip_back = DDSCAPS_BACKBUFFER | DDSCAPS_FLIP | DDSCAPS_3DDEVICE;
        let template = if stored[26] & flip_back == flip_back {
            profile::FLIP_BACK_DESC
        } else if stored[26] == DDSCAPS_3DDEVICE | DDSCAPS_OFFSCREENPLAIN {
            profile::BACK_DESC
        } else {
            panic!(
                "Ngi32.dll RVA 0x9047: GetSurfaceDesc of {surface:#x} (caps {:#x}): only the back \
                 buffers' answers are captured",
                stored[26]
            )
        };
        let bpp = match self.display_mode {
            Some(mode) => mode[2],
            None => self.desktop().2,
        };
        assert_eq!(
            bpp, 32,
            "Ngi32.dll RVA 0x9047: GetSurfaceDesc of a {bpp}-bit back buffer not captured"
        );
        // The captured answer for this surface's size; Ngi32 drops the pitch.
        *desc = template;
        desc[2] = stored[2];
        desc[3] = stored[3];
        desc[4] = stored[3] * 4;
        0
    }

    fn surface_set_clipper(&mut self, surface: u32, clipper: u32) -> u32 {
        self.surface_desc(surface, "IDirectDrawSurface7::SetClipper");
        assert_eq!(
            *self.object(clipper, "IDirectDrawSurface7::SetClipper"),
            Object::Clipper,
            "Ngi32.dll RVA 0x8df4: SetClipper with {clipper:#x}, not a clipper"
        );
        self.add_ref(clipper, "IDirectDrawSurface7::SetClipper");
        match self.objects.get_mut(&surface).map(|l| &mut l.object) {
            Some(Object::Surface { clipper: slot, .. }) => {
                assert!(
                    slot.replace(clipper).is_none(),
                    "Ngi32.dll RVA 0x8df4: SetClipper on {surface:#x}, which has a clipper"
                );
            }
            other => panic!("IDirectDrawSurface7::SetClipper on {other:?}"),
        }
        0
    }

    fn d3d_create_device(&mut self, d3d: u32, guid: &[u32; 4], surface: u32, out: &mut u32) -> u32 {
        let answers = self.driver_of(d3d, "IDirect3D7::CreateDevice");
        assert!(
            answers
                .devices
                .iter()
                .any(|(_, _, desc)| desc[49..53] == guid[..]),
            "Ngi32.dll RVA 0x8e70: CreateDevice {guid:x?} is not an enumerated device"
        );
        let target = self.surface_desc(surface, "IDirect3D7::CreateDevice");
        assert!(
            target[26] & DDSCAPS_3DDEVICE != 0,
            "Ngi32.dll RVA 0x8e70: CreateDevice on a surface without 3DDEVICE"
        );
        let handle = match self.devices.pop_front() {
            Some(handle) => handle,
            None => self.fresh_handle(),
        };
        *out = self.create(handle, Object::Device { d3d });
        self.device_guid = Some(*guid);
        // The runtime switches the FPU to single precision (no
        // DDSCL_FPUPRESERVE) and leaves MXCSR as captured.
        self.fpu = profile::CREATE_DEVICE_FPU;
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
        self.driver_of(d3d, "IDirect3D7::EnumZBufferFormats");
        assert_eq!(
            (Some(*guid), callback),
            (self.device_guid, ENUM_Z_FORMAT),
            "Ngi32.dll RVA 0x909a: EnumZBufferFormats device GUID (the created device's) and callback"
        );
        self.z_enumerations += 1;
        assert_eq!(
            self.z_enumerations, 1,
            "Ngi32.dll RVA 0x9010: a second EnumZBufferFormats is not captured"
        );
        for format in &profile::Z_FORMATS {
            if each(format, context) == 0 {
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
        self.device(device, "IDirect3DDevice7::EnumTextureFormats");
        // 0x8f1a: PUSH 0 (context), PUSH 0x10008fa0, PUSH device.
        assert_eq!(
            (callback, context),
            (ENUM_TEXTURE_FORMAT, 0),
            "Ngi32.dll RVA 0x8f1a: EnumTextureFormats callback and context"
        );
        for format in &profile::TEXTURE_FORMATS {
            if each(format, context) == 0 {
                break;
            }
        }
        0
    }

    fn device_set_render_target(&mut self, device: u32, surface: u32, flags: u32) -> u32 {
        self.device(device, "IDirect3DDevice7::SetRenderTarget");
        self.surface_desc(surface, "IDirect3DDevice7::SetRenderTarget");
        assert_eq!(flags, 0, "SetRenderTarget flags");
        self.render_target = Some(surface);
        0
    }

    fn device_set_transform(&mut self, device: u32, kind: u32, m: &[u32; 16]) -> u32 {
        self.device(device, "IDirect3DDevice7::SetTransform");
        self.transforms.insert(kind, *m);
        #[cfg(test)]
        self.view_log.push((kind, m.to_vec()));
        0
    }

    fn device_set_viewport(&mut self, device: u32, viewport: &[u32; 6]) -> u32 {
        self.device(device, "IDirect3DDevice7::SetViewport");
        #[cfg(test)]
        self.view_log.push((0, viewport.to_vec()));
        // D3DIM700.DLL RVA 0x12826..0x1286c, normalizes the device copy.
        let mut words = *viewport;
        let min = f32::from_bits(words[4]);
        let max = f32::from_bits(words[5]);
        let delta = f32::from_bits(0x3a83126f);
        if max - min < delta {
            if max >= 0.5 {
                words[4] = (max - delta).to_bits();
            } else {
                words[5] = (min + delta).to_bits();
            }
        }
        self.viewport = Some(words);
        0
    }

    fn get_system_metrics(&mut self, index: u32) -> u32 {
        if self.hwnd.is_some() {
            return win32::get_system_metrics(index);
        }
        match index {
            0 => self.desktop.0,
            1 => self.desktop.1,
            _ => panic!("GetSystemMetrics({index}) not in the profile"),
        }
    }

    fn get_dc(&mut self, window: u32) -> u32 {
        self.check_window(window, "Ngi32.dll RVA 0x5660 GetDC");
        if let Some(hwnd) = self.hwnd {
            let dc = win32::get_dc(hwnd);
            self.live_dc = Some(dc);
            // An HDC's low 32 bits, as the 32-bit original stores it.
            self.dc = dc as u32;
        }
        self.dc
    }

    fn get_device_caps(&mut self, dc: u32, index: u32) -> u32 {
        assert_eq!(dc, self.dc, "Ngi32.dll RVA 0x5660: GetDeviceCaps handle");
        if let Some(live) = self.live_dc {
            return win32::get_device_caps(live, index);
        }
        assert_eq!(index, 12, "Ngi32.dll RVA 0x5660: GetDeviceCaps index");
        self.desktop.2
    }

    fn release_dc(&mut self, window: u32, dc: u32) -> u32 {
        self.check_window(window, "Ngi32.dll RVA 0x5660 ReleaseDC");
        assert_eq!(dc, self.dc, "ReleaseDC handle");
        match (self.hwnd, self.live_dc.take()) {
            (Some(hwnd), Some(live)) => win32::release_dc(hwnd, live),
            _ => 1,
        }
    }

    fn surface_release(&mut self, surface: u32) -> u32 {
        let count = self.release(surface, "IDirectDrawSurface7::Release", |o| {
            matches!(o, Object::Surface { .. })
        });
        self.release_log
            .push([LOG_SURFACE_RELEASE, surface, count, 0]);
        count
    }

    fn surface_delete_attached(&mut self, surface: u32, flags: u32, attached: u32) -> u32 {
        assert_eq!(flags, 0, "DeleteAttachedSurface flags");
        match self.objects.get_mut(&surface).map(|l| &mut l.object) {
            Some(Object::Surface { attached: slot, .. }) if *slot == Some(attached) => {
                *slot = None;
            }
            other => panic!("DeleteAttachedSurface {attached:#x} from {other:?}"),
        }
        self.release(
            attached,
            "IDirectDrawSurface7::DeleteAttachedSurface",
            |o| matches!(o, Object::Surface { .. }),
        );
        self.release_log
            .push([LOG_DELETE_ATTACHED, surface, attached, 0]);
        0
    }

    fn device_release(&mut self, device: u32) -> u32 {
        let count = self.release(device, "IDirect3DDevice7::Release", |o| {
            matches!(o, Object::Device { .. })
        });
        self.release_log
            .push([LOG_DEVICE_RELEASE, device, count, 0]);
        count
    }

    fn device_set_render_state(&mut self, device: u32, state: u32, value: u32) -> u32 {
        self.device(device, "IDirect3DDevice7::SetRenderState");
        #[cfg(test)]
        self.state_log.push([2, state, value, 0]);
        self.set_state(StateCommand::Render(state, value));
        0
    }

    fn device_get_render_state(&mut self, device: u32, state: u32, value: &mut u32) -> u32 {
        self.device(device, "IDirect3DDevice7::GetRenderState");
        let answer = match self.render_states.get(&state) {
            Some(&answer) => answer,
            None => {
                let answer = *self.initial_render.get(&state).unwrap_or_else(|| {
                    panic!("Ngi32.dll RVA 0x6c6b: no captured value for render state {state}")
                });
                self.initial_answers += 1;
                self.render_states.insert(state, answer);
                answer
            }
        };
        *value = answer;
        #[cfg(test)]
        self.state_log.push([6, state, answer, 0]);
        0
    }

    fn device_begin_state_block(&mut self, device: u32) -> u32 {
        self.device(device, "IDirect3DDevice7::BeginStateBlock");
        assert!(self.recording.is_none(), "BeginStateBlock while recording");
        self.recording = Some(Vec::new());
        #[cfg(test)]
        self.state_log.push([3, 0, 0, 0]);
        0
    }

    fn device_end_state_block(&mut self, device: u32, handle: &mut u32) -> u32 {
        self.device(device, "IDirect3DDevice7::EndStateBlock");
        let commands = self
            .recording
            .take()
            .expect("EndStateBlock without BeginStateBlock");
        *handle = self.next_block;
        self.blocks.insert(self.next_block, commands);
        self.next_block += 1;
        #[cfg(test)]
        self.state_log.push([4, *handle, 0, 0]);
        0
    }

    fn device_get_texture_stage_state(
        &mut self,
        device: u32,
        stage: u32,
        kind: u32,
        value: &mut u32,
    ) -> u32 {
        self.device(device, "IDirect3DDevice7::GetTextureStageState");
        let answer = match self.stage_states.get(&(stage, kind)) {
            Some(&answer) => answer,
            None => {
                let answer = *self.initial_stage.get(&(stage, kind)).unwrap_or_else(|| {
                    panic!("Ngi32.dll RVA 0x6ccb: no captured value for stage {stage} state {kind}")
                });
                self.initial_answers += 1;
                self.stage_states.insert((stage, kind), answer);
                answer
            }
        };
        *value = answer;
        #[cfg(test)]
        self.state_log.push([8, stage, kind, answer]);
        0
    }

    fn device_set_texture_stage_state(
        &mut self,
        device: u32,
        stage: u32,
        kind: u32,
        value: u32,
    ) -> u32 {
        self.device(device, "IDirect3DDevice7::SetTextureStageState");
        #[cfg(test)]
        self.state_log.push([1, stage, kind, value]);
        self.set_state(StateCommand::Stage(stage, kind, value));
        0
    }

    fn device_validate(&mut self, device: u32, passes: &mut u32) -> u32 {
        self.device(device, "IDirect3DDevice7::ValidateDevice");
        let (hr, answer) = self
            .validate
            .pop_front()
            .unwrap_or_else(|| panic!("Ngi32.dll RVA 0x6a8f: ValidateDevice outcome not captured"));
        if hr == 0 {
            *passes = answer;
        }
        #[cfg(test)]
        self.state_log.push([5, hr, answer, 0]);
        hr
    }

    fn device_delete_state_block(&mut self, device: u32, handle: u32) -> u32 {
        self.device(device, "IDirect3DDevice7::DeleteStateBlock");
        assert!(
            self.blocks.remove(&handle).is_some(),
            "DeleteStateBlock: no state block {handle}"
        );
        self.release_log
            .push([LOG_DELETE_STATE_BLOCK, device, handle, 0]);
        0
    }

    fn vertex_buffer_release(&mut self, heap: &mut Heap, buffer: u32) -> u32 {
        let call = "Ngi32.dll RVA 0x11571 / 0x1166d / 0x9241";
        let (draw, locked) = match self.object(buffer, call) {
            Object::VertexBuffer {
                draw,
                desc,
                va,
                words,
            } => (
                *draw,
                words.is_none().then(|| {
                    (
                        *va,
                        vertex_buffer_words(desc).expect("captured description"),
                    )
                }),
            ),
            _ => panic!("{call}: Release of {buffer:#x}, which is not a vertex buffer"),
        };
        if self.objects[&buffer].refs == 1 {
            if let Some((va, expected)) = locked {
                assert!(
                    heap.blocks
                        .get(&va)
                        .is_some_and(|block| block.len() == expected),
                    "{call}: the locked memory {va:#x} is missing or has an incorrect size"
                );
                heap.blocks.remove(&va);
            }
        }
        let count = self.release(buffer, call, |o| matches!(o, Object::VertexBuffer { .. }));
        if count == 0 {
            self.release(draw, call, |o| matches!(o, Object::DirectDraw { .. }));
        }
        self.release_log
            .push([LOG_VERTEX_BUFFER_RELEASE, buffer, count, 0]);
        count
    }
}

impl Dx7 {
    /// IDirect3DDevice7::GetDirect3D, on the device created by that interface.
    pub(super) fn get_direct3d(&mut self, device: u32, out: &mut u32) -> u32 {
        let call = "Ngi32.dll RVA 0x116a4";
        let d3d = match self.object(device, call) {
            Object::Device { d3d } => *d3d,
            _ => panic!("{call}: GetDirect3D on {device:#x}, which is not a device"),
        };
        let draw = match self.object(d3d, call) {
            Object::Direct3D { draw, .. } => *draw,
            _ => panic!("{call}: {d3d:#x} is not an IDirect3D7"),
        };
        self.add_ref(d3d, call);
        self.add_ref(draw, call);
        *out = d3d;
        0
    }

    /// IDirect3D7::CreateVertexBuffer at Ngi32.dll RVA 0x116db.
    pub(super) fn create_vertex_buffer(
        &mut self,
        d3d: u32,
        desc: &[u32; 4],
        out: &mut u32,
        flags: u32,
    ) -> u32 {
        let call = "Ngi32.dll RVA 0x116db";
        let draw = match self.object(d3d, call) {
            Object::Direct3D { draw, .. } => *draw,
            _ => panic!("{call}: CreateVertexBuffer on {d3d:#x}, which is not an IDirect3D7"),
        };
        let words = vertex_buffer_words(desc)
            .filter(|_| flags == 0)
            .unwrap_or_else(|| {
                panic!("{call}: vertex buffer description {desc:x?}, flags {flags:#x} not captured")
            });
        let va = self.next_surface_memory;
        let end = u64::from(va) + (words as u64 * 4).div_ceil(16) * 16;
        assert!(
            end <= u64::from(SURFACE_MEMORY_END),
            "{call}: the vertex buffer memory is exhausted"
        );
        self.next_surface_memory = end as u32;
        let handle = self.fresh_handle();
        self.add_ref(draw, call);
        *out = self.create(
            handle,
            Object::VertexBuffer {
                draw,
                desc: *desc,
                va,
                words: Some(vec![0; words]),
            },
        );
        0
    }

    /// IDirect3DVertexBuffer7::Lock at Ngi32.dll RVA 0x1161b.
    pub(super) fn lock_vertex_buffer(
        &mut self,
        heap: &mut Heap,
        buffer: u32,
        flags: u32,
        data: &mut u32,
        size: u32,
    ) -> u32 {
        let call = "Ngi32.dll RVA 0x1161b";
        assert!(
            matches!(flags, 0x2021 | 0x1021) && size == 0,
            "{call}: vertex buffer Lock flags {flags:#x} or size pointer {size:#x} not captured"
        );
        let (va, desc, words) = match self.objects.get_mut(&buffer).map(|l| &mut l.object) {
            Some(Object::VertexBuffer {
                va, desc, words, ..
            }) => (*va, desc, words),
            _ => panic!("{call}: Lock of {buffer:#x}, which is not a vertex buffer"),
        };
        if words.is_none() {
            let expected = vertex_buffer_words(desc).expect("captured description");
            assert!(
                heap.blocks
                    .get(&va)
                    .is_some_and(|block| block.len() == expected),
                "{call}: the locked memory {va:#x} is missing or has an incorrect size"
            );
            *data = va;
            return 0;
        }
        let end = u64::from(va) + words.as_ref().expect("unlocked buffer").len() as u64 * 4;
        assert!(
            !overlaps(&heap.blocks, va, end, |w| w.len() as u64 * 4)
                && !overlaps(&heap.views, va, end, |b| b.len() as u64)
                && !overlaps(&heap.modules, va, end, |b| b.len() as u64),
            "{call}: vertex buffer memory {va:#x}..{end:#x} overlaps mapped memory"
        );
        heap.blocks
            .insert(va, words.take().expect("unlocked buffer"));
        *data = va;
        0
    }

    /// IDirect3DVertexBuffer7::Unlock at Ngi32.dll RVA 0x11636.
    pub(super) fn unlock_vertex_buffer(&mut self, heap: &mut Heap, buffer: u32) -> u32 {
        let call = "Ngi32.dll RVA 0x11636";
        let (va, desc, words) = match self.objects.get_mut(&buffer).map(|l| &mut l.object) {
            Some(Object::VertexBuffer {
                va, desc, words, ..
            }) => (*va, desc, words),
            _ => panic!("{call}: Unlock of {buffer:#x}, which is not a vertex buffer"),
        };
        if words.is_some() {
            return 0;
        }
        let expected = vertex_buffer_words(desc).expect("captured description");
        assert!(
            heap.blocks
                .get(&va)
                .is_some_and(|block| block.len() == expected),
            "{call}: the locked memory {va:#x} is missing or has an incorrect size"
        );
        *words = heap.blocks.remove(&va);
        0
    }

    /// The next surface handle: the profile's queue, then fresh handles.
    fn next_surface(&mut self) -> u32 {
        match self.surfaces.pop_front() {
            Some(handle) => handle,
            None => self.fresh_handle(),
        }
    }

    /// IDirectDraw7::CreateSurface (+0x18) of a texture with its mip chain,
    /// from 0xfe93 in 0xfb30 (the source textures of 0xf3d0 and the
    /// lockables of 0xf480): one surface per level, level i of (w >> i) x
    /// (h >> i), each with refs 1 and attached to the level above it (the
    /// top level's Release cascades down the chain). Returns level 0. The
    /// handles are handed out in level order. Whether a DirectX 7 surface
    /// holds a reference on its IDirectDraw7 is not captured; the
    /// DirectDraw object's count is not touched, as for the other surfaces.
    ///
    /// The stored description of each level is what Lock returns
    /// ([`Dx7::lock_texture`]):
    ///
    /// | dword | value | captured |
    /// |---|---|---|
    /// | [0] | 0x7c | |
    /// | [1] | the request's 0x121007 \| DDSD_PITCH | every Lock of 0xf9b0 and 0x107b0 |
    /// | [2], [3] | the level's height and width | yes |
    /// | [4] | lPitch, width * bytes per texel | yes, for the square 16-bit levels of width 8..256 |
    /// | [6] | the levels from this one down | yes (`mips=left`) |
    /// | [9] | the level's VA | |
    /// | [18..26] | the request's DDPIXELFORMAT | flags, fourcc, bit count, masks (`==F9B0_PF`); dwSize not printed |
    /// | [26] | the request's caps \| DDSCAPS_SYSTEMMEMORY | yes |
    /// | [27] | the request's caps2, \| DDSCAPS2_MIPMAPSUBLEVEL below level 0 | yes |
    /// | [30] | the request's dwTextureStage | not captured |
    /// | [5], [7], [8], [10..18], [28], [29] | 0 | not captured |
    ///
    /// The words not captured are not read by Ngi32: 0xf9b0 reads only [4]
    /// (0xfa91) and [9] (0xfa51), 0x107b0 only [4] and [9]. The initial
    /// texels (zero here) are not captured either; the font and the
    /// lightmaps overwrite every texel.
    fn create_texture_surface(&mut self, desc: &SurfaceDesc) -> u32 {
        let call = "Ngi32.dll RVA 0xfe93";
        assert_eq!(
            desc[1], TEXTURE_REQUEST_FLAGS,
            "{call}: texture surface flags not captured"
        );
        assert_eq!(
            desc[26], TEXTURE_REQUEST_CAPS,
            "{call}: texture surface caps not captured"
        );
        // 0x90 (TEXTUREMANAGE | OPAQUE) for the source textures, 0x14 on
        // every Lock of a lockable (0x107b0).
        assert!(
            matches!(desc[27], 0x90 | 0x14),
            "{call}: texture surface caps2 {:#x} not captured",
            desc[27]
        );
        assert!(
            desc[28] == 0 && desc[29] == 0 && desc[30] <= 1,
            "{call}: texture surface caps3, caps4 or texture stage not captured"
        );
        assert!(
            desc[4] == 0 && desc[5] == 0 && desc[7..18].iter().all(|&w| w == 0),
            "{call}: texture surface description words not captured"
        );
        let (height, width, levels) = (desc[2], desc[3], desc[6]);
        assert!(
            height > 0 && width > 0 && levels >= 1,
            "{call}: a {width}x{height} texture of {levels} levels is not captured"
        );
        let format: [u32; 8] = desc[18..26].try_into().expect("DDPIXELFORMAT");
        assert!(
            profile::TEXTURE_FORMATS.contains(&format),
            "{call}: pixel format {format:x?} is not an enumerated texture format"
        );
        let bits = format[3];
        assert!(
            bits != 0 && bits.is_multiple_of(8),
            "{call}: a texture surface of {bits} bits per texel is not modelled"
        );
        let handles: Vec<u32> = (0..levels).map(|_| self.next_surface()).collect();
        for (i, &handle) in handles.iter().enumerate() {
            let (w, h) = (width >> i, height >> i);
            // DirectDraw's own clamp of a level below 1 is not captured;
            // 0x10290 never asks for one (its minimum is 8).
            assert!(
                w >= 1 && h >= 1,
                "{call}: mip level {i} of a {width}x{height} texture is below 1x1"
            );
            let pitch = w * (bits / 8);
            let bytes = pitch * h;
            let va = self.next_surface_memory;
            let end = u64::from(va) + u64::from(bytes.div_ceil(16) * 16);
            assert!(
                end <= u64::from(SURFACE_MEMORY_END),
                "{call}: the texture memory is exhausted"
            );
            self.next_surface_memory = end as u32;
            let mut level: SurfaceDesc = [0; 31];
            level[0] = 0x7c;
            level[1] = desc[1] | DDSD_PITCH;
            level[2] = h;
            level[3] = w;
            level[4] = pitch;
            level[6] = levels - i as u32;
            level[9] = va;
            level[18..26].copy_from_slice(&format);
            level[26] = desc[26] | DDSCAPS_SYSTEMMEMORY;
            level[27] = desc[27] | if i > 0 { DDSCAPS2_MIPMAPSUBLEVEL } else { 0 };
            level[30] = desc[30];
            self.texture_memory.insert(
                handle,
                TextureMemory {
                    va,
                    words: Some(vec![0; bytes.div_ceil(4) as usize]),
                    unlocks: 0,
                },
            );
            self.create(
                handle,
                Object::Surface {
                    desc: level,
                    attached: handles.get(i + 1).copied(),
                    clipper: None,
                },
            );
        }
        handles[0]
    }

    /// IDirectDrawSurface7::Lock (+0x64) of a texture-surface level, the
    /// arguments checked by the caller (`ResourceCom::surface_lock`): its
    /// stored description into `desc`, and its texels into `heap` at
    /// lpSurface (desc[9]) until Unlock. Returns 0 (hr 0 with a non-null
    /// lp on every captured Lock).
    ///
    /// The pitch is captured only for square 16-bit levels of width
    /// 8..=256 (width * 2: the f9b0 sizes 8..256 and the 0x107b0 lockables
    /// of 32, 128 and 256); any other level is an explicit error.
    pub(super) fn lock_texture(
        &mut self,
        heap: &mut Heap,
        surface: u32,
        desc: &mut SurfaceDesc,
    ) -> u32 {
        let call = "Ngi32.dll RVA 0xfa4c / 0x107f4";
        assert_eq!(desc[0], 0x7c, "{call}: DDSURFACEDESC2 size");
        let stored = match self.object(surface, call) {
            Object::Surface { desc, .. } if desc[26] & DDSCAPS_TEXTURE != 0 => *desc,
            other => panic!("{call}: Lock of {surface:#x}, not a texture surface: {other:?}"),
        };
        let (h, w, bits) = (stored[2], stored[3], stored[21]);
        assert!(
            w == h && (8..=256).contains(&w) && w.is_power_of_two() && bits == 16,
            "{call}: the lock pitch of a {w}x{h} {bits}-bit surface is not captured \
             (captured: square 16-bit levels of width 8, 16, 32, 64, 128 and 256)"
        );
        let memory = self
            .texture_memory
            .get_mut(&surface)
            .unwrap_or_else(|| panic!("{call}: the texture surface {surface:#x} has no memory"));
        let words = memory.words.take().unwrap_or_else(|| {
            panic!("{call}: a second Lock of {surface:#x} before Unlock is not captured")
        });
        let va = memory.va;
        let end = u64::from(va) + words.len() as u64 * 4;
        assert!(
            !overlaps(&heap.blocks, va, end, |w| w.len() as u64 * 4)
                && !overlaps(&heap.views, va, end, |b| b.len() as u64)
                && !overlaps(&heap.modules, va, end, |b| b.len() as u64),
            "{call}: the texture memory {va:#x}..{end:#x} of {surface:#x} overlaps mapped memory"
        );
        heap.blocks.insert(va, words);
        *desc = stored;
        0
    }

    /// IDirectDrawSurface7::Unlock (+0x80) of a locked texture-surface
    /// level, the arguments checked by the caller
    /// (`ResourceCom::surface_unlock`): the texels leave `heap` and the
    /// model keeps them. Returns 0.
    pub(super) fn unlock_texture(&mut self, heap: &mut Heap, surface: u32) -> u32 {
        let call = "Ngi32.dll RVA 0xfab9 / 0x10b5c";
        self.object(surface, call);
        let memory = self
            .texture_memory
            .get_mut(&surface)
            .filter(|memory| memory.words.is_none())
            .unwrap_or_else(|| {
                panic!("{call}: Unlock of {surface:#x}, which is not a locked texture surface")
            });
        let va = memory.va;
        let words = heap
            .blocks
            .remove(&va)
            .unwrap_or_else(|| panic!("{call}: Unlock: the locked memory {va:#x} left the heap"));
        memory.words = Some(words);
        memory.unlocks = memory.unlocks.wrapping_add(1);
        0
    }

    /// Return the borrowed host storage after an interrupted Rust call. This
    /// does not model a DirectDraw Unlock or increment the Unlock count.
    pub(super) fn abandon_texture_lock(&mut self, heap: &mut Heap, surface: u32) {
        let memory = self
            .texture_memory
            .get_mut(&surface)
            .filter(|memory| memory.words.is_none())
            .unwrap_or_else(|| panic!("shadow surface {surface:#x} is not locked"));
        let words = heap
            .blocks
            .remove(&memory.va)
            .unwrap_or_else(|| panic!("shadow surface storage {:#x} left the heap", memory.va));
        memory.words = Some(words);
    }

    /// One level of a texture surface as the model keeps it between
    /// Locks: its stored description (what Lock returns), the level
    /// attached below it, its texels and the count of its Unlocks. `None`
    /// while the level is locked, and for a handle that is not a live
    /// texture-surface level.
    pub(super) fn texture_level(
        &self,
        surface: u32,
    ) -> Option<(SurfaceDesc, Option<u32>, &[u32], u32)> {
        let Some(Live {
            object: Object::Surface { desc, attached, .. },
            ..
        }) = self.objects.get(&surface)
        else {
            return None;
        };
        let memory = self.texture_memory.get(&surface)?;
        let words = memory.words.as_deref()?;
        Some((*desc, *attached, words, memory.unlocks))
    }

    /// The texels of a texture-surface level as the model keeps them
    /// between Locks (`None` while locked or for another surface).
    #[cfg(test)]
    pub(super) fn texture_words(&self, surface: u32) -> Option<&[u32]> {
        self.texture_memory
            .get(&surface)
            .and_then(|memory| memory.words.as_deref())
    }
}

/// Word counts of the three captured vertex-buffer descriptions.
fn vertex_buffer_words(desc: &[u32; 4]) -> Option<usize> {
    // XYZ or XYZRHW, DIFFUSE and SPECULAR, one or two pairs of UVs.
    let stride = match *desc {
        [0x10, 0x10000 | 0x10800, 0x2c2, 1500] => 3 + 2 + 4,
        [0x10, 0x10000 | 0x10800, 0x1c2, 1500] => 3 + 2 + 2,
        [0x10, 0x10000, 0x1c4, 2500] => 4 + 2 + 2,
        _ => return None,
    };
    Some(stride * desc[3] as usize)
}

// Whether an entry of `map` (start address -> memory of `len` bytes)
// overlaps the bytes `start..end`.
fn overlaps<T>(map: &BTreeMap<u32, T>, start: u32, end: u64, len: impl Fn(&T) -> u64) -> bool {
    let before = map
        .range(..=start)
        .next_back()
        .is_some_and(|(&at, memory)| u64::from(at) + len(memory) > u64::from(start));
    let after = map
        .range(start..)
        .next()
        .is_some_and(|(&at, _)| u64::from(at) < end);
    before || after
}

fn error_branch_2a10() -> ! {
    panic!("Ngi32.dll RVA 0x2a10 error branch: not answered (malloc does not fail in the adapter)")
}

#[cfg(test)]
mod terrain_shader;

#[cfg(test)]
mod allocation_tests {
    use super::*;

    #[test]
    fn operator_new_reports_exhausted_address_space() {
        let mut dx7 = Dx7::captured();
        dx7.news.clear();
        dx7.fresh_block = 0xffff_fff0;
        assert_eq!(dx7.operator_new(17), 0);
        assert_eq!(dx7.operator_new(16), 0xffff_fff0);
        assert_eq!(dx7.operator_new(1), 0);
        assert_eq!(dx7.operator_new(0), 0);
    }

    #[test]
    fn backing_failure_preserves_candidate_and_capture() {
        let mut dx7 = Dx7::captured();
        dx7.news.clear();
        dx7.fresh_block = 0xffff_ff60;
        assert!(dx7.operator_new_with_storage(0x94, |_| None).is_none());
        assert_eq!(dx7.fresh_block, 0xffff_ff60);
        let (address, words) = dx7
            .operator_new_with_storage(0x94, |count| Some(vec![0; count]))
            .unwrap();
        assert_eq!(
            (address, words.len(), dx7.fresh_block),
            (0xffff_ff60, 0x25, 0)
        );

        dx7.news.extend([Some(0x1234), Some(0), None, Some(0x5678)]);
        assert!(dx7.operator_new_with_storage(0, |_| None).is_none());
        assert_eq!(dx7.news.front(), Some(&Some(0x1234)));
        let (address, words) = dx7
            .operator_new_with_storage(0, |n| Some(vec![0; n]))
            .unwrap();
        assert_eq!((address, words.len()), (0x1234, 0));
        assert!(dx7.operator_new_with_storage(0, |_| panic!()).is_none());
        assert!(dx7.operator_new_with_storage(0, |_| panic!()).is_none());
        assert_eq!(
            dx7.operator_new_with_storage(0, |_| Some(vec![]))
                .unwrap()
                .0,
            0x5678
        );
        assert!(dx7.news.is_empty());
    }

    #[test]
    fn impossible_address_skips_backing_and_zero_size_advances() {
        let mut dx7 = Dx7::captured();
        dx7.news.clear();
        dx7.fresh_block = 0xffff_fff0;
        assert!(dx7
            .operator_new_with_storage(u32::MAX, |_| panic!())
            .is_none());
        assert_eq!(dx7.fresh_block, 0xffff_fff0);
        assert_eq!(
            dx7.operator_new_with_storage(0, |_| Some(vec![]))
                .unwrap()
                .0,
            0xffff_fff0
        );
        assert_eq!(dx7.fresh_block, 0);
        assert!(dx7.operator_new_with_storage(1, |_| panic!()).is_none());
    }
}
