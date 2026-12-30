//! Caller stand-ins for the startup and the shutdown of the Ngi32.dll
//! renderer: the code of other modules (and of Ngi32's DllMain) that runs
//! before and around niCreate3DRender, and after the game loop up to Ngi32's
//! DLL_PROCESS_DETACH, in the original. None of these functions is a port:
//! each one replays, in the original order and with the original arguments,
//! the calls its module makes into the ported Ngi32 functions, so that the
//! ported chain runs from the same state as in the game. Their own
//! computations are kept to what decides those calls.
//!
//! Listed deviations of the stand-ins:
//! - services 0x1340: MoveWindow, UpdateWindow and SetForegroundWindow are
//!   not made (winit places and shows the window);
//! - DllMain 0x2d70: the rsqrt table loop 0x2ec0 (.data 0x39df8) is left to
//!   its own task (the table exists only as a test constant);
//! - the FPU environment: `CtorCom` has no way to hand the MXCSR that
//!   IDirect3D7::CreateDevice leaves to the running niCreate3DRender, so the
//!   sticky flags 0x1dff0 adds afterwards are ORed into the runtime's value
//!   when niCreate3DRender returns. 0x1dff0 is the only MXCSR user after
//!   CreateDevice and runs with every exception masked, so the order of
//!   the two does not change any result;
//! - the shutdown ([`shutdown`]) runs the Ngi32 sound and display releases
//!   of iron3d deleteSubsystems 0x5c1c0. The release of the objects
//!   0x1010a604..0x1010a60c and the window object remains outside this path;
//!   of World3D DllMain's detach only ClipCursor(NULL) is made.

use fparkan_platform::ngi32::init_dispatch;
use fparkan_x87::ngi32::construct::{
    read_registry_2b70, CtorData, FEATURES, FORCE_CPU, IMAGE_BASE, MODULES,
};
use fparkan_x87::ngi32::cpu::{cpu_features_15a90, Processor};
use fparkan_x87::ngi32::create::{
    create_3d_render_5660, release_7d80, renderer_mut, RENDERER_VTABLE,
};
use fparkan_x87::ngi32::driver::{
    delete_block, free_drivers_49d0, get_3d_render_5640, get_d3d_driver_amount_4b60,
    get_d3d_driver_caps_5460, get_d3d_video_mode_list_4a80, get_max_texture_size_55e0,
    select_d3d_driver_5410, DriverCom, Drivers, Heap,
};
use fparkan_x87::ngi32::render::Globals;
use fparkan_x87::ngi32::resfile::{close_res_files_119f0, release_res_path_11750};
use fparkan_x87::ngi32::resource::ResourceLists;
use fparkan_x87::ngi32::sound::lifetime::{detach_c1e0, release_c920, SOUND_VTABLE};
use fparkan_x87::ngi32::texture::{add_ref, Texture};
use fparkan_x87::services::{
    bpp_4ad0, copy_dimensions_20f0, height_4ac0, set_dimensions_cw, width_4ab0,
};
use fparkan_x87::X87Stack;

use super::dx7::Dx7;
use super::ngi_com::Ngi;

/// The image base of the port's Ngi32.dll (VA = RVA + 0x10000000).
pub(super) const IMAGE_BASE_VA: u32 = 0x1000_0000;

/// The [CS] values of Iron_3D.ini that the startup reads, as the original
/// reads them: GetPrivateProfileStringA with the default "error", then atol,
/// so a missing key gives 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DisplaySettings {
    /// DISPLAY_WIDTH, DISPLAY_HEIGHT, BITDEPTH (services 0x1340).
    pub width: u32,
    pub height: u32,
    pub bpp: u32,
    /// WINDOW_MODE (services 0x1340).
    pub window_mode: u32,
    /// CURRENT_D3DCARD (iron3d 0x5400).
    pub card: i32,
}

