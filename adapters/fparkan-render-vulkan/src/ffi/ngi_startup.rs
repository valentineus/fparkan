//! Caller stand-ins for the startup of the Ngi32.dll renderer: the code of
//! other modules (and of Ngi32's DllMain) that runs before and around
//! niCreate3DRender in the original. None of these functions is a port:
//! each one replays, in the original order and with the original arguments,
//! the calls its module makes into the ported Ngi32 functions, so that the
//! ported chain runs from the same state as in the game. Their own
//! computations are kept to what decides those calls.
//!
//! Listed deviations of the stand-ins:
//! - services 0x1340: MoveWindow, UpdateWindow and SetForegroundWindow are
//!   not made (winit places and shows the window);
//! - services 0x1040: the mode entries keep {w, h, bpp}; the three float
//!   fields the original computes are not read by the startup and are not
//!   kept;
//! - DllMain 0x2d70: the rsqrt table loop 0x2ec0 (.data 0x39df8) is left to
//!   its own task (the table exists only as a test constant);
//! - the FPU environment: `CtorCom` has no way to hand the MXCSR that
//!   IDirect3D7::CreateDevice leaves to the running niCreate3DRender, so the
//!   sticky flags 0x1dff0 adds afterwards are ORed into the runtime's value
//!   when niCreate3DRender returns. 0x1dff0 is the only MXCSR user after
//!   CreateDevice and runs with every exception masked, so the order of
//!   the two does not change any result.

use fparkan_platform::ngi32::init_dispatch;
use fparkan_x87::ngi32::construct::{
    read_registry_2b70, CtorData, FEATURES, FORCE_CPU, IMAGE_BASE, MODULES,
};
use fparkan_x87::ngi32::cpu::{cpu_features_15a90, Processor};
use fparkan_x87::ngi32::create::{
    create_3d_render_5660, release_7d80, renderer_mut, RENDERER_VTABLE,
};
use fparkan_x87::ngi32::driver::{
    get_3d_render_5640, get_d3d_driver_amount_4b60, get_d3d_driver_caps_5460,
    get_d3d_video_mode_list_4a80, get_max_texture_size_55e0, select_d3d_driver_5410, Drivers, Heap,
};
use fparkan_x87::ngi32::render::Globals;
use fparkan_x87::ngi32::texture::{add_ref, Texture};
use fparkan_x87::X87Stack;

use super::dx7::Dx7;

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
    /// The listed modes of at least 640x480: {w, h, bpp}.
    pub(super) modes: Vec<[u32; 3]>,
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
    pub(super) mode: [u32; 3],
    /// +4, the renderer niGet3DRender returned at 0x1565.
    pub(super) renderer: u32,
    /// The renderer's reference count right after that niGet3DRender, before
    /// the Release at 0x1579 (the value AddRef 0x10180 returned).
    pub(super) refs_after_get: u32,
}

/// The Ngi32.dll state after the startup.
pub(super) struct Started {
    pub(super) heap: Heap,
    pub(super) globals: Globals,
    pub(super) drivers: Drivers,
    pub(super) data: CtorData,
    pub(super) control_word: u16,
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
        mxcsr,
        display: Display::default(),
        world_renderer: 0,
    };
    dll_main_attach_2d70(&mut started.data, &mut started.drivers, dx7, cpu, observe);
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
fn get_3d_render(started: &mut Started) -> u32 {
    let Started { heap, drivers, .. } = started;
    get_3d_render_5640(drivers, |this| renderer_add_ref(heap, this))
}

/// Caller stand-in for services.dll 0x1040 (display +0x64), the driver
/// enumeration, RVAs 0x10b9..0x12c3 (services.md).
fn enumerate_drivers_1040(started: &mut Started, dx7: &mut Dx7, window: u32) {
    // 0x107d..0x10b6: the driver vector is cleared.
    started.display.drivers.clear();
    // 0x10b9..0x10dd
    loop {
        let renderer = get_3d_render(started);
        if renderer == 0 {
            break;
        }
        for _ in 0..2 {
            let Started {
                heap,
                globals,
                drivers,
                data,
                ..
            } = started;
            release_7d80(globals, drivers, data, heap, dx7, renderer);
        }
    }
    let Started {
        heap,
        globals,
        drivers,
        display,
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
        let mut x87 = X87Stack {
            status: 0,
            tags: 0xffff,
            st: [[0; 10]; 8],
        };
        let caps = get_d3d_driver_caps_5460(globals, drivers, heap, &mut x87, i);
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
fn mode_lookup_2120(modes: &[[u32; 3]], width: u32, height: u32, bpp: u32) -> u32 {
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
        None => (false, vec![[640, 480, 16]]),
    };
    // 0x1478 setWindowed(WINDOW_MODE != 0), forced to 0 without +0x4fd.
    started.display.windowed = settings.window_mode != 0 && allowed;
    let flags = if started.display.windowed { 0x10 } else { 0 };
    // 0x151c, 0x1531
    let index = mode_lookup_2120(&modes, settings.width, settings.height, settings.bpp);
    let mode = modes[index as usize];
    started.display.mode_index = index;
    started.display.mode = mode;
    // 0x1552
    started.world_renderer =
        new_screen_size_142a0(started, dx7, mode[0], mode[1], mode[2], flags, window);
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
            ..
        } = started;
        release_7d80(globals, drivers, data, heap, dx7, renderer);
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
    let existing = get_3d_render(started);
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
        ..
    } = started;
    let renderer = create_3d_render_5660(
        globals, drivers, data, heap, dx7, &mut mxcsr, width, height, bpp, flags, window,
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