/// A failure the original reports to the user and stops on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum StartupError {
    /// iron3d createSubsystems 0x5bc9e: no Direct3D driver ("Direct 3D not
    /// detected" message box, createSubsystems returns false).
    NoDirect3D,
}

impl std::fmt::Display for StartupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoDirect3D => write!(
                f,
                "iron3d.dll createSubsystems 0x5bc9e: no Direct3D driver (Direct 3D not detected)"
            ),
        }
    }
}

/// A point of DllMain at which the test harness looks at the .data words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AttachPoint {
    /// 0x2e2e, 0x15a90 returned; its result is not stored yet.
    AfterCpu(u32),
    /// 0x2e42, after the registry read 0x2b70(1).
    AfterRegistry,
    /// Before init_dispatch call `n` (0..4), the flags set.
    Flags(usize),
    /// After init_dispatch call `n`.
    Dispatch(usize),
}

/// One driver of the services display object (0x20-byte record of the
/// vector at display +0x4b8), with the Ngi32 answers that built it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct DisplayDriver {
    /// niSelectD3DDriver(i), the record's name pointer, and the name.
    pub(super) select: u32,
    pub(super) name: Vec<u8>,
    /// niGetD3DDriverCaps(i); record +0x19 / +0x1b = caps & 0x100000.
    pub(super) caps: u32,
    pub(super) windowed: bool,
    /// niGetMaxTextureSize(i, &w) (the return value is discarded by
    /// services) and w; record +0x1c = w != 0.
    pub(super) max_texture: u32,
    pub(super) out: u32,
    /// niGetD3DVideoModeList(0, &list) count and list.
    pub(super) mode_count: u32,
    pub(super) mode_list: u32,
    /// The listed modes of at least 640x480: {w, h, bpp, aspect, scale X, scale Y}.
    pub(super) modes: Vec<[u32; 6]>,
}

/// The services display object as far as the startup uses it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Display {
    /// +0x4b8, the driver vector of 0x1040.
    pub(super) drivers: Vec<DisplayDriver>,
    /// +0x4e4 "current driver": `None` keeps the "Generic" default record
    /// (one 640x480x16 mode, flags 0).
    pub(super) current: Option<usize>,
    /// +0x4fc, windowed.
    pub(super) windowed: bool,
    /// The index 0x2120 chose and +0x504, the chosen mode.
    pub(super) mode_index: u32,
    pub(super) mode: [u32; 6],
    /// +4, the renderer niGet3DRender returned at 0x1565.
    pub(super) renderer: u32,
    /// The renderer's reference count right after that niGet3DRender, before
    /// the Release at 0x1579 (the value AddRef 0x10180 returned).
    pub(super) refs_after_get: u32,
}

/// The Ngi32.dll state after the startup.
pub(super) struct Started {
    pub(super) heap: Heap,
    pub(super) lists: ResourceLists,
    pub(super) globals: Globals,
    pub(super) drivers: Drivers,
    pub(super) data: CtorData,
    pub(super) control_word: u16,
    pub(super) x87: X87Stack,
    pub(super) mxcsr: u32,
    pub(super) display: Display,
    /// World3D 0x10795170, the renderer stdNewScreenSize keeps.
    pub(super) world_renderer: u32,
}

/// The startup of iron3d createSubsystems 0x5bbc0 up to services InitRender
/// 0x1340, after Ngi32's DllMain attach.
pub(super) fn startup(
    dx7: &mut Dx7,
    cpu: &mut impl Processor,
    settings: &DisplaySettings,
    window: u32,
) -> Result<Started, StartupError> {
    startup_observed(dx7, cpu, settings, window, &mut |_, _| {})
}

/// [`startup`] with an observer of DllMain's .data words.
pub(super) fn startup_observed(
    dx7: &mut Dx7,
    cpu: &mut impl Processor,
    settings: &DisplaySettings,
    window: u32,
    observe: &mut dyn FnMut(AttachPoint, &CtorData),
) -> Result<Started, StartupError> {
    let (control_word, mxcsr) = dx7.fpu();
    let mut started = Started {
        heap: Heap::default(),
        lists: ResourceLists::default(),
        globals: Globals {
            hresult: 0,
            driver_ptr: 0,
            draw: 0,
            device: 0,
            window: 0,
        },
        drivers: Drivers::default(),
        data: CtorData::default(),
        control_word,
        x87: X87Stack::EMPTY,
        mxcsr,
        display: Display::default(),
        world_renderer: 0,
    };
    dll_main_attach_2d70(&mut started.data, &mut started.drivers, dx7, cpu, observe);
    // services 0x4479: the initial display mode, after Ngi32 DllMain.
    set_dimensions_cw(
        &mut started.x87,
        started.control_word,
        &mut started.display.mode,
        640,
        480,
        16,
    );
    // iron3d 0x5bc92: display->0x1040(hwnd, "iron_3d.ini").
    enumerate_drivers_1040(&mut started, dx7, window);
    // iron3d 0x5bc9e: display->0x4cc0(), the driver count.
    if started.display.drivers.is_empty() {
        return Err(StartupError::NoDirect3D);
    }
    // iron3d 0x5bd0b: display->0x4d10(CURRENT_D3DCARD).
    select_card_4d10(&mut started, settings.card);
    // iron3d 0x5bd18: display->0x1340(hwnd).
    init_render_1340(&mut started, dx7, settings, window);
    Ok(started)
}

/// Caller stand-in for Ngi32.dll DllMain 0x2d70, DLL_PROCESS_ATTACH, the
/// part that writes .data (dllmain.md, section 1).
pub(super) fn dll_main_attach_2d70(
    data: &mut CtorData,
    drivers: &mut Drivers,
    dx7: &mut Dx7,
    cpu: &mut impl Processor,
    observe: &mut dyn FnMut(AttachPoint, &CtorData),
) -> u32 {
    // 0x2d84: DisableThreadLibraryCalls(hinst) changes no .data.
    // 0x2d8c
    data.dispatch[IMAGE_BASE] = IMAGE_BASE_VA;
    // 0x2d92: CoInitialize(NULL), result ignored.
    let ddraw = dx7.load_library(b"DDRAW");
    data.dispatch[MODULES] = ddraw;
    if ddraw != 0 {
        data.direct_draw_create = dx7.get_proc_address(ddraw, b"DirectDrawCreate");
        drivers.create_ex = dx7.get_proc_address(ddraw, b"DirectDrawCreateEx");
        drivers.enumerate = dx7.get_proc_address(ddraw, b"DirectDrawEnumerateA");
        drivers.enumerate_ex = dx7.get_proc_address(ddraw, b"DirectDrawEnumerateExA");
    }
    let dsound = dx7.load_library(b"DSOUND");
    data.dispatch[MODULES + 1] = dsound;
    if dsound != 0 {
        data.direct_sound[0] = dx7.get_proc_address(dsound, b"DirectSoundCreate");
        data.direct_sound[1] = dx7.get_proc_address(dsound, b"DirectSoundEnumerateA");
    }
    // 0x2e29
    let features = cpu_features_15a90(dx7, cpu);
    observe(AttachPoint::AfterCpu(features), data);
    data.dispatch[FEATURES] = features;
    // 0x2e33: ngiProfileStart 0x2990 is a bare RET.
    // 0x2e3d
    read_registry_2b70(data, drivers, dx7, 1);
    observe(AttachPoint::AfterRegistry, data);
    // 0x2e42..0x2ebb: four rounds, [0x3a170] re-read before each.
    for (round, bit) in [15, 18, 23, 24].into_iter().enumerate() {
        if data.dispatch[FORCE_CPU + 5] == 0 {
            data.dispatch[FORCE_CPU + round] = (data.dispatch[FEATURES] >> bit) & 1;
        }
        observe(AttachPoint::Flags(round), data);
        init_dispatch(&mut data.dispatch, IMAGE_BASE_VA);
        observe(AttachPoint::Dispatch(round), data);
    }
    // 0x2ec0..0x2f03: the rsqrt table 0x39df8 (not here, see the module).
    1
}

// The renderer's vtable slot +0x08 (AddRef 0x10180) as niGet3DRender calls it.
fn renderer_add_ref(heap: &mut Heap, this: u32) -> u32 {
    let renderer = renderer_mut(heap, this);
    assert_eq!(
        renderer[0], RENDERER_VTABLE,
        "Ngi32.dll RVA 0x5640: object {this:#x} is not a renderer"
    );
    let head: &mut Texture = (&mut renderer[..24]).try_into().expect("24 words");
    add_ref(head)
}

// niGet3DRender 0x5640 with the AddRef it makes.
pub(super) fn get_3d_render(heap: &mut Heap, drivers: &mut Drivers) -> u32 {
    get_3d_render_5640(drivers, |this| renderer_add_ref(heap, this))
}

/// Caller stand-in for services.dll 0x1040 (display +0x64), the driver
/// enumeration, RVAs 0x10b9..0x12c3 (services.md).
fn enumerate_drivers_1040(started: &mut Started, dx7: &mut Dx7, window: u32) {
    // 0x107d..0x10b6: the driver vector is cleared.
    started.display.drivers.clear();
    // 0x10b9..0x10dd
    loop {
        let renderer = get_3d_render(&mut started.heap, &mut started.drivers);
        if renderer == 0 {
            break;
        }
        for _ in 0..2 {
            let Started {
                heap,
                globals,
                drivers,
                data,
                lists,
                ..
            } = started;
            release_7d80(globals, drivers, data, heap, lists, dx7, renderer);
        }
    }
    let Started {
        heap,
        globals,
        drivers,
        display,
        control_word,
        x87,
        ..
    } = started;
    // 0x10e4
    let n = get_d3d_driver_amount_4b60(globals, drivers, heap, dx7, window) as i32;
    for i in 0..n.max(0) {
        // 0x1105
        let select = select_d3d_driver_5410(drivers, heap, i);
        let name: Vec<u8> = (0..)
            .map(|k| heap.byte(select + k, 0x5410))
            .take_while(|&b| b != 0)
            .collect();
        // 0x115c
        let caps = get_d3d_driver_caps_5460(globals, drivers, heap, x87, i);
        // 0x117a
        let mut out = 0;
        let max_texture = get_max_texture_size_55e0(drivers, heap, i, Some(&mut out));
        // 0x120d
        let mut list = 0;
        let count = get_d3d_video_mode_list_4a80(drivers, heap, dx7, 0, &mut list);
        let modes = (0..count)
            .map(|k| {
                let at = list + 0x10 * k;
                [
                    heap.word(at, 0x4a80),
                    heap.word(at + 4, 0x4a80),
                    heap.word(at + 8, 0x4a80),
                ]
            })
            .filter(|m| m[0] >= 640 && m[1] >= 480)
            .map(|[width, height, bpp]| {
                let mut mode = [0; 6];
                // services 0x1236..0x1279.
                set_dimensions_cw(
                    x87,
                    *control_word,
                    &mut mode,
                    width as i32,
                    height as i32,
                    bpp,
                );
                mode
            })
            .collect();
        display.drivers.push(DisplayDriver {
            select,
            name,
            caps,
            windowed: caps & 0x10_0000 != 0,
            max_texture,
            out,
            mode_count: count,
            mode_list: list,
            modes,
        });
    }
}

/// Caller stand-in for services.dll 0x4d10 (display +0x48), select card.
fn select_card_4d10(started: &mut Started, index: i32) {
    if index < 0 || index as usize >= started.display.drivers.len() {
        return;
    }
    started.display.current = Some(index as usize);
    // 0x4e38: tail jump to niSelectD3DDriver(idx).
    select_d3d_driver_5410(&mut started.drivers, &started.heap, index);
}

/// Caller stand-in for services.dll 0x2120, the mode lookup on the current
/// driver record.
fn mode_lookup_2120(modes: &[[u32; 6]], width: u32, height: u32, bpp: u32) -> u32 {
    let distance = |a: u32, b: u32| (a.wrapping_sub(b) as i32).wrapping_abs() as u32;
    let scores: Vec<i32> = modes
        .iter()
        .map(|m| {
            (distance(m[1], height).wrapping_add(distance(m[0], width)))
                .wrapping_mul(100)
                .wrapping_add(distance(m[2], bpp)) as i32
        })
        .collect();
    assert!(
        !scores.is_empty(),
        "services.dll RVA 0x2260: empty mode list (access violation in the original)"
    );
    let mut best = 0;
    for (k, &score) in scores.iter().enumerate() {
        if score < scores[best] {
            best = k;
        }
    }
    best as u32
}

/// Caller stand-in for services.dll 0x1340 (display +0x08), InitRender.
fn init_render_1340(started: &mut Started, dx7: &mut Dx7, settings: &DisplaySettings, window: u32) {
    let (allowed, modes) = match started.display.current {
        Some(k) => {
            let driver = &started.display.drivers[k];
            (driver.windowed, driver.modes.clone())
        }
        // The "Generic" record: one 640x480x16 mode, flags 0.
        None => {
            let mut mode = [0; 6];
            set_dimensions_cw(
                &mut started.x87,
                started.control_word,
                &mut mode,
                640,
                480,
                16,
            );
            (false, vec![mode])
        }
    };
    // 0x1478 setWindowed(WINDOW_MODE != 0), forced to 0 without +0x4fd.
    started.display.windowed = settings.window_mode != 0 && allowed;
    let flags = if started.display.windowed { 0x10 } else { 0 };
    // 0x151c, 0x1531
    let index = mode_lookup_2120(&modes, settings.width, settings.height, settings.bpp);
    started.display.mode_index = index;
    let mut mem = [0; 12];
    mem[..6].copy_from_slice(&started.display.mode);
    mem[6..].copy_from_slice(&modes[index as usize]);
    copy_dimensions_20f0(&mut started.x87, &mut mem, 0, 6);
    started.display.mode.copy_from_slice(&mem[..6]);
    let bpp = bpp_4ad0(&started.display.mode);
    let height = height_4ac0(&started.display.mode);
    let width = width_4ab0(&started.display.mode);
    // 0x1552
    started.world_renderer = new_screen_size_142a0(started, dx7, width, height, bpp, flags, window);
    // 0x1565: this+4 = niGet3DRender() (AddRef); 0x1579 Release.
    let mut refs = 0;
    let renderer = {
        let Started { heap, drivers, .. } = &mut *started;
        get_3d_render_5640(drivers, |this| {
            refs = renderer_add_ref(heap, this);
            refs
        })
    };
    started.display.renderer = renderer;
    started.display.refs_after_get = refs;
    if renderer != 0 {
        let Started {
            heap,
            globals,
            drivers,
            data,
            lists,
            ..
        } = started;
        release_7d80(globals, drivers, data, heap, lists, dx7, renderer);
    }
}

/// Caller stand-in for World3D.dll stdNewScreenSize 0x142a0, the path with
/// argument 6 = 1 when no renderer exists yet.
fn new_screen_size_142a0(
    started: &mut Started,
    dx7: &mut Dx7,
    width: u32,
    height: u32,
    bpp: u32,
    flags: u32,
    window: u32,
) -> u32 {
    let existing = get_3d_render(&mut started.heap, &mut started.drivers);
    assert_eq!(
        existing, 0,
        "World3D.dll RVA 0x142a0: re-initialising an existing renderer (vtbl+0x74) is not ported"
    );
    let (_, entry_mxcsr) = dx7.fpu();
    let mut mxcsr = entry_mxcsr;
    let Started {
        heap,
        globals,
        drivers,
        data,
        x87,
        ..
    } = started;
    // The C0 from Ngi32's driver-cap comparisons at 0x554b..0x559d
    // survives the World3D call and CreateDevice's switch from CW 0x027f to 0x007f.
    let renderer = create_3d_render_5660(
        globals, drivers, data, heap, dx7, &mut mxcsr, x87, width, height, bpp, flags, window,
    );
    let (control_word, runtime_mxcsr) = dx7.fpu();
    started.control_word = control_word;
    started.mxcsr = runtime_mxcsr | (mxcsr & 0x3f);
    // World3D [0x100234dc] = 1 (.data initial value).
    let mut rect = [0; 4];
    dx7.get_window_rect(window, &mut rect);
    dx7.clip_cursor(&rect);
    renderer
}

/// The shutdown after the game loop, in the original order:
/// iron3d deleteSubsystems 0x5c1c0 calls services 0x11950 at 0x5c217,
/// then services 0x15a0 (display +0x0c) at 0x5c22c, which releases the
/// renderer through World3D stdNewScreenSize;
/// iron_3d.exe then unloads the DLLs (0x132e), World3D's DllMain detach
/// releases the cursor clip, and Ngi32's DllMain detach releases any
/// remaining sound references and frees the driver list (the display
/// capture's order: `==SVC shutdown`, `==W3D DllMain
/// ClipCursor(NULL) process_detach`, `==DLLMAIN reason=0`).
pub(super) fn shutdown(ngi: &mut Ngi, dx7: &mut Dx7) {
    ngi.close_sound_11950(dx7);
    shut_down_display_15a0(ngi, dx7);
    if ngi.terrain_buffers.shader.module_719f0 != 0 {
        ngi.detach_terrain_e820(dx7);
    }
    world3d_dll_main_detach_2820(dx7);
    ngi.detach_net_4930(dx7);
    dll_main_detach_2d70(ngi, dx7);
}

/// Caller stand-in for services.dll 0x15a0 (display +0x0c), thiscall(hwnd):
/// `this+4 = stdNewScreenSize(0, 0, 0, 0, hwnd, 0)` (0x15b2 / 0x15b7), then
/// AL = 1. The display object is not kept after the startup; its +4 would
/// get the 0 that stdNewScreenSize returns.
fn shut_down_display_15a0(ngi: &mut Ngi, dx7: &mut Dx7) {
    new_screen_size_down_142a0(ngi, dx7);
}

/// Caller stand-in for World3D.dll stdNewScreenSize 0x142a0 with argument
/// 6 = 0 (0x142ac..0x142ef), returns 0. It makes no Win32 call and does not
/// read the other arguments.
fn new_screen_size_down_142a0(ngi: &mut Ngi, dx7: &mut Dx7) -> u32 {
    let Ngi {
        heap,
        globals,
        drivers,
        data,
        world_renderer,
        lists,
        ..
    } = ngi;
    // 0x142ac: [0x10795170]; 0x142b8 its Release (vtbl +4 = 0x7d80), the
    // count ignored.
    if *world_renderer != 0 {
        release_7d80(globals, drivers, data, heap, lists, dx7, *world_renderer);
    }
    // 0x142bb
    *world_renderer = 0;
    // 0x142c5..0x142e7: niGet3DRender (AddRef) and two Releases, until it
    // returns NULL: a net -1 per pass.
    loop {
        let renderer = get_3d_render(heap, drivers);
        if renderer == 0 {
            break;
        }
        for _ in 0..2 {
            release_7d80(globals, drivers, data, heap, lists, dx7, renderer);
        }
    }
    // 0x142e9
    0
}

/// Caller stand-in for World3D.dll DllMain 0x2820, DLL_PROCESS_DETACH: the
/// ClipCursor(NULL) at 0x287d. Its CoUninitialize at 0x2883 is not made, as
/// the CoInitialize of its attach (0x284c) is not: no COM object of this
/// process comes from them.
fn world3d_dll_main_detach_2820(dx7: &mut Dx7) {
    dx7.release_cursor_clip();
}

/// Caller stand-in for Ngi32.dll DllMain 0x2d70, DLL_PROCESS_DETACH
/// (0x2f16..0x2f86, dllmain.md section 1). Returns 1. It does not clear
/// .data 0x3a36c..0x3a380, 0x3a194, 0x3a158 or the CPU flags. The CRT
/// detach 0x2afdd that runs after it (entry 0x2b105) is not made.
pub(super) fn dll_main_detach_2d70(ngi: &mut Ngi, dx7: &mut Dx7) -> u32 {
    let Ngi {
        heap,
        globals,
        drivers,
        data,
        res_files,
        sound,
        terrain_view,
        ..
    } = ngi;
    // 0x2f1a
    detach_renderer_4990(drivers.renderer);
    // 0x2f1f: EAX is still 0 from the branch at 0x2f16 and the empty
    // renderer detach at 0x2f1a.
    let before = sound.singleton_3a580;
    detach_c1e0(sound, 0, |sound, pointer| {
        assert_eq!(
            heap.word(pointer, 0xc1f0),
            SOUND_VTABLE,
            "Ngi32.dll RVA 0xc1f0: invalid sound vtable"
        );
        release_c920(
            dx7,
            &mut terrain_view.stack,
            heap,
            sound,
            pointer,
            delete_block,
        )
    });
    eprintln!(
        "ngi32_coverage sound_detach before={before:#010x} after={:#010x}",
        sound.singleton_3a580
    );
    // 0x2f24
    free_drivers_49d0(globals, drivers, heap, dx7);
    // In the capture both words are 0 (`==NGI DETACH 119f0`, `==NGI DETACH
    // 11750`); in the game the World3D stdCloseGame and iron3d 0x5f510
    // stand-ins have released sys.lib and the path object before.
    eprintln!(
        "ngi32_coverage detach res_files_3a66c=0x{:08x} res_path_3a668=0x{:08x}",
        res_files.head, res_files.path
    );
    // 0x2f29: the open resource libraries
    close_res_files_119f0(res_files, heap, dx7);
    // 0x2f2e: the resource path object
    release_res_path_11750(res_files, heap, dx7);
    // 0x2f36..0x2f45, 0x2f4c..0x2f5b: FreeLibrary of DDRAW and DSOUND
    // (.data 0x3a18c, 0x3a190), then the word is cleared.
    for module in [MODULES, MODULES + 1] {
        if data.dispatch[module] != 0 {
            dx7.free_module(data.dispatch[module]);
            data.dispatch[module] = 0;
        }
    }
    // 0x2f6c: operator delete 0x2a78a of [0x3a384], even when it is NULL;
    // 0x2f74 clears it.
    let block = data.deleted_block;
    dx7.operator_delete(block);
    if block != 0 {
        assert!(
            heap.blocks.remove(&block).is_some(),
            "Ngi32.dll RVA 0x2f6c: operator delete of {block:#x}, not a live block"
        );
    }
    data.deleted_block = 0;
    // 0x2f7e
    dx7.co_uninitialize();
    1
}

/// Caller stand-in for Ngi32.dll 0x4990 (ledger `none`). If the renderer
/// singleton .data 0x3a460 is set, it calls IDirectDraw7 vtable +0x28
/// (FlipToGDISurface by its slot) when .data 0x3a480 is set, then the
/// renderer's Release 0x7d80 until the singleton is 0. At the DllMain detach
/// after services 0x15a0 the singleton is 0 (`==NGI DETACH 4990`) and it
/// makes no call; the other branch is not ported (`CtorCom` has no
/// FlipToGDISurface) and is an explicit error.
fn detach_renderer_4990(renderer: u32) {
    assert_eq!(
        renderer, 0,
        "Ngi32.dll RVA 0x4990: the renderer {renderer:#x} is alive at DLL_PROCESS_DETACH; \
         FlipToGDISurface and the Release loop of 0x4990 are not ported"
    );
}
