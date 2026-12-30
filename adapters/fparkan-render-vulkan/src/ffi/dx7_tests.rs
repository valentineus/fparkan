//! The Ngi32.dll startup on [`Dx7::captured`] against the windowed
//! 800x600x32 launch of the original on this machine, and on
//! [`Dx7::captured_fullscreen`] against the fullscreen 800x600x32 one
//! ([`super::dx7_launch`]). No GPU and no Win32 are used.
//!
//! `startup_replay_matches_capture` runs [`ngi_startup::startup`]: the
//! DllMain stand-in (0x15a90, the registry read 0x2b70, init_dispatch four
//! times), services 0x1040 (niGetD3DDriverAmount 0x4b60 with its callbacks
//! 0x4c70, 0x5040, 0x51d0, 0x5280, then 0x5410, 0x5460, 0x55e0, 0x4a80),
//! 0x4d10, 0x1340 with the mode lookup 0x2120, World3D 0x142a0
//! (niCreate3DRender 0x5660 with the constructor 0x5e10 and its helpers) and
//! services' niGet3DRender / Release 0x7d80, and compares the state with the
//! capture word for word.
//!
//! Independent evidence (computed by the port and the stand-ins from the
//! captured answers, checked against captured memory): the .data words
//! after each DllMain step (the feature word 0x03028000 that 0x15a90
//! computes from the CPUID / OS answers, the flags derived from it, every
//! init_dispatch word); the services results caps 0x00569400, maximum
//! texture size 0x4000 with out word 1, mode count 20 and the chosen mode
//! index 2 = 800x600x32 with the windowed flag; the driver record and its
//! mode nodes (DISPLAY8 dropped as a duplicate of the primary driver, so
//! only one record survives), the mode array; the object words that
//! `tests::ngi_create` in fparkan-x87 lists as evidence (RS cache, technique
//! pointers, +0x7c, VB table, projection ...); the texture-format table,
//! descriptors, record lists and filter rows; the order and values of the
//! 1124 state calls of 0x6940 / 0x6be0 including the 13 state blocks; the
//! 2 render-state and 37 texture-stage-state answers that the model gives
//! from states the constructor set itself; the reference count 2 that
//! AddRef 0x10180 returns inside services' niGet3DRender (`==SVC refcount`).
//! The fullscreen replay adds the cooperative level 0x813, SetDisplayMode
//! 800x600x32, the flip-chain description, GetAttachedSurface and the same
//! object, table and state comparisons.
//!
//! Fed by the profile, or circular (the comparison only proves where they
//! are stored): every heap address (records, nodes, mode array, the object
//! 0x03063f50, the _malloc block), every COM handle in the object and in
//! .data, the module handles and entry points, the window, GetClientRect,
//! the desktop metrics, the EndStateBlock handles 1..13, the 60 render-state
//! and 155 texture-stage-state answers of states read before any Set (the
//! device's initial values), the FPU word and MXCSR the runtime leaves after
//! CreateDevice; the ClipCursor rectangle, which is GetWindowRect's answer
//! (`WINDOW_RECT`) passed through; the registry words, 0 only because the
//! profile's RegOpenKeyExA fails (`REG_OPEN_KEY` = 2) and nothing is read;
//! the image base word .data 0x3a194, which the stand-in writes and the test
//! compares only after relocating the capture's. The reference count 1 after
//! services' Release equals the constructor's (`==CTOR_DONE` +4, dumped
//! before niGet3DRender); no dump was taken after the Release.
//!
//! `shutdown_releases_every_object` runs the startup, then
//! [`ngi_startup::shutdown`]: services 0x15a0, World3D stdNewScreenSize with
//! argument 6 = 0 (Release 0x7d80, the destructor 0x6580 with 0x9160 and
//! 0x2b50), World3D DllMain's ClipCursor(NULL) and Ngi32 DllMain's detach
//! (0x49d0, FreeLibrary, the delete of .data 0x3a384, CoUninitialize). The
//! calls, their handles, counts and HRESULTs, and the freed blocks equal the
//! capture's shutdown (`dx7_launch::SHUTDOWN_CALLS`) without the calls on
//! objects that the frames between the capture's startup and exit made
//! (`FRAME_MADE`: a texture in slot +0x68, a vertex buffer of the +0x748
//! table, the blocks +0x898 / +0x8a0); the .data words after the detach
//! equal the capture's, no COM object is alive and the heap is empty.
//! Independent evidence: the reference counts the model returns (IDirect3D7
//! 1 before IDirectDraw7 0, the fullscreen back buffer 1 before its primary),
//! the order of the frees and deletes, the 13 state-block handles; fed by the
//! profile: every handle and block address.

use std::collections::BTreeSet;
use std::panic::{catch_unwind, AssertUnwindSafe};

use fparkan_x87::ngi32::construct::{
    CtorCom, CtorData, ALIGNED_BLOCK, DISABLE_DSOUND, MATRIX_DIFFERS,
};
use fparkan_x87::ngi32::create::load_renderer;
use fparkan_x87::ngi32::driver::DriverCom;
use fparkan_x87::ngi32::mixer::MixerCom;
use fparkan_x87::ngi32::sound::lifetime::add_ref_c910;
use fparkan_x87::ngi32::sound::Sound;

use super::dx7::{CapturedCpu, Dx7};
use super::dx7_launch as launch;
use super::dx7_profile as profile;
use super::ngi_com::Ngi;
use super::ngi_startup::{self, AttachPoint, DisplaySettings};

/// The [CS] values of the capture's Iron_3D.ini: 800x600x32, WINDOW_MODE 1
/// (services `==SVC MoveWindow` w=806 = 800 + 2 frames, `==SVC windowed=01`),
/// CURRENT_D3DCARD 0 (`==IRON CURRENT_D3DCARD=0`).
const SETTINGS: DisplaySettings = DisplaySettings {
    width: 800,
    height: 600,
    bpp: 32,
    window_mode: 1,
    card: 0,
};

fn relocated(words: &[u32]) -> Vec<u32> {
    words.iter().map(|&w| launch::relocate(w)).collect()
}

fn panic_text(run: impl FnOnce()) -> String {
    let error = catch_unwind(AssertUnwindSafe(run)).expect_err("the call panics");
    error
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| error.downcast_ref::<&str>().map(|s| (*s).to_owned()))
        .unwrap_or_default()
}

#[test]
fn dll_main_attach_matches_capture() {
    let mut dx7 = Dx7::captured();
    let mut points = Vec::new();
    let mut observe = |point: AttachPoint, data: &CtorData| points.push((point, data.dispatch));
    let started = ngi_startup::startup_observed(
        &mut dx7,
        &mut CapturedCpu,
        &SETTINGS,
        profile::WINDOW,
        &mut observe,
    )
    .expect("startup");
    assert_eq!(points.len(), 10);
    // ==DATA_AFTER_CPU and ==CPU RESULT
    assert_eq!(points[0].0, AttachPoint::AfterCpu(launch::FEATURES));
    assert_eq!(points[0].1[..], relocated(&launch::DATA_AFTER_CPU)[..]);
    // ==AFTER_REGISTRY: .data 0x3a158..0x3a198
    assert_eq!(points[1].0, AttachPoint::AfterRegistry);
    let at = (0x3a158 - 0x3a058) / 4;
    assert_eq!(
        points[1].1[at..at + 16],
        relocated(&launch::AFTER_REGISTRY)[..]
    );
    for round in 0..4 {
        // ==DISPATCH_FLAGS n: 0x3a15c..0x3a16c before the call.
        let (point, words) = &points[2 + 2 * round];
        assert_eq!(*point, AttachPoint::Flags(round));
        let at = (0x3a15c - 0x3a058) / 4;
        assert_eq!(
            words[at..at + 5],
            launch::DISPATCH_FLAGS[round],
            "flags {round}"
        );
        // ==DISPATCH_DATA n
        let (point, words) = &points[3 + 2 * round];
        assert_eq!(*point, AttachPoint::Dispatch(round));
        for (k, (&port, &original)) in words.iter().zip(&launch::DISPATCH_DATA[round]).enumerate() {
            assert_eq!(
                port,
                launch::relocate(original),
                "round {round} .data {:#x}",
                0x3a058 + 4 * k
            );
        }
    }
    // ==DATA_AFTER_CPU 3a36c: the six entry points.
    assert_eq!(
        [
            started.data.direct_draw_create,
            started.drivers.create_ex,
            started.drivers.enumerate,
            started.drivers.enumerate_ex,
            started.data.direct_sound[0],
            started.data.direct_sound[1],
        ],
        launch::PROCS_AFTER_CPU[..6]
    );
    // init_dispatch put the SSE FastProc at 0x3a110.
    assert_eq!(started.data.dispatch[MATRIX_DIFFERS], 0x1001_dff0);
}

#[test]
fn startup_replay_matches_capture() {
    let mut dx7 = Dx7::captured();
    let started = ngi_startup::startup(&mut dx7, &mut CapturedCpu, &SETTINGS, profile::WINDOW)
        .expect("startup");
    let (heap, globals, drivers, data, display) = (
        &started.heap,
        &started.globals,
        &started.drivers,
        &started.data,
        &started.display,
    );

    // services 0x1040: one driver (DISPLAY8 was a duplicate).
    assert_eq!(display.drivers.len() as u32, launch::SERVICES[0]);
    let driver = &display.drivers[0];
    assert_eq!(
        [
            driver.select,
            driver.caps,
            driver.max_texture,
            driver.out,
            driver.mode_count,
            driver.mode_list
        ],
        launch::SERVICES[1..]
    );
    assert_eq!(driver.name, b"AMD Radeon Pro WX 3200 Series");
    assert_eq!(driver.modes.len(), 20);
    // 0x4d10 / 0x1340 / 0x2120
    assert_eq!(display.current, Some(0));
    assert_eq!(u32::from(display.windowed), launch::WINDOWED);
    assert_eq!(display.mode_index, launch::MODE_INDEX);
    assert_eq!(
        [display.mode[0], display.mode[1], display.mode[2], 0x10],
        launch::SCREEN
    );
    assert_eq!(
        display.mode,
        [800, 600, 32, 0x3faaaaab, 0x3fa00000, 0x3fa00001]
    );
    assert_eq!(display.mode, driver.modes[display.mode_index as usize]);

    // The heap: record, nodes, mode array, the object, the aligned block.
    let live: BTreeSet<u32> = heap.blocks.keys().copied().collect();
    let mut expected: BTreeSet<u32> = launch::NODES.iter().map(|&(at, _)| at).collect();
    expected.extend([
        launch::RECORD_AT,
        launch::MODE_ARRAY_AT,
        launch::THIS,
        profile::MALLOC,
    ]);
    assert_eq!(live, expected);
    let words =
        |at: u32, n: u32| -> Vec<u32> { (0..n).map(|k| heap.word(at + 4 * k, 0)).collect() };
    assert_eq!(words(launch::RECORD_AT, 0x147), launch::RECORD, "==REC 0");
    for &(at, node) in &launch::NODES {
        assert_eq!(words(at, 0x21), node, "==MODE 0 {at:#x}");
    }
    assert_eq!(words(launch::MODE_ARRAY_AT, 80), launch::MODE_ARRAY);

    // services' niGet3DRender at 0x1565: AddRef's count (==SVC refcount).
    assert_eq!(drivers.renderer, launch::THIS);
    assert_eq!(display.renderer, launch::THIS);
    assert_eq!(started.world_renderer, launch::THIS);
    assert_eq!(display.refs_after_get, launch::REFCOUNT_AFTER_GET);
    // ==CTOR_DONE; the count is back at the constructor's 1 after 0x1579's
    // Release.
    let object = load_renderer(heap, launch::THIS, 0);
    assert_eq!(object[1], 1);
    for (k, (&port, &original)) in object.iter().zip(&launch::CTOR_DONE).enumerate() {
        let offset = k * 4;
        let expected = if offset == 0 || (0x80..0xb8).contains(&offset) && original != 0 {
            launch::relocate(original)
        } else {
            original
        };
        assert_eq!(port, expected, "object word +{offset:#x}");
    }

    // .data tables.
    let formats: Vec<u32> = launch::FORMATS
        .iter()
        .enumerate()
        .map(|(k, &w)| {
            if matches!(k % 17, 7 | 8) {
                launch::relocate(w)
            } else {
                w
            }
        })
        .collect();
    assert_eq!(data.formats.concat(), formats, "==FORMATS");
    for (index, descriptor) in data.descriptors.iter().enumerate() {
        let mut captured: [u32; 11] = launch::DESCRIPTORS[index * 11..index * 11 + 11]
            .try_into()
            .unwrap();
        captured[2] = launch::relocate(captured[2]);
        assert_eq!(*descriptor, captured, "==DESCRIPTORS {index}");
    }
    assert_eq!(data.record_lists, launch::RECORD_LISTS, "==RECORD_LISTS");
    assert_eq!(
        data.filter_rows.concat(),
        launch::FILTER_ROWS,
        "==FILTER_ROWS"
    );
    for (k, (&port, &original)) in data.dispatch.iter().zip(&launch::DISPATCH_CTOR).enumerate() {
        assert_eq!(
            port,
            launch::relocate(original),
            "==DISPATCH .data {:#x}",
            0x3a058 + 4 * k
        );
    }
    assert_eq!(data.dispatch[ALIGNED_BLOCK], launch::ALIGNED);
    assert_eq!(heap.word(launch::ALIGNED - 4, 0), profile::MALLOC);
    assert!((0..0x200).all(|k| heap.word(launch::ALIGNED + 4 * k, 0) == 0));

    // ==GLOBALS 0x3a460..0x3a4a4
    let global = |rva: u32| launch::GLOBALS[((rva - 0x3a460) / 4) as usize];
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
    for rva in [0x3a46c, 0x3a48c, 0x3a490, 0x3a494, 0x3a4a0] {
        assert_eq!(global(rva), 0, "not modelled, 0 in the capture");
    }
    // ==SELECTED_INDEX 0, ==USEFIRSTCARD 1
    assert_eq!((drivers.selected, drivers.use_first_card), (0, 1));

    // State blocks 1..13.
    assert_eq!(
        dx7.state_blocks().keys().copied().collect::<Vec<_>>(),
        (1..=13).collect::<Vec<_>>()
    );
    // Every captured allocation, handle and outcome was asked for, in order;
    // both drivers' enumeration objects (DISPLAY8 included) are released.
    assert_eq!(dx7.answers_left(), 0);
    for driver in &profile::DRIVERS {
        let live: Vec<u32> = dx7.live_objects().iter().map(|&(h, _)| h).collect();
        assert!(!live.contains(&driver.draw) && !live.contains(&driver.d3d));
    }
    // ==CTOR_FPU
    assert_eq!((started.control_word, started.mxcsr), launch::CTOR_FPU);
    // World3D ClipCursor(GetWindowRect)
    assert_eq!(dx7.clip(), Some(profile::WINDOW_RECT));
}

#[test]
fn state_calls_match_capture() {
    let mut dx7 = Dx7::captured();
    ngi_startup::startup(&mut dx7, &mut CapturedCpu, &SETTINGS, profile::WINDOW).expect("startup");
    // The SetRenderState calls after the first GetRenderState are 0x6be0's.
    let first_get = dx7
        .state_log
        .iter()
        .position(|c| c[0] == 6)
        .expect("a GetRenderState");
    let log: Vec<[u32; 4]> = dx7
        .state_log
        .iter()
        .enumerate()
        .map(|(k, &c)| {
            if k > first_get && c[0] == 2 {
                [7, c[1], c[2], c[3]]
            } else {
                c
            }
        })
        .collect();
    for (k, (port, original)) in log.iter().zip(&launch::STATE_CALLS).enumerate() {
        assert_eq!(port, original, "state call {k}");
    }
    assert_eq!(log.len(), launch::STATE_CALLS.len());
    // Every initial value of the profile answered exactly one Get, of a
    // state never set before it.
    assert_eq!(
        dx7.initial_answers,
        profile::RENDER_STATE_INITIAL.len() + profile::STAGE_STATE_INITIAL.len()
    );
}

#[test]
fn unknown_render_state_is_an_explicit_error() {
    let mut dx7 = Dx7::captured();
    ngi_startup::startup(&mut dx7, &mut CapturedCpu, &SETTINGS, profile::WINDOW).expect("startup");
    let mut value = 0;
    let text = panic_text(|| {
        dx7.device_get_render_state(profile::DEVICE, 200, &mut value);
    });
    assert!(text.contains("RVA 0x6c6b"), "{text}");
}

#[test]
fn validate_beyond_capture_is_an_explicit_error() {
    let mut dx7 = Dx7::captured();
    ngi_startup::startup(&mut dx7, &mut CapturedCpu, &SETTINGS, profile::WINDOW).expect("startup");
    let mut passes = 0;
    let text = panic_text(|| {
        dx7.device_validate(profile::DEVICE, &mut passes);
    });
    assert!(text.contains("RVA 0x6a8f"), "{text}");
}

#[test]
fn released_handle_use_panics() {
    let mut dx7 = Dx7::captured();
    ngi_startup::startup(&mut dx7, &mut CapturedCpu, &SETTINGS, profile::WINDOW).expect("startup");
    // The enumeration released both drivers' IDirectDraw7 objects.
    let text = panic_text(|| {
        dx7.draw_release(profile::DRIVERS[0].draw);
    });
    assert!(text.contains("not a live object"), "{text}");
    // The constructor's objects are alive.
    let live: Vec<u32> = dx7.live_objects().iter().map(|&(h, _)| h).collect();
    for handle in [profile::DRAW, profile::D3D, profile::DEVICE]
        .into_iter()
        .chain(profile::SURFACES)
    {
        assert!(live.contains(&handle), "{handle:#x}");
    }
}

/// The [CS] values of the fullscreen capture's Iron_3D.ini: 800x600x32,
/// WINDOW_MODE 0 (`==SVC windowed=00`), CURRENT_D3DCARD 0.
const FULLSCREEN_SETTINGS: DisplaySettings = DisplaySettings {
    window_mode: 0,
    ..SETTINGS
};

#[test]
fn fullscreen_replay_matches_capture() {
    use launch::fullscreen as captured;
    use profile::fullscreen as answers;

    let mut dx7 = Dx7::captured_fullscreen();
    let started = ngi_startup::startup(
        &mut dx7,
        &mut CapturedCpu,
        &FULLSCREEN_SETTINGS,
        answers::WINDOW,
    )
    .expect("startup");
    let (heap, globals, drivers, data, display) = (
        &started.heap,
        &started.globals,
        &started.drivers,
        &started.data,
        &started.display,
    );

    // services 0x1040 / 0x1340
    assert_eq!(display.drivers.len() as u32, captured::SERVICES[0]);
    let driver = &display.drivers[0];
    assert_eq!(
        [
            driver.select,
            driver.caps,
            driver.max_texture,
            driver.out,
            driver.mode_count,
            driver.mode_list
        ],
        captured::SERVICES[1..]
    );
    assert_eq!(u32::from(display.windowed), captured::WINDOWED);
    assert_eq!(display.mode_index, captured::MODE_INDEX);
    assert_eq!(
        [display.mode[0], display.mode[1], display.mode[2], 0],
        captured::SCREEN
    );
    assert_eq!(
        display.mode,
        [800, 600, 32, 0x3faaaaab, 0x3fa00000, 0x3fa00001]
    );
    assert_eq!(display.mode, driver.modes[display.mode_index as usize]);

    // 0x6620 SetCooperativeLevel, 0x8c50 SetDisplayMode and the flip chain
    // (the model checks the CreateSurface description and the
    // GetAttachedSurface caps against the capture when they are made).
    assert_eq!(
        dx7.cooperative(),
        Some((answers::WINDOW, captured::COOPERATIVE_LEVEL))
    );
    let [width, height, bpp, _, _] = captured::DISPLAY_MODE;
    assert_eq!(dx7.display_mode(), Some([width, height, bpp]));
    let [primary, back, z] = answers::SURFACES;
    let (primary_desc, attached) = dx7.surface(primary).expect("the flip chain's primary");
    assert_eq!(primary_desc, profile::FLIP_CHAIN_REQUEST);
    assert_eq!(attached, Some(back));
    let (back_desc, _) = dx7.surface(back).expect("the flip chain's back buffer");
    assert_eq!(back_desc, profile::FLIP_BACK_DESC);
    let (z_desc, _) = dx7.surface(z).expect("the Z-buffer");
    assert_eq!(z_desc[2..4], back_desc[2..4]);

    // services' niGet3DRender, ==CTOR_DONE
    assert_eq!(drivers.renderer, captured::THIS);
    assert_eq!(display.renderer, captured::THIS);
    assert_eq!(started.world_renderer, captured::THIS);
    assert_eq!(display.refs_after_get, captured::REFCOUNT_AFTER_GET);
    let object = load_renderer(heap, captured::THIS, 0);
    assert_eq!(object[1], 1);
    for (k, (&port, &original)) in object.iter().zip(&captured::CTOR_DONE).enumerate() {
        let offset = k * 4;
        let expected = if offset == 0 || (0x80..0xb8).contains(&offset) && original != 0 {
            captured::relocate(original)
        } else {
            original
        };
        assert_eq!(port, expected, "object word +{offset:#x}");
    }

    // ==FORMATS
    let formats: Vec<u32> = captured::FORMATS
        .iter()
        .enumerate()
        .map(|(k, &w)| {
            if matches!(k % 17, 7 | 8) {
                captured::relocate(w)
            } else {
                w
            }
        })
        .collect();
    assert_eq!(data.formats.concat(), formats, "==FORMATS");

    // ==GLOBALS 0x3a460..0x3a4a4
    let global = |rva: u32| captured::GLOBALS[((rva - 0x3a460) / 4) as usize];
    assert_eq!(drivers.renderer, global(0x3a460));
    assert_eq!(globals.hresult, global(0x3a464));
    assert_eq!(drivers.hardware, global(0x3a474));
    assert_eq!(globals.driver_ptr, global(0x3a478));
    assert_eq!(drivers.count as u32, global(0x3a47c));
    assert_eq!(globals.draw, global(0x3a480));
    assert_eq!(globals.device, global(0x3a488));
    assert_eq!(drivers.modes, global(0x3a498));
    assert_eq!(globals.window, global(0x3a49c));

    // The state calls.
    let first_get = dx7
        .state_log
        .iter()
        .position(|c| c[0] == 6)
        .expect("a GetRenderState");
    let log: Vec<[u32; 4]> = dx7
        .state_log
        .iter()
        .enumerate()
        .map(|(k, &c)| {
            if k > first_get && c[0] == 2 {
                [7, c[1], c[2], c[3]]
            } else {
                c
            }
        })
        .collect();
    for (k, (port, original)) in log.iter().zip(captured::STATE_CALLS).enumerate() {
        assert_eq!(port, original, "state call {k}");
    }
    assert_eq!(log.len(), captured::STATE_CALLS.len());

    assert_eq!(dx7.answers_left(), 0);
    assert_eq!((started.control_word, started.mxcsr), captured::CTOR_FPU);
    assert_eq!(dx7.clip(), Some(answers::WINDOW_RECT));
}

/// What the renderer realizes in Vulkan after the windowed and fullscreen
/// startups: the back buffer GetSurfaceDesc gives Ngi32 (X8R8G8B8 at the
/// client or display-mode size) and the Z-buffer of the pixel format 0x9130
/// chose (24-bit Z, no stencil).
#[test]
fn realized_surfaces_follow_the_constructor() {
    use ash::vk;
    use fparkan_platform::DepthStencilSupport;

    use super::swapchain_resources::{surface_format, z_buffer_depth};

    let z24 = DepthStencilSupport {
        depth_bits: 24,
        stencil_bits: 0,
    };
    let mut dx7 = Dx7::captured();
    ngi_startup::startup(&mut dx7, &mut CapturedCpu, &SETTINGS, profile::WINDOW).expect("startup");
    let back = dx7.back_desc().expect("back buffer");
    assert_eq!((back[3], back[2]), (800, 600));
    assert_eq!(surface_format(&back), Some(vk::Format::B8G8R8A8_UNORM));
    assert_eq!(z_buffer_depth(&dx7.z_desc().expect("Z-buffer")), z24);
    assert_eq!(dx7.display_mode(), None);
    assert_eq!(
        dx7.viewport().map(|v| [v[0], v[1], v[2], v[3]]),
        Some([0, 0, 800, 600])
    );
    assert!(dx7.is_device(profile::DEVICE) && dx7.is_draw(profile::DRAW));
    assert_eq!(
        (dx7.primary(), dx7.back()),
        (Some(profile::SURFACES[0]), Some(profile::SURFACES[1]))
    );

    let mut dx7 = Dx7::captured_fullscreen();
    ngi_startup::startup(
        &mut dx7,
        &mut CapturedCpu,
        &FULLSCREEN_SETTINGS,
        profile::fullscreen::WINDOW,
    )
    .expect("startup");
    let back = dx7.back_desc().expect("back buffer");
    assert_eq!((back[3], back[2]), (800, 600));
    assert_eq!(surface_format(&back), Some(vk::Format::B8G8R8A8_UNORM));
    assert_eq!(z_buffer_depth(&dx7.z_desc().expect("Z-buffer")), z24);
    assert_eq!(dx7.display_mode(), Some([800, 600, 32]));
}

#[test]
fn shadow_world_device_transform_preserves_view_and_projection() {
    let (mut dx7, mut ngi) = started_textures();
    open_terrain_shade_for_test(&mut ngi, &mut dx7);
    let camera = [
        0xb33bbd2e, 0xbf800000, 0, 0x43fa2492, 0x3f800000, 0xb33bbd2e, 0, 0x443bf497, 0, 0,
        0x3f800000, 0x423d0506, 0, 0, 0, 0x3f800000,
    ];
    ngi.terrain_camera(&mut dx7, Some(&camera), 0x3f851eb8, [0, 0, 800, 600], None);
    let view = dx7.transform(2);
    let projection = dx7.transform(3);
    let viewport = dx7.viewport();
    assert!(view.is_some() && projection.is_some() && viewport.is_some());

    // GOG Ngi32.dll 0x8090, s7k1-world.txt D d 0 0 1.
    let world = [
        0xbdf69c4e, 0xbd090e0e, 0, 0, 0x3d090ed8, 0xbdf69dba, 0, 0, 0, 0, 0x3dfffec5, 0,
        0x43ef8fde, 0x4446fd04, 0x3fcfb9c3, 0x3f800000,
    ];
    let hr = CtorCom::device_set_transform(&mut dx7, profile::DEVICE, 1, &world);
    assert_eq!(hr, 0);
    assert_eq!(dx7.transform(1), Some(world));
    assert_eq!(dx7.transform(2), view);
    assert_eq!(dx7.transform(3), projection);
    assert_eq!(dx7.viewport(), viewport);
}

/// The profile answers for the adapter it was captured on only.
#[test]
fn live_profile_needs_the_captured_adapter() {
    let error = Dx7::live(0x0001_0203, (0x10de, 0x1c82), 1)
        .err()
        .expect("another adapter is an error");
    assert!(error.contains("vendor 0x1002 device 0x6981"), "{error}");
    assert!(Dx7::live(0x1_0000_0000, (0x1002, 0x6981), 1).is_err());
}

/// [`Dx7::live`] starts from [`Dx7::launch_answers`] of the Iron_3D.ini
/// WINDOW_MODE. A live fullscreen game is not run here (winit would change
/// the desktop mode); the same answers, without the live Win32 calls, carry
/// the fullscreen startup to the captured result, on the captured window
/// and on another one, and WINDOW_MODE 1 the windowed startup.
#[test]
fn live_answers_follow_the_window_mode() {
    use launch::fullscreen as captured;

    for window in [profile::fullscreen::WINDOW, 0x00ab_cdef] {
        let mut dx7 = Dx7::launch_answers(0, window);
        let started =
            ngi_startup::startup(&mut dx7, &mut CapturedCpu, &FULLSCREEN_SETTINGS, window)
                .expect("fullscreen startup");
        assert_eq!(started.world_renderer, captured::THIS);
        assert!(!started.display.windowed);
        assert_eq!(
            dx7.cooperative(),
            Some((window, captured::COOPERATIVE_LEVEL))
        );
        assert_eq!(dx7.display_mode(), Some([800, 600, 32]));
        let [primary, back, _] = profile::fullscreen::SURFACES;
        assert_eq!((dx7.primary(), dx7.back()), (Some(primary), Some(back)));
        assert_eq!(dx7.answers_left(), 0);
        assert_eq!((started.control_word, started.mxcsr), captured::CTOR_FPU);
        assert_eq!(dx7.clip(), Some(profile::fullscreen::WINDOW_RECT));
    }

    let mut dx7 = Dx7::launch_answers(1, profile::WINDOW);
    let started = ngi_startup::startup(&mut dx7, &mut CapturedCpu, &SETTINGS, profile::WINDOW)
        .expect("windowed startup");
    assert_eq!(started.world_renderer, launch::THIS);
    assert!(started.display.windowed);
    assert_eq!(dx7.display_mode(), None);
    assert_eq!(
        (dx7.primary(), dx7.back()),
        (Some(profile::SURFACES[0]), Some(profile::SURFACES[1]))
    );
    assert_eq!(dx7.answers_left(), 0);
}

/// The capture's shutdown for one launch (see the module).
struct Shutdown {
    calls: &'static [[u32; 4]],
    frame_made: &'static [usize],
    release: [u32; 3],
    globals: [u32; 17],
    data: [u32; 16],
    procs: [u32; 8],
    relocate: fn(u32) -> u32,
}

fn shut_down(mut dx7: Dx7, settings: &DisplaySettings, window: u32, captured: &Shutdown) -> Dx7 {
    let started =
        ngi_startup::startup(&mut dx7, &mut CapturedCpu, settings, window).expect("startup");
    let mut ngi = Ngi::from(started);
    let this = ngi.world_renderer;
    // ==W3D held_refcount
    assert_eq!(ngi.heap.word(this + 4, 0), captured.release[0]);
    let start = dx7.release_log.len();
    ngi_startup::shutdown(&mut ngi, &mut dx7);

    let expected: Vec<[u32; 4]> = captured
        .calls
        .iter()
        .enumerate()
        .filter(|(k, _)| !captured.frame_made.contains(k))
        .map(|(_, &call)| call)
        .collect();
    let log = &dx7.release_log[start..];
    for (k, (port, original)) in log.iter().zip(&expected).enumerate() {
        assert_eq!(port, original, "shutdown call {k}");
    }
    assert_eq!(log.len(), expected.len());
    // Release 0x7d80 deleted the renderer (count 0, ==NGI Release_ret) and
    // cleared the singleton.
    assert!(log.contains(&[2, this, 0, 0]));
    assert_eq!(ngi.drivers.renderer, captured.release[2]);
    assert_eq!(ngi.world_renderer, 0);
    assert!(dx7.live_objects().is_empty(), "{:x?}", dx7.live_objects());
    assert!(dx7.state_blocks().is_empty());
    assert!(ngi.heap.blocks.is_empty(), "{:x?}", ngi.heap.blocks.keys());
    assert_eq!(dx7.clip(), None);

    // .data 0x3a460..0x3a4a4 after the detach
    let global = |rva: u32| captured.globals[((rva - 0x3a460) / 4) as usize];
    let (globals, drivers) = (&ngi.globals, &ngi.drivers);
    assert_eq!(drivers.renderer, global(0x3a460));
    assert_eq!(globals.hresult, global(0x3a464));
    assert_eq!(drivers.software, global(0x3a470));
    assert_eq!(drivers.hardware, global(0x3a474));
    assert_eq!(globals.driver_ptr, global(0x3a478));
    assert_eq!(drivers.count as u32, global(0x3a47c));
    assert_eq!(globals.draw, global(0x3a480));
    assert_eq!(drivers.filter, global(0x3a484));
    assert_eq!(globals.device, global(0x3a488));
    assert_eq!(drivers.modes, global(0x3a498));
    assert_eq!(globals.window, global(0x3a49c));
    // .data 0x3a158..0x3a198: the modules cleared, the rest as attached.
    let at = (0x3a158 - 0x3a058) / 4;
    for (k, (&port, &original)) in ngi.data.dispatch[at..at + 16]
        .iter()
        .zip(&captured.data)
        .enumerate()
    {
        assert_eq!(
            port,
            (captured.relocate)(original),
            ".data {:#x}",
            0x3a158 + 4 * k
        );
    }
    // .data 0x3a36c..0x3a38c: the entry points stay, 0x3a384 cleared.
    let data = &ngi.data;
    assert_eq!(
        [
            data.direct_draw_create,
            ngi.drivers.create_ex,
            ngi.drivers.enumerate,
            ngi.drivers.enumerate_ex,
            data.direct_sound[0],
            data.direct_sound[1],
            data.deleted_block,
        ],
        captured.procs[..7]
    );
    dx7
}

/// The shutdown right after the windowed and the fullscreen startups: World3D
/// releases the renderer, the model and the heap are left empty (see the
/// module).
#[test]
fn shutdown_releases_every_object() {
    use launch::fullscreen as captured;

    let windowed = Shutdown {
        calls: &launch::SHUTDOWN_CALLS,
        frame_made: &launch::FRAME_MADE,
        release: launch::SHUTDOWN_RELEASE,
        globals: launch::DETACH_GLOBALS,
        data: launch::DETACH_DATA,
        procs: launch::DETACH_PROCS,
        relocate: launch::relocate,
    };
    let dx7 = shut_down(Dx7::captured(), &SETTINGS, profile::WINDOW, &windowed);
    // Windowed (+0x114 = 1, +0x11b = 0): no RestoreDisplayMode, and the
    // cooperative level of 0x6620 stays.
    assert_eq!(dx7.cooperative(), Some((profile::WINDOW, 0x808)));
    assert_eq!(dx7.display_mode(), None);

    let fullscreen = Shutdown {
        calls: &captured::SHUTDOWN_CALLS,
        frame_made: &captured::FRAME_MADE,
        release: captured::SHUTDOWN_RELEASE,
        globals: captured::DETACH_GLOBALS,
        data: captured::DETACH_DATA,
        procs: captured::DETACH_PROCS,
        relocate: captured::relocate,
    };
    let dx7 = shut_down(
        Dx7::captured_fullscreen(),
        &FULLSCREEN_SETTINGS,
        profile::fullscreen::WINDOW,
        &fullscreen,
    );
    // RestoreDisplayMode and SetCooperativeLevel(hwnd, DDSCL_NORMAL).
    assert_eq!(dx7.cooperative(), Some((profile::fullscreen::WINDOW, 8)));
    assert_eq!(dx7.display_mode(), None);
}

fn started_sound() -> (Dx7, Ngi) {
    let mut dx7 = Dx7::captured();
    let window = dx7.window();
    let started =
        ngi_startup::startup(&mut dx7, &mut CapturedCpu, &SETTINGS, window).expect("startup");
    let x87 = started.x87;
    let mut ngi = Ngi::from(started);
    ngi.terrain_view.stack = x87;
    (dx7, ngi)
}

#[test]
fn sound_startup_and_close_match_capture() {
    // services.dll 0x11900/0x11950. SGET, SCREATEX, SREADY, SREL, SDESTROYED
    // and SUNLOAD in s7m15-origin-20261224-065731/native.log.
    for disabled in [0, 1] {
        let (mut dx7, mut ngi) = started_sound();
        let window = dx7.window();
        let x87 = ngi.terrain_view.stack;
        assert_eq!(
            (ngi.control_word, x87.status, x87.tags),
            (0x007f, 0x0120, 0xffff),
            "sound startup x87 CW/SW/TW={:04x}/{:04x}/{:04x}",
            ngi.control_word,
            x87.status,
            x87.tags,
        );
        // Ngi32 at 0x8f36 leaves these register bytes for services 0x11900.
        // s7m17-origin-20261224-074817/native.log, N8F36 and SCREATEX.
        let registers = [
            [0; 10],
            [0; 10],
            [0; 10],
            [0; 10],
            [0; 10],
            [0x00, 0x38, 0x8e, 0xe3, 0x38, 0x8e, 0xe3, 0x98, 0x00, 0x40],
            [0x00, 0x00, 0x00, 0x00, 0x00, 0x2b, 0xc6, 0x95, 0xff, 0x3f],
            [0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0xf2, 0xf7, 0xfd, 0xbf],
        ];
        assert_eq!(x87.st, registers, "sound startup x87 ST={:02x?}", x87.st);
        assert_eq!(ngi.sound, Sound::default());
        ngi.data.dispatch[DISABLE_DSOUND] = disabled;
        let before = ngi.heap.clone();
        let objects_before = dx7.live_objects();
        let hr_before = ngi.globals.hresult;
        assert!(ngi.open_sound_11900(&mut dx7, window));
        let pointer = ngi.sound.singleton_3a580;
        assert_ne!(pointer, 0);
        let mut expected = [0xbaadf00d; 34];
        let mut expected_objects = objects_before.clone();
        let expected_sound = if disabled == 0 {
            expected[..4].copy_from_slice(&[0x100316b8, 0x032912a8, 0x03299908, 0x032998b0]);
            expected_objects.extend([(0x032912a8, 1), (0x032998b0, 1), (0x03299908, 1)]);
            expected_objects.sort_unstable();
            assert_eq!(ngi.globals.hresult, 0);
            Sound {
                mix_36e30: 1,
                buffers_36e34: 0,
                min_36e38: 100,
                max_36e3c: 200000,
                guid_3a4a0: [0; 4],
                singleton_3a580: pointer,
                selected_3a584: 0,
                memory_3a588: 0,
                flags_3a58c: 0x10032,
                mode_3a590: 0,
            }
        } else {
            expected[..4].copy_from_slice(&[0x100316b8, 0, 0, 0]);
            assert_eq!(ngi.globals.hresult, hr_before);
            Sound {
                singleton_3a580: pointer,
                ..Sound::default()
            }
        };
        expected[20..].copy_from_slice(&[
            1, 0x3f800000, 0, 0, 0, window, 0x3f800000, 0, 0, 0, 0, 0, 0x3e4ccccd, 0x3e4ccccd,
        ]);
        assert_eq!(ngi.sound, expected_sound);
        assert_eq!(ngi.heap.blocks[&pointer], expected);
        assert_eq!(ngi.heap.blocks.len(), before.blocks.len() + 1);
        assert_eq!(dx7.live_objects(), expected_objects);
        assert_eq!(
            (ngi.terrain_view.stack.status, ngi.terrain_view.stack.tags),
            (0x0120, 0xffff)
        );
        for device in 0..3 {
            for control in [4, 6] {
                let mut raw = 0;
                assert_eq!(
                    dx7.mixer_get_control_details_a(device, &[0x18, control, 1, 0, 4], 0, &mut raw),
                    0
                );
                assert_eq!(raw, 0x3333);
            }
        }

        let open_heap = ngi.heap.clone();
        let open_stack = ngi.terrain_view.stack;
        let log_start = dx7.release_log.len();
        let answers_left = dx7.answers_left();
        assert!(ngi.open_sound_11900(&mut dx7, window));
        assert_eq!(ngi.sound, expected_sound);
        assert_eq!(ngi.heap, open_heap);
        assert_eq!(dx7.live_objects(), expected_objects);
        assert_eq!(dx7.answers_left(), answers_left);
        assert_eq!(dx7.release_log.len(), log_start);
        assert_eq!(ngi.terrain_view.stack, open_stack);

        ngi.close_sound_11950(&mut dx7);
        assert_eq!(
            ngi.sound,
            Sound {
                singleton_3a580: 0,
                ..expected_sound
            }
        );
        assert_eq!(ngi.heap, before);
        assert_eq!(dx7.live_objects(), objects_before);
        assert_eq!(
            (ngi.terrain_view.stack.status, ngi.terrain_view.stack.tags),
            (0x0120, 0xffff)
        );
        assert_eq!(&dx7.release_log[log_start..], &[[2, pointer, 0, 0]]);
        let closed_stack = ngi.terrain_view.stack;
        ngi.close_sound_11950(&mut dx7);
        assert_eq!(ngi.sound.singleton_3a580, 0);
        assert_eq!(ngi.heap, before);
        assert_eq!(dx7.live_objects(), objects_before);
        assert_eq!(ngi.terrain_view.stack, closed_stack);
        assert_eq!(&dx7.release_log[log_start..], &[[2, pointer, 0, 0]]);
    }
}

fn mixer_cd_wave(dx7: &mut Dx7, device: u32) -> [u32; 2] {
    [4, 6].map(|control| {
        let mut raw = 0;
        assert_eq!(
            dx7.mixer_get_control_details_a(device, &[0x18, control, 1, 0, 4], 0, &mut raw),
            0,
        );
        raw
    })
}

#[test]
fn sound_volume_without_singleton_matches_capture() {
    // s7m18-volume.log, vector 1345: iron3d 0x5bd27 returns with no calls.
    let (mut dx7, mut ngi) = started_sound();
    assert_eq!(ngi.sound.singleton_3a580, 0);
    let heap = ngi.heap.clone();
    let globals = ngi.globals.clone();
    let sound = ngi.sound;
    let x87 = ngi.terrain_view.stack;
    let live_objects = dx7.live_objects();
    let release_log = dx7.release_log.clone();
    assert_eq!(
        ngi.volume_5bd27(
            &mut dx7,
            |_| panic!("unexpected volume presence check"),
            |_| panic!("unexpected volume read"),
        ),
        0,
    );
    assert_eq!(ngi.heap, heap);
    assert_eq!(ngi.globals, globals);
    assert_eq!(ngi.sound, sound);
    assert_eq!(ngi.terrain_view.stack, x87);
    assert_eq!(dx7.live_objects(), live_objects);
    assert_eq!(dx7.release_log, release_log);
    for device in 0..3 {
        assert_eq!(mixer_cd_wave(&mut dx7, device), [0x3333; 2]);
    }
}

#[test]
fn sound_volume_and_caps_match_capture() {
    // s7m18-volume.log, vectors 0, 78, 150 and 6, with the Dx7 profile's
    // initial CD and Wave controls both 0x3333.
    for (sfx, cd, expected, status) in [
        (None, None, [0x0ccd, 0x3333], 0x0320),
        (Some(20), Some(20), [0x3333, 0x3333], 0x0320),
        (Some(10), None, [0x3333, 0x1999], 0x0120),
        (None, Some(10), [0x1999, 0x3333], 0x0120),
    ] {
        let (mut dx7, mut ngi) = started_sound();
        let window = dx7.window();
        let objects_before = dx7.live_objects();
        assert!(ngi.open_sound_11900(&mut dx7, window));
        let pointer = ngi.sound.singleton_3a580;
        let sound = ngi.sound;
        let lookup = |key: &str| match key {
            "SFX_VOLUME" => sfx,
            "CD_VOLUME" => cd,
            _ => panic!("unexpected volume key {key}"),
        };
        assert_eq!(
            ngi.volume_5bd27(
                &mut dx7,
                |key| lookup(key).is_some(),
                |key| lookup(key).expect("present volume"),
            ),
            1,
        );
        assert_eq!(ngi.heap.blocks[&pointer][0x50 / 4], 1);
        assert_eq!(
            ngi.heap.blocks[&pointer][0x80 / 4..=0x84 / 4],
            [0x3e4ccccd; 2]
        );
        assert_eq!(ngi.sound, sound);
        assert_eq!(
            (ngi.terrain_view.stack.status, ngi.terrain_view.stack.tags),
            (status, 0xffff),
            "SFX={sfx:?}, CD={cd:?}"
        );
        for device in 0..3 {
            assert_eq!(
                mixer_cd_wave(&mut dx7, device),
                expected,
                "device {device}, SFX={sfx:?}, CD={cd:?}"
            );
        }

        // World3D.dll @0x14c1c passes null output pointers to niGet3DSoundCaps.
        ngi.globals.hresult = 0x11223344;
        let globals = ngi.globals.clone();
        let x87 = ngi.terrain_view.stack;
        let objects = dx7.live_objects();
        assert_eq!(ngi.sound_caps_c390(&mut dx7), 0x10032);
        assert_eq!(ngi.globals, globals);
        assert_eq!(ngi.sound, sound);
        assert_eq!(ngi.terrain_view.stack, x87);
        assert_eq!(dx7.live_objects(), objects);
        ngi.close_sound_11950(&mut dx7);
        assert_eq!(ngi.sound.singleton_3a580, 0);
        assert!(!ngi.heap.blocks.contains_key(&pointer));
        assert_eq!(dx7.live_objects(), objects_before);
        for device in 0..3 {
            assert_eq!(mixer_cd_wave(&mut dx7, device), [0x3333; 2]);
        }
    }
}

#[test]
fn world_sound_reuses_the_services_sound() {
    // s7m20-world.log W 0/4 0 10000 1 and the World3D startup capture.
    for disabled in [0, 1] {
        let (mut dx7, mut ngi) = started_sound();
        let window = dx7.window();
        ngi.window_795168 = window;
        ngi.data.dispatch[DISABLE_DSOUND] = disabled;
        let initial_heap = ngi.heap.clone();
        let initial_objects = dx7.live_objects();
        assert!(ngi.open_sound_11900(&mut dx7, window));
        let pointer = ngi.sound.singleton_3a580;
        assert_eq!(ngi.world_sound_795184, 0);
        assert_eq!(ngi.heap.word(pointer + 0x50, 0xc914), 1);
        let before = ngi.heap.clone();
        let sound = ngi.sound;
        let objects = dx7.live_objects();
        let x87 = ngi.terrain_view.stack;
        let calls = dx7.release_log.len();
        ngi.globals.hresult = 0x32143210;
        let mut globals = ngi.globals.clone();
        if disabled == 0 {
            globals.hresult = 0;
        }

        assert_eq!(
            ngi.init_world_sound_13f39(&mut dx7, [0; 4], 0x10000),
            [0x10000, 0]
        );
        assert_eq!(ngi.world_sound_795184, pointer);
        assert_eq!(ngi.sound, sound);
        let mut expected = before.clone();
        expected.set_word(pointer + 0x50, 2, 0xc918);
        assert_eq!(ngi.heap, expected);
        assert_eq!(dx7.live_objects(), objects);
        assert_eq!(ngi.terrain_view.stack, x87);
        assert_eq!(ngi.globals, globals);
        assert_eq!(dx7.release_log.len(), calls);

        assert_eq!(ngi.close_world_sound_144c1(&mut dx7, 0x13579ace), 1);
        assert_eq!(ngi.world_sound_795184, 0);
        assert_eq!(ngi.sound, sound);
        assert_eq!(ngi.heap, before);
        assert_eq!(dx7.live_objects(), objects);
        assert_eq!(ngi.terrain_view.stack, x87);
        assert_eq!(ngi.globals, globals);
        assert_eq!(dx7.release_log.len(), calls);

        assert_eq!(
            ngi.close_world_sound_144c1(&mut dx7, 0x13579ace),
            0x13579ace
        );
        assert_eq!(ngi.world_sound_795184, 0);
        assert_eq!(ngi.sound, sound);
        assert_eq!(ngi.heap, before);
        assert_eq!(dx7.live_objects(), objects);
        assert_eq!(ngi.terrain_view.stack, x87);
        assert_eq!(ngi.globals, globals);
        assert_eq!(dx7.release_log.len(), calls);

        ngi.close_sound_11950(&mut dx7);
        assert_eq!(ngi.sound.singleton_3a580, 0);
        assert_eq!(ngi.heap, initial_heap);
        assert_eq!(dx7.live_objects(), initial_objects);
        assert_eq!(&dx7.release_log[calls..], [[2, pointer, 0, 0]]);
    }
}

#[test]
fn world_sound_creates_a_sound_when_services_has_none() {
    // s7m20-world.log W 1/5 0 10000 1 and s7m20-profile.log D.
    for disabled in [0, 1] {
        let (mut dx7, mut ngi) = started_sound();
        ngi.window_795168 = dx7.window();
        ngi.data.dispatch[DISABLE_DSOUND] = disabled;
        assert_eq!(ngi.world_sound_795184, 0);
        assert_eq!(ngi.sound.singleton_3a580, 0);
        let before = ngi.heap.clone();
        let objects = dx7.live_objects();
        let calls = dx7.release_log.len();
        ngi.globals.hresult = 0x32143210;
        let mut globals = ngi.globals.clone();

        assert_eq!(
            ngi.init_world_sound_13f39(&mut dx7, [0; 4], 0x10000),
            [0x10000, 0]
        );
        let pointer = ngi.world_sound_795184;
        assert_ne!(pointer, 0);
        assert_eq!(ngi.sound.singleton_3a580, pointer);
        let mut expected_objects = objects.clone();
        let interfaces = if disabled == 0 {
            globals.hresult = 0;
            expected_objects.extend([(0x032912a8, 1), (0x03299908, 1)]);
            expected_objects.sort_unstable();
            [0x032912a8, 0x03299908, 0]
        } else {
            [0; 3]
        };
        let mut words = [0xbaadf00d; 34];
        words[0] = 0x100316b8;
        words[1..4].copy_from_slice(&interfaces);
        words[20..].copy_from_slice(&[
            1,
            0x3f800000,
            0,
            0,
            0,
            ngi.window_795168,
            0x3f800000,
            0,
            0,
            0,
            0,
            1,
            0x3e4ccccd,
            0x3e4ccccd,
        ]);
        let mut expected = before.clone();
        assert!(expected.blocks.insert(pointer, words.to_vec()).is_none());
        assert_eq!(ngi.heap, expected);
        assert_eq!(dx7.live_objects(), expected_objects);
        assert_eq!(ngi.globals, globals);
        assert_eq!(
            (ngi.terrain_view.stack.status, ngi.terrain_view.stack.tags),
            (0x0120, 0xffff)
        );
        assert_eq!(dx7.release_log.len(), calls);

        assert_eq!(ngi.close_world_sound_144c1(&mut dx7, 0x13579ace), 0);
        assert_eq!(ngi.world_sound_795184, 0);
        assert_eq!(ngi.sound.singleton_3a580, 0);
        assert_eq!(ngi.heap, before);
        assert_eq!(dx7.live_objects(), objects);
        assert_eq!(ngi.globals, globals);
        assert_eq!(
            (ngi.terrain_view.stack.status, ngi.terrain_view.stack.tags),
            (0x0120, 0xffff)
        );
        assert_eq!(&dx7.release_log[calls..], [[2, pointer, 0, 0]]);
    }
}

#[test]
fn world_sound_allocation_failure_faults_at_13f7e() {
    // s7m20-world.log W 6 0 10000 1, null sound and DisableDSound.
    let (mut dx7, mut ngi) = started_sound();
    ngi.window_795168 = dx7.window();
    ngi.data.dispatch[DISABLE_DSOUND] = 1;
    ngi.globals.hresult = 0x32143210;
    let heap = ngi.heap.clone();
    let objects = dx7.live_objects();
    let globals = ngi.globals.clone();
    let sound = ngi.sound;
    let x87 = ngi.terrain_view.stack;
    let calls = dx7.release_log.len();
    dx7.queue_news([0]);
    let error = panic_text(|| {
        ngi.init_world_sound_13f39(&mut dx7, [0; 4], 0x10000);
    });
    assert!(error.contains("World3D.dll RVA 0x13f7e"), "{error}");
    assert_eq!(ngi.world_sound_795184, 0);
    assert_eq!(ngi.sound, sound);
    assert_eq!(ngi.heap, heap);
    assert_eq!(dx7.live_objects(), objects);
    assert_eq!(ngi.globals, globals);
    assert_eq!(ngi.terrain_view.stack, x87);
    assert_eq!(dx7.release_log.len(), calls);
    assert_eq!(dx7.answers_left(), 0);
}

#[test]
fn shutdown_detaches_sound_with_an_extra_reference() {
    let (mut dx7, mut ngi) = started_sound();
    let window = dx7.window();
    assert!(ngi.open_sound_11900(&mut dx7, window));
    let pointer = ngi.sound.singleton_3a580;
    assert_eq!(add_ref_c910(&mut ngi.heap, pointer), 2);
    let log_start = dx7.release_log.len();
    ngi_startup::shutdown(&mut ngi, &mut dx7);
    assert_eq!(ngi.sound.singleton_3a580, 0);
    assert!(ngi.heap.blocks.is_empty());
    assert!(dx7.live_objects().is_empty());

    let log = &dx7.release_log[log_start..];
    let mut deletes = log
        .iter()
        .enumerate()
        .filter(|(_, row)| **row == [2, pointer, 0, 0]);
    let (deleted, _) = deletes.next().expect("sound deleted during detach");
    assert_eq!(deletes.next(), None);
    assert!(log[..deleted].contains(&[13, 0, 0, 0])); // World3D DllMain ClipCursor(NULL).
    assert!(log[deleted + 1..].contains(&[14, profile::MODULES[1], 0, 0])); // DSOUND FreeLibrary.
}

/// The game files of the resource-library tests, by name.
struct TestFiles(std::collections::BTreeMap<&'static [u8], std::sync::Arc<[u8]>>);

impl super::NgiFiles for TestFiles {
    fn read(&self, name: &[u8]) -> Option<std::sync::Arc<[u8]>> {
        self.0.get(name).cloned()
    }

    fn attributes(&self, name: &[u8]) -> Option<u32> {
        // FILE_ATTRIBUTE_ARCHIVE
        self.0.contains_key(name).then_some(0x20)
    }
}

/// An NRes file with one entry "pal.pal" of `payload` at offset 0x10.
fn palette_library(payload: &[u8]) -> Vec<u8> {
    let mut file = b"NRes".to_vec();
    file.extend([0; 12]);
    file.extend(payload);
    let mut row = [0_u8; 64];
    row[0..4].copy_from_slice(&0x6c61_7050_u32.to_le_bytes());
    row[0xc..0x10].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    row[0x14..0x1b].copy_from_slice(b"pal.pal");
    row[0x38..0x3c].copy_from_slice(&0x10_u32.to_le_bytes());
    file.extend(row);
    let total = file.len() as u32;
    file[4..8].copy_from_slice(&0x100_u32.to_le_bytes());
    file[8..12].copy_from_slice(&1_u32.to_le_bytes());
    file[12..16].copy_from_slice(&total.to_le_bytes());
    file
}

/// The system palette of World3D 0x134d0 on the started renderer:
/// niOpenResFile 0x11a70 opens "sys.lib" from the installed files through
/// Dx7's CreateFileA, ReadFile, CreateFileMappingA and MapViewOfFile (views
/// follow each other at the 64 KiB granularity from 0x40000000), slot +0x0c
/// finds "pal.pal", slot +0x18 gives its data in the view, and slot +0x3c
/// (0x7f50 with flag 0x400000) builds the palette object 0x113a0 from the
/// 256 BGRX dwords, puts it at the head of .data 0x3a490 and makes no outside
/// call but operator new.
#[test]
fn system_palette_from_a_resource_library() {
    use fparkan_x87::ngi32::palette::{PALETTE_BYTES, PALETTE_VTABLE};
    use fparkan_x87::ngi32::resfile::{
        data_11f80, find_11e60, open_res_file_11a70, ResFileCom, LIBRARY_VTABLE,
    };
    use std::sync::Arc;

    let mut dx7 = Dx7::captured();
    let started = ngi_startup::startup(&mut dx7, &mut CapturedCpu, &SETTINGS, profile::WINDOW)
        .expect("startup");
    let mut ngi = Ngi::from(started);
    assert_eq!(ngi.lists.palettes, 0);
    let mut payload = Vec::new();
    for i in 0..0x100_u32 {
        payload.extend([i as u8, !(i as u8), (i * 5) as u8, 0xa5]);
    }
    let files: Arc<[u8]> = Arc::from(palette_library(&payload));
    dx7.set_files(Arc::new(TestFiles(
        [
            (&b"sys.lib"[..], Arc::clone(&files)),
            (&b"big.lib"[..], Arc::from(vec![1; 0x1_0001])),
            (&b"one.lib"[..], Arc::from(vec![2; 1])),
            (&b"empty.lib"[..], Arc::from(Vec::new())),
        ]
        .into_iter()
        .collect(),
    )));
    // iron3d .data 0x10103918 "sys.lib", 0x10103920 "pal.pal".
    ngi.heap
        .map_module(0x1010_3918, Arc::from(&b"sys.lib\0pal.pal\0"[..]));
    let library = open_res_file_11a70(&mut ngi.res_files, &mut ngi.heap, &mut dx7, 0x1010_3918);
    assert_ne!(library, 0);
    assert_eq!(ngi.res_files.head, library);
    assert_eq!(ngi.heap.word(library, 0), LIBRARY_VTABLE);
    assert_eq!(ngi.heap.word(library + 8, 0), 0x4000_0000);
    let index = find_11e60(&mut ngi.documents, &ngi.heap, library, 0x1010_3920);
    assert_eq!(index, 0);
    let src = data_11f80(&mut ngi.documents, &ngi.heap, library, index, 1);
    assert_eq!(src, 0x4000_0010);
    // The next views, and the mapping of an empty file (NULL).
    for (name, view) in [(&b"big.lib"[..], 0x4001_0000), (b"one.lib", 0x4003_0000)] {
        let file = dx7.files_create_file_a(name, (0x8000_0000, 1, 0, 3, 0x1000_0000, 0));
        let mapping = dx7.create_file_mapping_a(file, 0, 2, 0, 0, 0);
        assert_eq!(
            dx7.map_view_of_file(&mut ngi.heap, mapping, 4, 0, 0, 0),
            view
        );
        assert_eq!(dx7.files_close_handle(mapping), 1);
        assert_eq!(dx7.files_close_handle(file), 1);
    }
    let file = dx7.files_create_file_a(b"empty.lib", (0x8000_0000, 1, 0, 3, 0x1000_0000, 0));
    assert_eq!(dx7.create_file_mapping_a(file, 0, 2, 0, 0, 0), 0);
    assert_eq!(dx7.files_close_handle(file), 1);
    assert_eq!(
        dx7.files_create_file_a(b"none.lib", (0x8000_0000, 1, 0, 3, 0x1000_0000, 0)),
        u32::MAX
    );
    assert_eq!(dx7.get_last_error(), 2);
    assert_eq!(dx7.get_file_attributes_a(b"sys.lib"), 0x20);
    assert_eq!(dx7.get_file_attributes_a(b"none.lib"), u32::MAX);
    let view = 0x4000_0000;

    let calls = dx7.release_log.len();
    let blocks = ngi.heap.blocks.len();
    let first = ngi.create_palette_3c(&mut dx7, ngi.world_renderer, view + 0x10, 0x40_0000);
    assert_ne!(first, 0);
    assert_eq!(ngi.heap.blocks[&first].len(), PALETTE_BYTES as usize / 4);
    assert_eq!(ngi.lists.palettes, first);
    assert_eq!(ngi.heap.word(first, 0), PALETTE_VTABLE);
    for i in 0..0x100_u32 {
        let entry = ngi.heap.word(first + 4 + 4 * i, 0).to_le_bytes();
        assert_eq!(entry, [(i * 5) as u8, !(i as u8), i as u8, 0]);
    }
    assert_eq!(ngi.heap.word(first + 0x404, 0), ngi.world_renderer);
    assert_eq!(ngi.heap.word(first + 0x408, 0), 1);
    assert_eq!(ngi.heap.word(first + 0x40c, 0), 0);
    // A second palette goes to the head of the list.
    let second = ngi.create_palette_3c(&mut dx7, ngi.world_renderer, view + 0x10, 0x40_0000);
    assert_eq!(ngi.lists.palettes, second);
    assert_eq!(ngi.heap.word(second + 0x40c, 0), first);
    assert_eq!(ngi.heap.blocks.len(), blocks + 2);
    assert_eq!(dx7.release_log.len(), calls);
    // Without 0x400000 `src` is an rsLoad handle: not on the heap yet.
    assert_eq!(
        panic_text(|| {
            ngi.create_palette_3c(&mut dx7, ngi.world_renderer, view + 0x10, 0);
        }),
        "Ngi32.dll RVA 0x7f6c: rsLoad on a library handle is not ported"
    );
}

/// The started renderer on [`Dx7::captured`], for the texture-surface tests.
pub(in crate::ffi) fn started_textures() -> (Dx7, Ngi) {
    let mut dx7 = Dx7::captured();
    dx7.set_clock(std::sync::Arc::new(|| 0x138e_b591));
    let started = ngi_startup::startup(&mut dx7, &mut CapturedCpu, &SETTINGS, profile::WINDOW)
        .expect("startup");
    let mut ngi = Ngi::from(started);
    ngi.terrain_view.prepare_camera_pairs_for_test();
    (dx7, ngi)
}

pub(in crate::ffi) fn shade_test_parts<'a>(
    ctx: &'a mut (&mut Ngi, &mut Dx7),
) -> (&'a mut Ngi, &'a mut Dx7) {
    (&mut *ctx.0, &mut *ctx.1)
}

pub(in crate::ffi) fn prepare_shade_fixture(ngi: &mut Ngi, dx7: &mut Dx7) {
    if ngi.terrain_buffers.shader.module_719f0 == 0 {
        ngi.attach_terrain_e820(dx7);
    }
    if ngi.components.count_795284 == 0 {
        let mut settings = [0; 36];
        settings[1] = 1;
        settings[2] = 1;
        ngi.load_components_13f9c(settings, |_| {
            Some(std::sync::Arc::from(&b"6 terrain.dll CreateShader"[..]))
        })
        .unwrap();
    }
    if ngi.terrain_buffers.shader.created_7206c == 0 {
        ngi.load_shader_14980(dx7, &mut None);
    }
}

pub(in crate::ffi) fn open_terrain_shade_for_test(ngi: &mut Ngi, dx7: &mut Dx7) -> u32 {
    let cached = ngi.terrain_buffers.shade_flag_72048 != 0;
    let shade = construct_terrain_shade_for_test(ngi, dx7);
    if !cached && shade != 0 {
        for pair in
            std::iter::once(&mut ngi.terrain_view.main).chain(&mut ngi.terrain_view.instruments)
        {
            pair.owner[0x184 / 4] = ngi.world_renderer;
        }
        for index in 0..3 {
            ngi.notify_camera_pair_4fb60(index, 1);
        }
    }
    shade
}

pub(in crate::ffi) fn construct_terrain_shade_for_test(ngi: &mut Ngi, dx7: &mut Dx7) -> u32 {
    use super::terrain_buffers::shade::{construct_shade_278e0, get_shade_27720};
    if ngi.components.count_795284 == 0 {
        prepare_shade_fixture(ngi, dx7);
    }
    let temp2 = (ngi.terrain_buffers.shader.created_7206c != 0).then_some(0xbaadf00d);
    let refs = ngi.heap.word(ngi.world_renderer + 4, 0);
    get_shade_27720(&mut (ngi, dx7), shade_test_parts, |ctx, this, outer| {
        construct_shade_278e0(
            ctx,
            shade_test_parts,
            this,
            outer,
            temp2,
            || {},
            |ctx, _| {
                let (ngi, _) = shade_test_parts(ctx);
                assert_eq!(ngi.heap.word(ngi.world_renderer + 4, 0), refs + 1);
                Ok(())
            },
            |_| Ok(()),
        )
    })
    .unwrap()
}

pub(in crate::ffi) fn release_terrain_shade_for_test(ngi: &mut Ngi, dx7: &mut Dx7, shade: u32) {
    use super::terrain_buffers::shade::{destroy_shade_28370, release_shade_28860};
    assert_eq!(
        release_shade_28860(&mut (ngi, dx7), shade_test_parts, shade, |ctx, this| {
            destroy_shade_28370(ctx, shade_test_parts, this, |_| Ok(()))
        })
        .unwrap(),
        0
    );
}

fn close_terrain_shade_for_test(ngi: &mut Ngi, dx7: &mut Dx7) {
    if ngi.terrain_buffers.shade_flag_72048 != 0 {
        let shade = ngi.terrain_buffers.shade_71f78;
        release_terrain_shade_for_test(ngi, dx7, shade);
    }
}

mod terrain_view;

// s7j5-owners.txt: per-owner indices in allocation order, including the
// original type-0 destructors' operator delete(NULL) calls.
pub(in crate::ffi) fn terrain_layer_delete_calls(blocks: &[u32]) -> Vec<[u32; 4]> {
    assert_eq!(blocks.len(), 33);
    [
        0, 3, 0, 4, 0, 5, 0, 6, 2, 9, 8, 11, 10, 13, 12, 15, 14, 17, 16, 19, 18, 21, 20, 23, 22,
        25, 24, 0, 26, 28, 27, 0, 29, 31, 30, 33, 32, 7,
    ]
    .into_iter()
    .map(|i| [2, if i == 0 { 0 } else { blocks[i - 1] }, 0, 0])
    .collect()
}

// CShade allocates six light lists before either primitive owner.
pub(in crate::ffi) fn shade_light_deletes(ngi: &Ngi, shade: u32, blocks: &[u32]) -> [[u32; 4]; 6] {
    let arrays = [0x18b0, 0x18bc, 0x18c8, 0x18d4, 0x18e0, 0x18ec].map(|offset| {
        let address = ngi.heap.word(shade + offset, 0);
        assert_eq!(ngi.heap.word(shade + offset + 4, 0), 0);
        assert_eq!(ngi.heap.word(shade + offset + 8, 0), 100);
        assert_eq!(ngi.heap.blocks[&address].len(), 100);
        address
    });
    assert_eq!(&blocks[..6], &arrays);
    std::array::from_fn(|i| [2, arrays[5 - i], 0, 0])
}

// The atlas precedes the primitive owners and survives until CShade releases it.
pub(in crate::ffi) fn shade_atlas_blocks(ngi: &Ngi, shade: u32) -> [u32; 4] {
    let wrapper = ngi.heap.word(shade + 0xd28, 0);
    assert_ne!(wrapper, 0);
    let texture = ngi.heap.word(wrapper + 4, 0);
    assert_ne!(texture, 0);
    let blocks = [
        wrapper,
        texture,
        ngi.heap.word(texture + 0x24, 0),
        ngi.heap.word(texture + 0x64, 0),
    ];
    assert!(blocks.iter().all(|b| ngi.heap.blocks.contains_key(b)));
    blocks
}

pub(in crate::ffi) fn shade_atlas_delete_calls(ngi: &Ngi, shade: u32) -> Vec<[u32; 4]> {
    let [wrapper, texture, records, spans] = shade_atlas_blocks(ngi, shade);
    let surface = ngi.heap.word(texture + 0x34, 0);
    assert_ne!(surface, 0);
    assert_eq!(ngi.heap.word(texture + 0x60, 0), 0);
    vec![
        [2, spans, 0, 0],
        [2, 0, 0, 0],
        [7, surface, 0, 0],
        [2, records, 0, 0],
        [2, texture, 0, 0],
        [2, wrapper, 0, 0],
    ]
}

fn live_with_shade_atlas(ngi: &Ngi, shade: u32, before: &[(u32, u32)]) -> Vec<(u32, u32)> {
    let texture = shade_atlas_blocks(ngi, shade)[1];
    let surface = ngi.heap.word(texture + 0x34, 0);
    assert_ne!(surface, 0);
    let mut live = before.to_vec();
    live.push((surface, 1));
    live.sort_unstable();
    live
}

#[test]
fn terrain_pools_on_live_vertex_buffer_list() {
    use fparkan_x87::ngi32::resource::ResourceCom;
    use fparkan_x87::ngi32::vertex_buffer::{
        create_11680, drop_buffer_11660, lock_11600, unlock_11630,
    };

    let (mut dx7, mut ngi) = started_textures();
    prepare_shade_fixture(&mut ngi, &mut dx7);
    ngi.terrain_get_world_166a0(&mut dx7);
    let renderer = ngi.world_renderer;
    let draw = ngi.globals.draw;
    let d3d = ngi.heap.word(renderer + 0x14, 0);
    let base_refs = ngi.heap.word(renderer + 4, 0);
    let heap_before = ngi.heap.blocks.clone();
    let live_before = dx7.live_objects();
    let refs = |dx7: &Dx7, handle| {
        dx7.live_objects()
            .iter()
            .find(|&&(h, _)| h == handle)
            .unwrap()
            .1
    };
    let draw_refs = refs(&dx7, draw);
    let d3d_refs = refs(&dx7, d3d);
    let mut got = 0;
    assert_eq!(dx7.device_get_direct3d(ngi.globals.device, &mut got), 0);
    assert_eq!(got, d3d);
    assert_eq!(refs(&dx7, d3d), d3d_refs + 1);
    assert_eq!(refs(&dx7, draw), draw_refs + 1);
    assert_eq!(dx7.d3d_release(got), draw_refs);
    assert_eq!(dx7.live_objects(), live_before);

    let shade = open_terrain_shade_for_test(&mut ngi, &mut dx7);
    assert_eq!(ngi.heap.word(renderer + 4, 0), base_refs + 39);
    assert_eq!(ngi.heap.word(shade + 0xc9c, 0), renderer);
    assert_eq!(ngi.terrain_buffers.shade_71f78, shade);
    let atlas = shade_atlas_blocks(&ngi, shade);
    let atlas_deletes = shade_atlas_delete_calls(&ngi, shade);
    let blocks: Vec<_> = ngi
        .heap
        .blocks
        .keys()
        .copied()
        .filter(|address| !heap_before.contains_key(address) && !atlas.contains(address))
        .collect();
    assert_eq!(blocks.len(), 1 + 6 + 2 * 33);
    assert_eq!(
        ngi.heap.blocks.len(),
        heap_before.len() + blocks.len() + atlas.len()
    );
    assert_eq!(blocks[0], shade);
    let lights = shade_light_deletes(&ngi, shade, &blocks[1..]);
    let blocks = &blocks[1 + lights.len()..];
    let owners = ngi.terrain_buffers.primitive_buffers;
    assert_eq!(owners, [blocks[0], blocks[33]]);
    assert_eq!(
        owners.map(|owner| ngi.heap.word(owner + 4, 0)),
        [renderer; 2]
    );
    assert_eq!(ngi.lists.vertex_buffers, 0);
    assert_eq!(
        ngi.heap.blocks.len(),
        heap_before.len() + 1 + lights.len() + atlas.len() + 2 * 33
    );

    let mut pools = [0; 3];
    let mut vbs = [0; 3];
    let mut handles = [0; 3];
    let mut head = 0;
    for (i, (get, vt, fvf, count)) in [
        (
            Ngi::get_pool_1cc40 as fn(&mut Ngi, &mut Dx7) -> u32,
            0x10064ac0,
            0x2c2,
            1500,
        ),
        (Ngi::get_pool_1cb00, 0x10064a20, 0x1c2, 1500),
        (Ngi::get_pool_1cba0, 0x10064a70, 0x1c4, 2500),
    ]
    .into_iter()
    .enumerate()
    {
        let pool = get(&mut ngi, &mut dx7);
        let vb = ngi.heap.blocks[&pool][1];
        let handle = ngi.heap.blocks[&vb][2];
        assert_eq!(ngi.heap.blocks[&pool], [vt, vb, count, 0, 0]);
        assert_eq!(
            ngi.heap.blocks[&vb],
            [0x10031894, 1, handle, count, fvf, 0x10000, renderer, head]
        );
        assert_eq!(ngi.lists.vertex_buffers, vb);
        assert_eq!(refs(&dx7, draw), draw_refs + i as u32 + 1);
        assert_eq!(refs(&dx7, d3d), d3d_refs);
        assert_eq!(refs(&dx7, handle), 1);
        assert_eq!(
            dx7.release_log.last(),
            Some(&[9, d3d, draw_refs + i as u32 + 1, 0])
        );
        pools[i] = pool;
        vbs[i] = vb;
        handles[i] = handle;
        head = vb;
    }
    assert_eq!(
        pools
            .iter()
            .chain(&vbs)
            .copied()
            .collect::<BTreeSet<_>>()
            .len(),
        6
    );
    assert_eq!(handles.into_iter().collect::<BTreeSet<_>>().len(), 3);
    let after_create = ngi.heap.blocks.clone();
    let live_after_create = dx7.live_objects();
    let calls = dx7.release_log.len();
    for _ in 0..900 {
        assert_eq!(ngi.get_pool_1cc40(&mut dx7), pools[0]);
        assert_eq!(ngi.get_pool_1cb00(&mut dx7), pools[1]);
        assert_eq!(ngi.get_pool_1cba0(&mut dx7), pools[2]);
    }
    assert_eq!(ngi.heap.blocks, after_create);
    assert_eq!(dx7.live_objects(), live_after_create);
    assert_eq!(dx7.release_log.len(), calls);

    let mut addresses = BTreeSet::new();
    for (vb, count) in vbs.into_iter().zip([13500, 10500, 20000]) {
        let mut last_va = 0;
        for (i, flags) in [0x2000, 0x1000, 0x1000, 0x2000, 0x1000]
            .into_iter()
            .enumerate()
        {
            let va = lock_11600(&mut ngi.globals, &mut ngi.heap, &mut dx7, vb, flags);
            assert_eq!(ngi.globals.hresult, 0);
            assert!(va.is_multiple_of(16));
            assert_eq!(ngi.heap.blocks[&va].len(), count);
            let pattern = |seed: u32, index: usize| {
                seed.wrapping_add((index as u32).wrapping_mul(0x10203041)) ^ 0x89abcdef
            };
            if i != 0 {
                assert_eq!(va, last_va);
                for (index, &word) in ngi.heap.blocks[&va].iter().enumerate() {
                    assert_eq!(word, pattern(i as u32, index));
                }
            }
            for (index, word) in ngi.heap.blocks.get_mut(&va).unwrap().iter_mut().enumerate() {
                *word = pattern(i as u32 + 1, index);
            }
            assert_eq!(
                unlock_11630(&mut ngi.globals, &mut ngi.heap, &mut dx7, vb),
                0
            );
            assert!(!ngi.heap.mapped(va));
            last_va = va;
        }
        assert!(addresses.insert(last_va));
    }
    // Device reset drops and re-creates the D3D object in the same Ngi32
    // list node, maintaining its parent reference for the new lifetime.
    assert_eq!(drop_buffer_11660(&mut ngi.heap, &mut dx7, vbs[0]), 0);
    assert_eq!(ngi.heap.word(vbs[0] + 8, 0), 0);
    assert_eq!(refs(&dx7, draw), draw_refs + 2);
    assert_eq!(
        create_11680(&mut ngi.globals, &mut ngi.heap, &mut dx7, vbs[0]),
        draw_refs + 3
    );
    let new_handle = ngi.heap.word(vbs[0] + 8, 0);
    assert_ne!(new_handle, handles[0]);
    handles[0] = new_handle;
    assert_eq!(ngi.lists.vertex_buffers, vbs[2]);
    assert_eq!(ngi.heap.word(vbs[2] + 0x1c, 0), vbs[1]);
    assert_eq!(ngi.heap.word(vbs[1] + 0x1c, 0), vbs[0]);

    let calls = dx7.release_log.len();
    close_terrain_shade_for_test(&mut ngi, &mut dx7);
    let pools_release = [1, 2, 0].into_iter().flat_map(|i| {
        [
            [8, handles[i], 0, 0],
            [2, vbs[i], 0, 0],
            [2, pools[i], 0, 0],
        ]
    });
    let expected: Vec<_> = terrain_layer_delete_calls(&blocks[..33])
        .into_iter()
        .chain(pools_release)
        .chain([[2, owners[0], 0, 0]])
        .chain(terrain_layer_delete_calls(&blocks[33..]))
        .chain([[2, owners[1], 0, 0]])
        .chain(atlas_deletes)
        .chain(lights)
        .chain([[2, shade, 0, 0]])
        .collect();
    assert_eq!(dx7.release_log[calls..], expected);
    assert_eq!(ngi.lists.vertex_buffers, 0);
    assert_eq!(ngi.terrain_buffers.primitive_buffers, [0; 2]);
    assert_eq!(ngi.terrain_buffers.shade_flag_72048, 0);
    assert_eq!(ngi.terrain_buffers.shade_71f78, shade);
    assert_eq!(ngi.heap.blocks, heap_before);
    assert_eq!(dx7.live_objects(), live_before);
    let calls = dx7.release_log.len();
    close_terrain_shade_for_test(&mut ngi, &mut dx7);
    assert_eq!(dx7.release_log.len(), calls);

    let shade = open_terrain_shade_for_test(&mut ngi, &mut dx7);
    // The atlas factory replaces an initially null record table at Ngi32 +0xff85.
    assert_eq!(dx7.release_log[calls..], [[2, 0, 0, 0]]);
    let calls = dx7.release_log.len();
    let atlas = shade_atlas_blocks(&ngi, shade);
    let atlas_deletes = shade_atlas_delete_calls(&ngi, shade);
    let blocks: Vec<_> = ngi
        .heap
        .blocks
        .keys()
        .copied()
        .filter(|address| !heap_before.contains_key(address) && !atlas.contains(address))
        .collect();
    assert_eq!(blocks.len(), 1 + 6 + 2 * 33);
    assert_eq!(
        ngi.heap.blocks.len(),
        heap_before.len() + blocks.len() + atlas.len()
    );
    assert_eq!(blocks[0], shade);
    let lights = shade_light_deletes(&ngi, shade, &blocks[1..]);
    let blocks = &blocks[1 + lights.len()..];
    let owners = ngi.terrain_buffers.primitive_buffers;
    close_terrain_shade_for_test(&mut ngi, &mut dx7);
    let expected: Vec<_> = terrain_layer_delete_calls(&blocks[..33])
        .into_iter()
        .chain([[2, owners[0], 0, 0]])
        .chain(terrain_layer_delete_calls(&blocks[33..]))
        .chain([[2, owners[1], 0, 0]])
        .chain(atlas_deletes)
        .chain(lights)
        .chain([[2, shade, 0, 0]])
        .collect();
    assert_eq!(dx7.release_log[calls..], expected);
    assert_eq!(ngi.heap.blocks, heap_before);
    assert_eq!(dx7.live_objects(), live_before);
}

#[test]
fn d3d_vertex_buffer_lock_sequences_and_caps() {
    use fparkan_x87::ngi32::resource::ResourceCom;

    let (mut dx7, mut ngi) = started_textures();
    let d3d = ngi.heap.word(ngi.world_renderer + 0x14, 0);
    let live_before = dx7.live_objects();
    for (caps, fvf, count, words) in [
        (0x10000, 0x2c2, 1500, 13500),
        (0x10000, 0x1c2, 1500, 10500),
        (0x10800, 0x2c2, 1500, 13500),
        (0x10800, 0x1c2, 1500, 10500),
        (0x10000, 0x1c4, 2500, 20000),
    ] {
        for flags in [0x2021, 0x1021] {
            let mut handle = 0;
            let desc = [0x10, caps, fvf, count];
            assert_eq!(dx7.d3d_create_vertex_buffer(d3d, &desc, &mut handle, 0), 0);
            assert_eq!(dx7.vertex_buffer_unlock(&mut ngi.heap, handle), 0);
            let mut va = 0;
            assert_eq!(
                dx7.vertex_buffer_lock(&mut ngi.heap, handle, flags, &mut va, 0),
                0
            );
            assert_eq!(ngi.heap.blocks[&va].len(), words);
            assert!(ngi.heap.blocks[&va].iter().all(|&word| word == 0));
            ngi.heap.blocks.get_mut(&va).unwrap()[0] = 0x1abca55a;
            let mut again = 0;
            assert_eq!(
                dx7.vertex_buffer_lock(&mut ngi.heap, handle, flags, &mut again, 0),
                0
            );
            assert_eq!(again, va);
            assert_eq!(ngi.heap.blocks[&va][0], 0x1abca55a);
            assert_eq!(dx7.vertex_buffer_unlock(&mut ngi.heap, handle), 0);
            assert_eq!(dx7.vertex_buffer_unlock(&mut ngi.heap, handle), 0);
            assert!(!ngi.heap.mapped(va));
            assert_eq!(dx7.vertex_buffer_release(&mut ngi.heap, handle), 0);

            assert_eq!(dx7.d3d_create_vertex_buffer(d3d, &desc, &mut handle, 0), 0);
            assert_eq!(
                dx7.vertex_buffer_lock(&mut ngi.heap, handle, flags, &mut va, 0),
                0
            );
            assert_eq!(dx7.vertex_buffer_release(&mut ngi.heap, handle), 0);
            assert!(!ngi.heap.mapped(va));
            assert_eq!(dx7.live_objects(), live_before);
        }
    }
    let mut handle = 0;
    assert!(panic_text(|| {
        dx7.d3d_create_vertex_buffer(d3d, &[0x10, 0x10800, 0x1c4, 2500], &mut handle, 0);
    })
    .contains("0x116db"));
    assert!(panic_text(|| {
        dx7.d3d_create_vertex_buffer(d3d, &[0x10, 0x10000, 0x1c4, 2500], &mut handle, 1);
    })
    .contains("0x116db"));
    dx7.d3d_create_vertex_buffer(d3d, &[0x10, 0x10000, 0x1c4, 2500], &mut handle, 0);
    let mut va = 0;
    assert!(panic_text(|| {
        dx7.vertex_buffer_lock(&mut ngi.heap, handle, 0x21, &mut va, 0);
    })
    .contains("0x1161b"));
    assert!(panic_text(|| {
        dx7.vertex_buffer_lock(&mut ngi.heap, handle, 0x2021, &mut va, 1);
    })
    .contains("0x1161b"));
    assert!(panic_text(|| {
        dx7.vertex_buffer_unlock(&mut ngi.heap, d3d);
    })
    .contains("0x11636"));
    assert_eq!(
        dx7.vertex_buffer_lock(&mut ngi.heap, handle, 0x2021, &mut va, 0),
        0
    );
    assert_eq!(dx7.vertex_buffer_unlock(&mut ngi.heap, handle), 0);
    ngi.heap.blocks.insert(va, vec![1]);
    assert!(panic_text(|| {
        dx7.vertex_buffer_lock(&mut ngi.heap, handle, 0x2021, &mut va, 0);
    })
    .contains("0x1161b"));
    ngi.heap.blocks.remove(&va);
    assert_eq!(
        dx7.vertex_buffer_lock(&mut ngi.heap, handle, 0x2021, &mut va, 0),
        0
    );
    let expected = ngi.heap.blocks.remove(&va).unwrap();
    assert!(panic_text(|| {
        dx7.vertex_buffer_unlock(&mut ngi.heap, handle);
    })
    .contains("0x11636"));
    ngi.heap.blocks.insert(va, vec![0; 1]);
    assert!(panic_text(|| {
        dx7.vertex_buffer_release(&mut ngi.heap, handle);
    })
    .contains("0x11571"));
    ngi.heap.blocks.insert(va, expected);
    assert_eq!(dx7.vertex_buffer_release(&mut ngi.heap, handle), 0);
    assert!(!ngi.heap.mapped(va));
    assert_eq!(dx7.live_objects(), live_before);
}

#[test]
fn terrain_pool_allocation_failures() {
    use fparkan_x87::ngi32::driver::delete_block;

    let (mut dx7, mut ngi) = started_textures();
    prepare_shade_fixture(&mut ngi, &mut dx7);
    ngi.terrain_get_world_166a0(&mut dx7);
    let live_before = dx7.live_objects();
    let heap_before = ngi.heap.blocks.clone();
    for (get, derived, base, count, fault) in [
        (
            Ngi::get_pool_1cc40 as fn(&mut Ngi, &mut Dx7) -> u32,
            0x10064ac0,
            0x10064ae8,
            1500,
            "Terrain.dll RVA 0x1f289",
        ),
        (
            Ngi::get_pool_1cb00,
            0x10064a20,
            0x10064a48,
            1500,
            "Terrain.dll RVA 0x1f1c9",
        ),
        (
            Ngi::get_pool_1cba0,
            0x10064a70,
            0x10064a98,
            2500,
            "Terrain.dll RVA 0x1f229",
        ),
    ] {
        let shade = open_terrain_shade_for_test(&mut ngi, &mut dx7);
        let live_with_atlas = live_with_shade_atlas(&ngi, shade, &live_before);
        assert_eq!(dx7.live_objects(), live_with_atlas);
        let calls = dx7.release_log.len();
        dx7.queue_news([0]);
        assert_eq!(get(&mut ngi, &mut dx7), 0);
        assert_eq!(ngi.terrain_buffers.pool_71da0, 0);
        assert_eq!(ngi.terrain_buffers.pool_71d98, 0);
        assert_eq!(ngi.terrain_buffers.pool_71d9c, 0);
        assert_eq!(ngi.lists.vertex_buffers, 0);
        assert_eq!(dx7.release_log.len(), calls);
        assert_eq!(dx7.live_objects(), live_with_atlas);
        let pool = get(&mut ngi, &mut dx7);
        assert_ne!(pool, 0);
        assert_eq!(
            ngi.heap.blocks[&pool],
            [derived, ngi.lists.vertex_buffers, count, 0, 0]
        );
        assert_ne!(ngi.lists.vertex_buffers, 0);
        close_terrain_shade_for_test(&mut ngi, &mut dx7);
        assert_eq!(ngi.heap.blocks, heap_before);

        let shade = open_terrain_shade_for_test(&mut ngi, &mut dx7);
        let live_with_atlas = live_with_shade_atlas(&ngi, shade, &live_before);
        assert_eq!(dx7.live_objects(), live_with_atlas);
        let calls = dx7.release_log.len();
        let address = 0x3000_0000;
        dx7.queue_news([address, 0]);
        assert_eq!(get(&mut ngi, &mut dx7), address);
        assert_eq!(ngi.heap.blocks[&address], [derived, 0, count, 0, 0]);
        assert_eq!(get(&mut ngi, &mut dx7), address);
        assert_eq!(ngi.lists.vertex_buffers, 0);
        assert_eq!(dx7.release_log.len(), calls);
        assert_eq!(dx7.live_objects(), live_with_atlas);
        assert!(
            panic_text(|| release_terrain_shade_for_test(&mut ngi, &mut dx7, shade))
                .contains(fault)
        );
        assert_eq!(ngi.terrain_buffers.shade_flag_72048, 0);
        assert_eq!(ngi.heap.blocks[&address], [base, 0, count, 0, 0]);
        // The original faults at this Release. Clean up the test allocation.
        let first_owner = ngi.terrain_buffers.primitive_buffers[0];
        ngi.heap.set_byte(first_owner + 0x20, 0, 0);
        delete_block(&mut ngi.heap, &mut dx7, address, 0);
        ngi.terrain_buffers.pool_71da0 = 0;
        ngi.terrain_buffers.pool_71d98 = 0;
        ngi.terrain_buffers.pool_71d9c = 0;
        release_terrain_shade_for_test(&mut ngi, &mut dx7, shade);
        assert_eq!(ngi.lists.vertex_buffers, 0);
        assert_eq!(ngi.heap.blocks, heap_before);
        assert_eq!(dx7.live_objects(), live_before);
    }
}

#[test]
fn terrain_pool_scalar_deleting_destructor_flags() {
    use fparkan_x87::ngi32::driver::delete_block;
    type Getter = fn(&mut Ngi, &mut Dx7) -> u32;
    type Destructor = fn(&mut Ngi, &mut Dx7, u32, u32) -> u32;

    let (mut dx7, mut ngi) = started_textures();
    let live_before = dx7.live_objects();
    let shade = open_terrain_shade_for_test(&mut ngi, &mut dx7);
    for (get, destroy, base) in [
        (
            Ngi::get_pool_1cc40 as Getter,
            Ngi::delete_pool_1f260 as Destructor,
            0x10064ae8,
        ),
        (Ngi::get_pool_1cb00, Ngi::delete_pool_1f1a0, 0x10064a48),
        (Ngi::get_pool_1cba0, Ngi::delete_pool_1f200, 0x10064a98),
    ] {
        for flag in [0, 2, 3] {
            let pool = get(&mut ngi, &mut dx7);
            let mut expected = ngi.heap.blocks[&pool].clone();
            let vb = expected[1];
            expected[0] = base;
            assert_eq!(destroy(&mut ngi, &mut dx7, pool, flag), pool);
            assert!(!ngi.heap.mapped(vb));
            assert_eq!(ngi.lists.vertex_buffers, 0);
            if flag & 1 == 0 {
                assert_eq!(ngi.heap.blocks[&pool], expected);
                delete_block(&mut ngi.heap, &mut dx7, pool, 0);
            } else {
                assert!(!ngi.heap.mapped(pool));
            }
            ngi.terrain_buffers.pool_71da0 = 0;
            ngi.terrain_buffers.pool_71d98 = 0;
            ngi.terrain_buffers.pool_71d9c = 0;
        }
    }
    // The caller must dispatch using the derived pool vtable.
    let pool = ngi.get_pool_1cb00(&mut dx7);
    let derived = ngi.heap.blocks[&pool][0];
    ngi.heap.blocks.get_mut(&pool).unwrap()[0] = 0xdeadbeef;
    assert!(
        panic_text(|| release_terrain_shade_for_test(&mut ngi, &mut dx7, shade))
            .contains("Terrain.dll RVA 0x1eb13")
    );
    assert_eq!(ngi.terrain_buffers.shade_flag_72048, 0);
    let first_owner = ngi.terrain_buffers.primitive_buffers[0];
    ngi.heap.set_byte(first_owner + 0x20, 0, 0);
    ngi.heap.blocks.get_mut(&pool).unwrap()[0] = derived;
    release_terrain_shade_for_test(&mut ngi, &mut dx7, shade);
    assert_eq!(dx7.live_objects(), live_before);
}

/// The DDSURFACEDESC2 0x101f0 writes for a `side` x `side` texture of
/// `levels` levels in `format` with `caps2`.
fn texture_request(side: u32, height: u32, levels: u32, format: [u32; 8], caps2: u32) -> [u32; 31] {
    let mut desc = [0; 31];
    desc[0] = 0x7c;
    desc[1] = 0x0012_1007;
    desc[2] = height;
    desc[3] = side;
    desc[6] = levels;
    desc[18..26].copy_from_slice(&format);
    desc[26] = 0x0040_1008;
    desc[27] = caps2;
    desc
}

/// The texture formats of the profile the tests create: 565, 4444, 8888.
const PF_565: usize = 3;
const PF_4444: usize = 2;
const PF_8888: usize = 5;

fn create_texture(dx7: &mut Dx7, draw: u32, desc: &[u32; 31]) -> u32 {
    let mut out = 0;
    assert_eq!(dx7.draw_create_surface(draw, desc, &mut out, 0), 0);
    out
}

fn lock(dx7: &mut Dx7, ngi: &mut Ngi, surface: u32) -> [u32; 31] {
    use fparkan_x87::ngi32::resource::ResourceCom;
    let mut desc = [0; 31];
    desc[0] = 0x7c;
    assert_eq!(
        dx7.surface_lock(&mut ngi.heap, surface, 0, &mut desc, 0x821, 0),
        0
    );
    desc
}

fn unlock(dx7: &mut Dx7, ngi: &mut Ngi, surface: u32) {
    use fparkan_x87::ngi32::resource::ResourceCom;
    assert_eq!(dx7.surface_unlock(&mut ngi.heap, surface, 0), 0);
}

/// A 32x32 565 texture of three levels, as 0xfb30 creates it at 0xfe93:
/// one surface per level, each attached to the one above; Lock maps each
/// level's texels at a fixed lpSurface until Unlock, and the content
/// survives; GetAttachedSurface(MIPMAP) walks the chain with an AddRef and
/// ends with DDERR_NOTFOUND and a NULL out word; the top level's Release
/// drops the chain.
#[test]
fn texture_mip_chain_lock_attach_release() {
    let (mut dx7, mut ngi) = started_textures();
    let draw = ngi.globals.draw;
    let format = profile::TEXTURE_FORMATS[PF_565];
    let before = dx7.live_objects().len();
    let h0 = create_texture(&mut dx7, draw, &texture_request(32, 32, 3, format, 0x90));
    let live = dx7.live_objects();
    assert_eq!(live.len(), before + 3);
    let created: Vec<(u32, u32)> = live
        .iter()
        .copied()
        .filter(|&(handle, _)| handle >= h0)
        .collect();
    assert_eq!(created.len(), 3);
    let [h1, h2] = [created[1].0, created[2].0];
    assert!(h0 < h1 && h1 < h2);
    assert!(created.iter().all(|&(_, refs)| refs == 1));

    let desc = lock(&mut dx7, &mut ngi, h0);
    assert_eq!(desc[1], 0x0012_100f);
    assert_eq!((desc[2], desc[3], desc[4], desc[6]), (32, 32, 64, 3));
    let lp = desc[9];
    assert!(lp.is_multiple_of(16) && (0x6000_0000..0x7000_0000).contains(&lp));
    assert_eq!(desc[18..26], format);
    assert_eq!((desc[26], desc[27]), (0x0040_1808, 0x90));
    assert!(ngi.heap.mapped(lp));
    assert_eq!(ngi.heap.blocks[&lp].len(), 32 * 64 / 4);
    for k in 0..32 * 64 / 4 {
        ngi.heap.set_word(lp + 4 * k, 0x5eed_0000 ^ k, 0);
    }
    unlock(&mut dx7, &mut ngi, h0);
    assert!(!ngi.heap.mapped(lp));
    let again = lock(&mut dx7, &mut ngi, h0);
    assert_eq!(again[9], lp);
    for k in 0..32 * 64 / 4 {
        assert_eq!(ngi.heap.word(lp + 4 * k, 0), 0x5eed_0000 ^ k);
    }
    unlock(&mut dx7, &mut ngi, h0);

    let mut out = h0;
    assert_eq!(
        dx7.surface_get_attached(h0, &[0x40_1000, 0, 0, 0], &mut out),
        0
    );
    assert_eq!(out, h1);
    assert!(dx7.live_objects().contains(&(h1, 2)));
    let desc = lock(&mut dx7, &mut ngi, h1);
    assert_eq!((desc[2], desc[3], desc[4], desc[6]), (16, 16, 32, 2));
    assert_eq!(desc[27], 0x10090);
    assert_ne!(desc[9], lp);
    unlock(&mut dx7, &mut ngi, h1);
    assert_eq!(dx7.surface_release(h1), 1);

    assert_eq!(
        dx7.surface_get_attached(h1, &[0x40_1000, 0, 0, 0], &mut out),
        0
    );
    assert_eq!(out, h2);
    let desc = lock(&mut dx7, &mut ngi, h2);
    assert_eq!((desc[2], desc[3], desc[4], desc[6]), (8, 8, 16, 1));
    assert_eq!(desc[27], 0x10090);
    unlock(&mut dx7, &mut ngi, h2);
    assert_eq!(dx7.surface_release(h2), 1);

    out = h2;
    assert_eq!(
        dx7.surface_get_attached(h2, &[0x40_1000, 0, 0, 0], &mut out),
        0x8876_00ff
    );
    assert_eq!(out, 0);

    assert_eq!(dx7.surface_release(h0), 0);
    let live = dx7.live_objects();
    assert!(live
        .iter()
        .all(|&(handle, _)| ![h0, h1, h2].contains(&handle)));
    assert!(dx7.texture_words(h0).is_none() && dx7.texture_words(h2).is_none());
    assert_eq!(live.len(), before);
}

/// Texture-surface calls outside the capture stop with the RVA of the call.
#[test]
fn texture_calls_beyond_capture_panic() {
    use fparkan_x87::ngi32::resource::ResourceCom;
    let one = |side: u32, height: u32, levels: u32, format: usize| {
        let (mut dx7, ngi) = started_textures();
        let draw = ngi.globals.draw;
        let request = texture_request(side, height, levels, profile::TEXTURE_FORMATS[format], 0x90);
        let surface = create_texture(&mut dx7, draw, &request);
        (dx7, ngi, surface)
    };
    // Lock with flags 0x1.
    let text = panic_text(|| {
        let (mut dx7, mut ngi, surface) = one(32, 32, 1, PF_565);
        let mut desc = [0; 31];
        desc[0] = 0x7c;
        dx7.surface_lock(&mut ngi.heap, surface, 0, &mut desc, 1, 0);
    });
    assert!(text.contains("0xfa4c"), "{text}");
    // A second Lock before Unlock.
    let text = panic_text(|| {
        let (mut dx7, mut ngi, surface) = one(32, 32, 1, PF_565);
        lock(&mut dx7, &mut ngi, surface);
        lock(&mut dx7, &mut ngi, surface);
    });
    assert!(
        text.contains("0xfa4c") && text.contains("second Lock"),
        "{text}"
    );
    // The pitch of a 4x4, a 64x32 and an 8888 level is not captured.
    for (side, height, format) in [(4, 4, PF_565), (64, 32, PF_4444), (32, 32, PF_8888)] {
        let text = panic_text(|| {
            let (mut dx7, mut ngi, surface) = one(side, height, 1, format);
            lock(&mut dx7, &mut ngi, surface);
        });
        assert!(
            text.contains("0xfa4c") && text.contains("lock pitch"),
            "{side}x{height}: {text}"
        );
    }
    // Unlock of a surface that is not locked.
    let text = panic_text(|| {
        let (mut dx7, mut ngi, surface) = one(32, 32, 1, PF_565);
        unlock(&mut dx7, &mut ngi, surface);
    });
    assert!(text.contains("0xfab9"), "{text}");
    // GetAttachedSurface(MIPMAP) on the back buffer.
    let text = panic_text(|| {
        let (mut dx7, _ngi) = started_textures();
        let back = dx7.back().expect("back buffer");
        let mut out = 0;
        dx7.surface_get_attached(back, &[0x40_1000, 0, 0, 0], &mut out);
    });
    assert!(
        text.contains("0xfaf9") && text.contains("not a texture"),
        "{text}"
    );
    // CreateSurface with a pixel format that is not enumerated.
    let text = panic_text(|| {
        let (mut dx7, ngi) = started_textures();
        let mut format = profile::TEXTURE_FORMATS[PF_565];
        format[4] = 0x7c00;
        create_texture(
            &mut dx7,
            ngi.globals.draw,
            &texture_request(32, 32, 1, format, 0x90),
        );
    });
    assert!(text.contains("0xfe93"), "{text}");
    // CreateSurface with other flags.
    let text = panic_text(|| {
        let (mut dx7, ngi) = started_textures();
        let mut request = texture_request(32, 32, 1, profile::TEXTURE_FORMATS[PF_565], 0x90);
        request[1] = 0x0012_1006;
        create_texture(&mut dx7, ngi.globals.draw, &request);
    });
    assert!(text.contains("0xfe93"), "{text}");
    // Release of a locked texture.
    let text = panic_text(|| {
        let (mut dx7, mut ngi, surface) = one(32, 32, 1, PF_565);
        lock(&mut dx7, &mut ngi, surface);
        dx7.surface_release(surface);
    });
    assert!(text.contains("0xf526") && text.contains("locked"), "{text}");
}

/// The font entry of a synthetic sys.lib: the header, the glyph table
/// k * 0x01010101 + 3, the Texm header of a 128x128 P8 texture with the
/// 4444 bit, 256 gray BGRA entries, the pixels (x + y) and the four bytes
/// 0xfb30 probes for 'Page' (0xfd38).
fn font_entry() -> Vec<u8> {
    let mut entry = Vec::new();
    for word in [0x746e_6654_u32, 8, 7, 0x3d80_0000, 1] {
        entry.extend(word.to_le_bytes());
    }
    for k in 0..0x400_u32 {
        entry.extend((k.wrapping_mul(0x0101_0101).wrapping_add(3)).to_le_bytes());
    }
    for word in [0x6d78_6554_u32, 128, 128, 1, 0x20, 0x0100_0000, 0, 0] {
        entry.extend(word.to_le_bytes());
    }
    for i in 0..0x100_u32 {
        entry.extend([i as u8, i as u8, i as u8, 0xff]);
    }
    for y in 0..128_u32 {
        for x in 0..128_u32 {
            entry.push((x + y) as u8);
        }
    }
    entry.extend([0; 4]);
    entry
}

/// The texel at (x, y) of a locked 128x128 16-bit level at `lp`.
fn texel(ngi: &Ngi, lp: u32, x: u32, y: u32) -> u16 {
    let bytes = ngi.heap.bytes(lp + y * 256 + x * 2, 0);
    u16::from_le_bytes([bytes[0], bytes[1]])
}

/// World3D 0x134d0's system font on the started renderer (renderer slot
/// +0x58 = 0x7dd0 with the flags 0x420020 and the system palette, then
/// font slot +0x08 = 0x10cc0), on a synthetic sys.lib view: the font and
/// its texture objects, the 4444 texels of the P8 source in the surface
/// Lock maps, the outside calls (only the operator delete of 0xff85 is
/// logged, GetAttachedSurface ends with DDERR_NOTFOUND), then the font's
/// Release 0x10d80.
#[test]
fn system_font_from_a_file_view() {
    use fparkan_x87::ngi32::font_object::{release_10d80, FONT_VTABLE};
    use fparkan_x87::ngi32::texture_object::{FONT_BYTES, TEXTURE_VTABLE};
    use std::sync::Arc;

    let (mut dx7, mut ngi) = started_textures();
    let mut payload = Vec::new();
    for i in 0..0x100_u32 {
        payload.extend([i as u8, !(i as u8), (i * 5) as u8, 0xa5]);
    }
    let mut file = vec![0; 0x10];
    file.extend(&payload);
    let d = file.len() as u32;
    file.extend(font_entry());
    let view = 0x4000_0000;
    ngi.heap.map_view(view, Arc::from(file));

    let pal = ngi.create_palette_3c(&mut dx7, ngi.world_renderer, view + 0x10, 0x40_0000);
    let calls = dx7.release_log.len();
    let font = ngi.create_font_58(&mut dx7, ngi.world_renderer, view + d, 0x0042_0020, pal);
    assert_ne!(font, 0);
    let word = |ngi: &Ngi, at: u32| ngi.heap.word(at, 0);
    assert_eq!(ngi.heap.blocks[&font].len(), FONT_BYTES as usize / 4);
    assert_eq!(word(&ngi, font), FONT_VTABLE);
    let fields = [
        (0x1038, 8),
        (0x103c, 7),
        (0x1048, 0x3d80_0000),
        (0x1040, 1),
        (0x1044, ngi.world_renderer),
        (0x104c, 1),
        (0x1050, 0x3f80_0000),
        (0x1054, 0x42c8_0000),
        (0x1058, 0),
        (0x105c, 0x3f80_0000),
    ];
    for (offset, value) in fields {
        assert_eq!(word(&ngi, font + offset), value, "font +{offset:#x}");
    }
    for k in 0..0x400_u32 {
        assert_eq!(
            word(&ngi, font + 0x38 + 4 * k),
            k.wrapping_mul(0x0101_0101).wrapping_add(3)
        );
    }
    for k in 0..6 {
        assert_eq!(word(&ngi, font + 8 + 4 * k), 0xff80_8080);
        assert_eq!(word(&ngi, font + 0x20 + 4 * k), 0);
    }
    let t = word(&ngi, font + 4);
    let r = word(&ngi, t + 0x24);
    let s = word(&ngi, t + 0x34);
    let texture = [
        (0, TEXTURE_VTABLE),
        (4, 1),
        (8, pal),
        (0xc, 1),
        (0x10, view + d),
        (0x14, 0x0042_0020),
        (0x18, 0),
        (0x1c, 0),
        (0x20, font),
        (0x28, 0),
        (0x2c, ngi.world_renderer),
        (0x30, 0xffff_ffff),
        (0x38, 0x6d78_6554),
        (0x3c, 128),
        (0x40, 128),
        (0x44, 1),
        (0x48, view + d + 0x1434),
        (0x4c, 0x0100_0000),
        (0x50, 0),
        (0x54, 0),
        (0x58, 4),
    ];
    for (offset, value) in texture {
        assert_eq!(word(&ngi, t + offset), value, "texture +{offset:#x}");
    }
    assert_eq!(ngi.heap.byte(t + 0x5c, 0), 1);
    assert_eq!(ngi.heap.byte(t + 0x5d, 0), 0);
    assert_eq!(
        ngi.heap.blocks[&r],
        [0, 0, 128, 128, 0, 0x3f80_0000, 0, 0x3f80_0000]
    );
    assert!(dx7.live_objects().contains(&(s, 1)));
    assert_eq!(ngi.lists.textures, t);
    assert_eq!(word(&ngi, pal + 0x408), 2);
    assert_eq!(ngi.globals.hresult, 0x8876_00ff);
    assert_eq!(dx7.release_log[calls..], [[2, 0, 0, 0]]);

    let desc = lock(&mut dx7, &mut ngi, s);
    assert_eq!((desc[2], desc[3], desc[4], desc[6]), (128, 128, 256, 1));
    let lp = desc[9];
    for (x, y, expected) in [
        (0, 0, 0x0000),
        (1, 0, 0xf000),
        (0x11, 0, 0xf111),
        (0x7f, 0x7f, 0xffff),
    ] {
        assert_eq!(texel(&ngi, lp, x, y), expected, "texel ({x}, {y})");
    }
    for y in 0..128 {
        for x in 0..128 {
            let i = (x + y) & 0xff;
            let expected = if i == 0 { 0 } else { 0xf000 | (i >> 4) * 0x111 };
            assert_eq!(
                u32::from(texel(&ngi, lp, x, y)),
                expected,
                "texel ({x}, {y})"
            );
        }
    }
    unlock(&mut dx7, &mut ngi, s);

    assert_eq!(ngi.font_slot_08(font, &[0x000f_ff0f; 6], &[0; 6]), font);
    for k in 0..6 {
        assert_eq!(word(&ngi, font + 8 + 4 * k), 0xff0f_ff0f);
        assert_eq!(word(&ngi, font + 0x20 + 4 * k), 0);
    }

    let calls = dx7.release_log.len();
    assert_eq!(
        release_10d80(&mut ngi.lists, &mut ngi.heap, &mut dx7, font),
        0
    );
    for block in [font, t, r] {
        assert!(!ngi.heap.blocks.contains_key(&block));
    }
    assert_eq!(ngi.lists.textures, 0);
    assert!(dx7.live_objects().iter().all(|&(handle, _)| handle != s));
    assert_eq!(word(&ngi, pal + 0x408), 1);
    assert_eq!(
        dx7.release_log[calls..],
        [[7, s, 0, 0], [2, r, 0, 0], [2, t, 0, 0], [2, font, 0, 0]]
    );
    // World3D's dispatch @0x1366a / @0x1366e checks the object first.
    assert_eq!(
        panic_text(|| {
            ngi.font_slot_08(0, &[0; 6], &[0; 6]);
        }),
        "World3D.dll RVA 0x1366a: the font 0x0 is not an object"
    );
}

/// The public renderer dispatch uses one Ngi heap and palette list for the
/// World3D system font and the subsequent palette releases.
#[cfg(feature = "test-support")]
#[test]
fn system_palette_lifecycle_dispatch() {
    use std::sync::Arc;

    use super::smoke_types::VulkanSmokeRenderer;
    use fparkan_x87::ngi32::palette::{PALETTE_NEXT, PALETTE_REFS};

    let (dx7, mut ngi) = started_textures();
    let mut file = vec![0; 0x10];
    for i in 0..0x100_u32 {
        file.extend([i as u8, !(i as u8), (i * 5) as u8, 0xa5]);
    }
    let font_offset = file.len() as u32;
    file.extend(font_entry());
    let texture_offset = file.len() as u32;
    file.extend(texm_entry(16, 1, 1, 1, None, |_, x, y| x + 16 * y, None));
    let view = 0x4000_0000;
    ngi.heap.map_view(view, Arc::from(file));
    assert_eq!(ngi.lists.palettes, 0);
    assert_eq!(ngi.lists.textures, 0);

    let mut renderer = VulkanSmokeRenderer::for_dispatch_test();
    let expected_renderer = ngi.drivers.renderer;
    renderer.ngi = Some(Box::new(ngi));
    renderer.ngi_com.dx7 = dx7;
    let (world_renderer, _) = renderer.ngi_world3d_init_technique().unwrap();
    assert_ne!(world_renderer, 0);
    assert_eq!(world_renderer, expected_renderer);
    assert_eq!(
        renderer.ngi.as_deref().unwrap().world_renderer,
        world_renderer
    );
    let palette = renderer
        .ngi_create_palette_3c(world_renderer, view + 0x10, 0x40_0000)
        .unwrap();
    assert_ne!(palette, 0);
    let font = renderer
        .ngi_create_font_58(world_renderer, view + font_offset, 0x0042_0020, palette)
        .unwrap();
    assert_ne!(font, 0);
    let texture = renderer
        .ngi_create_texture_38(view + texture_offset, 0x0040_0120, palette)
        .unwrap();
    assert_ne!(texture, 0);
    let other = renderer
        .ngi_create_palette_3c(world_renderer, view + 0x10, 0x40_0000)
        .unwrap();
    assert_ne!(other, 0);
    assert_ne!(other, palette);
    {
        let ngi = renderer.ngi.as_deref().unwrap();
        assert_eq!(ngi.lists.palettes, other);
        assert_eq!(ngi.heap.word(other + PALETTE_NEXT, 0), palette);
        assert_eq!(ngi.heap.word(palette + PALETTE_REFS, 0), 3);
        assert_eq!(ngi.heap.word(other + PALETTE_REFS, 0), 1);
    }
    // The indexed texture reads the external palette through slot +0x10.
    // A skipped GetEntries produces a different first row.
    {
        let ngi = renderer.ngi.as_deref_mut().unwrap();
        let surface = ngi.heap.word(texture + 0x34, 0);
        let desc = lock(&mut renderer.ngi_com.dx7, ngi, surface);
        let bytes = ngi.heap.bytes(desc[9], 0);
        assert_eq!(u16::from_le_bytes([bytes[2], bytes[3]]), 0x07e0);
        unlock(&mut renderer.ngi_com.dx7, ngi, surface);
    }
    assert_eq!(
        renderer
            .ngi_texture_release_04(texture, "World3D.dll RVA 0x14411")
            .unwrap(),
        0
    );
    assert_eq!(
        renderer
            .ngi
            .as_deref()
            .unwrap()
            .heap
            .word(palette + PALETTE_REFS, 0),
        2
    );
    assert_eq!(renderer.ngi_font_release_04(font).unwrap(), 0);
    {
        let ngi = renderer.ngi.as_deref().unwrap();
        assert!(!ngi.heap.blocks.contains_key(&font));
        assert_eq!(ngi.lists.textures, 0);
        assert_eq!(ngi.heap.word(palette + PALETTE_REFS, 0), 1);
    }

    // World3D's palette Release unlinks the non-head object from the same list.
    assert_eq!(renderer.ngi_palette_release_04(palette).unwrap(), 0);
    {
        let ngi = renderer.ngi.as_deref().unwrap();
        assert!(!ngi.heap.blocks.contains_key(&palette));
        assert_eq!(ngi.lists.palettes, other);
        assert_eq!(ngi.heap.word(other + PALETTE_NEXT, 0), 0);
        assert_eq!(ngi.heap.word(other + PALETTE_REFS, 0), 1);
    }
    assert_eq!(renderer.ngi_palette_release_04(other).unwrap(), 0);
    assert_eq!(renderer.ngi_palette_list(), Some(0));
    assert!(!renderer
        .ngi
        .as_deref()
        .unwrap()
        .heap
        .blocks
        .contains_key(&other));
}
/// The system font on the GOG sys.lib and Textures.lib, through the
/// libraries' slots as World3D 0x134d0 makes them: ARIALTEX.TFT is entry 1
/// of sys.lib, Textures.lib's entry 1 (SKY1.0) has 0x20020 bytes, so the
/// flags are 0x00420020 (capture `==S58 ... a2=00420020`); the pixels are
/// at the entry + 0x1434 (`==F9B0 ... src` = view + 0x1184c), the Lock
/// answers a 128x128 4444 level of pitch 256 (`==F9B0_LOCK`, `==F9B0_PF`),
/// and the mip walk ends with 0x887600ff (`==F9B0_GAS`).
#[test]
#[ignore = "requires the GOG game files (FPARKAN_GOG_ROOT)"]
fn system_font_from_gog_sys_lib() {
    use fparkan_x87::ngi32::resfile::{
        data_11f80, entry_size_11f50, find_11e60, open_res_file_11a70,
    };
    use std::sync::Arc;

    let root = std::env::var("FPARKAN_GOG_ROOT").expect("FPARKAN_GOG_ROOT");
    let read = |name: &str| -> Arc<[u8]> {
        Arc::from(std::fs::read(std::path::Path::new(&root).join(name)).expect(name))
    };
    let (mut dx7, mut ngi) = started_textures();
    dx7.set_files(Arc::new(TestFiles(
        [
            (&b"sys.lib"[..], read("sys.lib")),
            (&b"Textures.lib"[..], read("Textures.lib")),
        ]
        .into_iter()
        .collect(),
    )));
    ngi.heap.map_module(
        0x1010_3918,
        Arc::from(&b"sys.lib\0pal.pal\0ARIALTEX.TFT\0\0\0\0Textures.lib\0"[..]),
    );
    let textures = open_res_file_11a70(&mut ngi.res_files, &mut ngi.heap, &mut dx7, 0x1010_3938);
    let library = open_res_file_11a70(&mut ngi.res_files, &mut ngi.heap, &mut dx7, 0x1010_3918);
    assert!(textures != 0 && library != 0);
    let view = ngi.heap.word(library + 8, 0);
    let palette_index = find_11e60(&mut ngi.documents, &ngi.heap, library, 0x1010_3920);
    let src = data_11f80(&mut ngi.documents, &ngi.heap, library, palette_index, 1);
    let pal = ngi.create_palette_3c(&mut dx7, ngi.world_renderer, src, 0x40_0000);
    let index = find_11e60(&mut ngi.documents, &ngi.heap, library, 0x1010_3928);
    assert_eq!(index, 1);
    let size = entry_size_11f50(&mut ngi.documents, &ngi.heap, textures, index);
    assert_eq!(size, 0x20020);
    let flags = size | 0x40_0000;
    assert_eq!(flags, 0x0042_0020);
    let data = data_11f80(&mut ngi.documents, &ngi.heap, library, index, 1);
    assert_eq!(data, view + 0x10418);
    assert_eq!(
        [0, 4, 8, 0xc, 0x10].map(|k| ngi.heap.word(data + k, 0)),
        [0x746e_6654, 8, 7, 0x3d80_0000, 1]
    );
    let font = ngi.create_font_58(&mut dx7, ngi.world_renderer, data, flags, pal);
    let t = ngi.heap.word(font + 4, 0);
    assert_eq!(ngi.heap.word(t + 0x48, 0), view + 0x1184c);
    assert_eq!(ngi.globals.hresult, 0x8876_00ff);
    let s = ngi.heap.word(t + 0x34, 0);
    let desc = lock(&mut dx7, &mut ngi, s);
    assert_eq!(desc[1], 0x0012_100f);
    assert_eq!((desc[2], desc[3], desc[4], desc[6]), (128, 128, 256, 1));
    assert_eq!(desc[19..26], [0x41, 0, 16, 0xf00, 0xf0, 0xf, 0xf000]);
    assert_eq!((desc[26], desc[27]), (0x0040_1808, 0x90));
    unlock(&mut dx7, &mut ngi, s);
    assert_eq!(ngi.font_slot_08(font, &[0x000f_ff0f; 6], &[0; 6]), font);
}

/// A lightmap entry of a synthetic LightMap.lib: the Texm header of a
/// `side` x `side` 565 texture of one level (header word 4 = 0x20, format
/// 0x235, as every GOG lightmap) and the texels (x * 0x101 + y * 0x3b).
fn lightmap_entry(side: u32) -> Vec<u8> {
    let mut entry = Vec::new();
    for word in [0x6d78_6554_u32, side, side, 1, 0x20, 0, 0, 0x235] {
        entry.extend(word.to_le_bytes());
    }
    for y in 0..side {
        for x in 0..side {
            entry.extend(((x * 0x101 + y * 0x3b) as u16).to_le_bytes());
        }
    }
    entry
}

/// Renderer slot +0x38 (0x7e10) on a lightmap entry at `src`, as World3D
/// 0x4cb0 calls it @0x4e24 with the flags entry size | 0x600000 and no
/// palette, and its checks: the texture object (vtable 0x100317dc, the
/// texture stage bit 21 at +0x18, the pixels at src + 0x20 in +0x48, the
/// 565 row 2), one record, the only logged outside call the operator
/// delete of 0xff85, GetAttachedSurface ending in DDERR_NOTFOUND, and the
/// 565 Lock description with every texel the source's (0xf730 raw copy).
/// Returns (texture, record, surface).
fn check_lightmap(dx7: &mut Dx7, ngi: &mut Ngi, src: u32, side: u32, flags: u32) -> [u32; 3] {
    use fparkan_x87::ngi32::texture_object::TEXTURE_VTABLE;

    let head = ngi.lists.textures;
    let calls = dx7.release_log.len();
    let t = ngi.create_texture_38(dx7, src, flags, 0);
    assert_ne!(t, 0);
    let word = |ngi: &Ngi, at: u32| ngi.heap.word(at, 0);
    let r = word(ngi, t + 0x24);
    let s = word(ngi, t + 0x34);
    let texture = [
        (0, TEXTURE_VTABLE),
        (4, 1),
        (8, 0),
        (0xc, 1),
        (0x10, src),
        (0x14, flags),
        (0x18, 1),
        (0x1c, head),
        (0x20, 0),
        (0x28, 0),
        (0x2c, ngi.world_renderer),
        (0x30, 0xffff_ffff),
        (0x38, 0x6d78_6554),
        (0x3c, side),
        (0x40, side),
        (0x44, 1),
        (0x48, src + 0x20),
        (0x4c, 0),
        (0x50, 0),
        (0x54, 0x235),
        (0x58, 2),
    ];
    for (offset, value) in texture {
        assert_eq!(word(ngi, t + offset), value, "texture +{offset:#x}");
    }
    assert_eq!(ngi.heap.byte(t + 0x5c, 0), 0);
    assert_eq!(ngi.heap.byte(t + 0x5d, 0), 0);
    assert_eq!(
        ngi.heap.blocks[&r],
        [0, 0, side, side, 0, 0x3f80_0000, 0, 0x3f80_0000]
    );
    assert_eq!(ngi.globals.hresult, 0x8876_00ff);
    assert_eq!(dx7.release_log[calls..], [[2, 0, 0, 0]]);
    assert!(dx7.live_objects().contains(&(s, 1)));
    assert_eq!(ngi.lists.textures, t);

    let desc = lock(dx7, ngi, s);
    assert_eq!(desc[1], 0x0012_100f);
    assert_eq!(
        (desc[2], desc[3], desc[4], desc[6]),
        (side, side, side * 2, 1)
    );
    assert_eq!(desc[19..26], [0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0]);
    assert_eq!((desc[26], desc[27], desc[30]), (0x0040_1808, 0x90, 1));
    let bytes = (side * side * 2) as usize;
    let texels = ngi.heap.bytes(src + 0x20, 0)[..bytes].to_vec();
    assert_eq!(ngi.heap.bytes(desc[9], 0)[..bytes], texels[..]);
    unlock(dx7, ngi, s);
    // The level as the Vulkan image reads it: 0xf9b0's Unlock and this one.
    let (stored, attached, words, unlocks) = dx7.texture_level(s).expect("unlocked level");
    assert_eq!((stored, attached, unlocks), (desc, None, 2));
    assert_eq!(
        words
            .iter()
            .flat_map(|word| word.to_le_bytes())
            .collect::<Vec<_>>(),
        texels
    );
    [t, r, s]
}

/// The lightmaps of World3D 0x4cb0 on the started renderer, on a synthetic
/// LightMap.lib view: a 256x256 entry (flags 0x00620020, the AutoDemo
/// shape) at an offset 2 mod 4 (unaligned header reads), then a 128x128
/// one (0x00608020) that goes to the head of the texture list before it;
/// each texture's Release 0x10120 (World3D 0x2d10 @0x2e66) logs the
/// surface's Release @0xf526, the records' and the object's operator
/// delete, and gives the list head back.
#[test]
fn lightmap_from_a_file_view() {
    use fparkan_x87::ngi32::texture_object::release_heap;
    use std::sync::Arc;

    let (mut dx7, mut ngi) = started_textures();
    let mut file = vec![0; 0x12];
    let big = file.len() as u32;
    file.extend(lightmap_entry(256));
    file.extend([0; 2]);
    let small = file.len() as u32;
    file.extend(lightmap_entry(128));
    let view = 0x4000_0000;
    ngi.heap.map_view(view, Arc::from(file));
    assert_eq!(ngi.lists.textures, 0);

    let [t1, r1, s1] = check_lightmap(&mut dx7, &mut ngi, view + big, 256, 0x0062_0020);
    let [t2, r2, s2] = check_lightmap(&mut dx7, &mut ngi, view + small, 128, 0x0060_8020);
    assert_eq!(ngi.heap.word(t2 + 0x1c, 0), t1);

    let calls = dx7.release_log.len();
    assert_eq!(release_heap(&mut ngi.lists, &mut ngi.heap, &mut dx7, t2), 0);
    assert_eq!(
        dx7.release_log[calls..],
        [[7, s2, 0, 0], [2, r2, 0, 0], [2, t2, 0, 0]]
    );
    assert_eq!(ngi.lists.textures, t1);
    assert!(dx7.live_objects().iter().all(|&(handle, _)| handle != s2));
    assert!(dx7.texture_level(s2).is_none());

    let calls = dx7.release_log.len();
    assert_eq!(release_heap(&mut ngi.lists, &mut ngi.heap, &mut dx7, t1), 0);
    assert_eq!(
        dx7.release_log[calls..],
        [[7, s1, 0, 0], [2, r1, 0, 0], [2, t1, 0, 0]]
    );
    assert_eq!(ngi.lists.textures, 0);
    assert!(dx7.live_objects().iter().all(|&(handle, _)| handle != s1));
    for block in [t1, r1, t2, r2] {
        assert!(!ngi.heap.blocks.contains_key(&block));
    }
}

/// The two AutoDemo lightmaps on the GOG LightMap.lib through the library's
/// slots as World3D 0x4cb0 makes them (find @0x4cc6, size @0x4d03, data
/// @0x4e19, renderer slot +0x38 @0x4e24): fr_l_plant_00.0 is entry 23 at
/// view + 0x2682f0 and fr_l_gener_00.0 entry 14 at view + 0x1781d0 (capture
/// run A: `==F9B0 ... src=0abc8310` for view 0x0a960000), both 0x20020
/// bytes, flags 0x00620020; the surface holds the file's texels.
/// SHA-256 of the 0x20000 texel bytes (outside the test): plant
/// 2d2af547ecdb3f1a..., gener 14bfe9b4c814d06e...
#[test]
#[ignore = "requires the GOG game files (FPARKAN_GOG_ROOT)"]
fn lightmaps_from_gog_lightmap_lib() {
    use fparkan_x87::ngi32::resfile::{
        data_11f80, entry_size_11f50, find_11e60, open_res_file_11a70,
    };
    use std::sync::Arc;

    let root = std::env::var("FPARKAN_GOG_ROOT").expect("FPARKAN_GOG_ROOT");
    let file: Arc<[u8]> = Arc::from(
        std::fs::read(std::path::Path::new(&root).join("LightMap.lib")).expect("LightMap.lib"),
    );
    let (mut dx7, mut ngi) = started_textures();
    dx7.set_files(Arc::new(TestFiles(
        [(&b"LightMap.lib"[..], Arc::clone(&file))]
            .into_iter()
            .collect(),
    )));
    ngi.heap.map_module(
        0x1010_3958,
        Arc::from(&b"LightMap.lib\0fr_l_plant_00.0\0fr_l_gener_00.0\0"[..]),
    );
    let library = open_res_file_11a70(&mut ngi.res_files, &mut ngi.heap, &mut dx7, 0x1010_3958);
    assert_ne!(library, 0);
    let view = ngi.heap.word(library + 8, 0);
    for (name, entry, offset, corners) in [
        (0x1010_3965, 23, 0x2682f0, [0x2104, 0x2104, 0xfc23, 0]),
        (0x1010_3975, 14, 0x1781d0, [0x3186, 0x3186, 0, 0]),
    ] {
        let index = find_11e60(&mut ngi.documents, &ngi.heap, library, name);
        assert_eq!(index, entry);
        let size = entry_size_11f50(&mut ngi.documents, &ngi.heap, library, index);
        assert_eq!(size, 0x20020);
        let data = data_11f80(&mut ngi.documents, &ngi.heap, library, index, 1);
        assert_eq!(data, view + offset);
        let flags = size | 0x20_0000 | 0x40_0000;
        assert_eq!(flags, 0x0062_0020);
        let [t, _, s] = check_lightmap(&mut dx7, &mut ngi, data, 256, flags);
        assert_eq!(ngi.heap.word(t + 0x48, 0), view + offset + 0x20);
        let (_, _, words, _) = dx7.texture_level(s).expect("unlocked level");
        let texel = |x: usize, y: usize| (words[(y * 256 + x) / 2] >> (16 * (x % 2))) as u16;
        assert_eq!(
            [texel(0, 0), texel(1, 0), texel(128, 128), texel(255, 255)],
            corners
        );
        let start = offset as usize + 0x20;
        assert_eq!(
            words
                .iter()
                .flat_map(|word| word.to_le_bytes())
                .collect::<Vec<_>>(),
            file[start..start + 0x20000]
        );
    }
}

/// A Texm entry as Textures.lib holds it: the header (word 4 = 0x20, the
/// flags word 0), the 0x400-byte palette of an indexed format, `mips`
/// levels of `bpp`-byte texels `texel(level, x, y)`, and the Page chunk
/// of `page` rows (x, w, y, h).
fn texm_entry(
    side: u32,
    mips: u32,
    format: u32,
    bpp: usize,
    palette: Option<&[u8]>,
    texel: impl Fn(u32, u32, u32) -> u32,
    page: Option<&[[i16; 4]]>,
) -> Vec<u8> {
    let mut entry = Vec::new();
    for word in [0x6d78_6554_u32, side, side, mips, 0x20, 0, 0, format] {
        entry.extend(word.to_le_bytes());
    }
    if let Some(palette) = palette {
        assert_eq!(palette.len(), 0x400);
        entry.extend(palette);
    }
    for level in 0..mips {
        let side = side >> level;
        for y in 0..side {
            for x in 0..side {
                entry.extend(&texel(level, x, y).to_le_bytes()[..bpp]);
            }
        }
    }
    if let Some(rows) = page {
        entry.extend(0x6567_6150_u32.to_le_bytes());
        entry.extend((rows.len() as u32).to_le_bytes());
        for field in rows.iter().flatten() {
            entry.extend(field.to_le_bytes());
        }
    }
    entry
}

/// The texels 0xf9b0 stores for the first `levels` levels of a square
/// `bpp`-byte source at `pixels`: each row of each level through `convert`
/// (source row bytes -> 16-bit texels).
fn converted_levels(
    pixels: &[u8],
    side: u32,
    levels: u32,
    bpp: usize,
    convert: impl Fn(&[u8]) -> Vec<u16>,
) -> Vec<Vec<u16>> {
    let mut at = 0;
    (0..levels)
        .map(|level| {
            let side = (side >> level) as usize;
            let mut texels = Vec::new();
            for _ in 0..side {
                texels.extend(convert(&pixels[at..at + side * bpp]));
                at += side * bpp;
            }
            texels
        })
        .collect()
}

fn pixels_32(row: &[u8]) -> Vec<u32> {
    row.as_chunks::<4>()
        .0
        .iter()
        .map(|&b| u32::from_le_bytes(b))
        .collect()
}

/// 0x5cc0 on one source row of 8888 or 888 pixels.
fn row_565(row: &[u8]) -> Vec<u16> {
    let mut texels = vec![0; row.len() / 4];
    fparkan_x87::ngi32::texel::rows_565_5cc0(&mut texels, &pixels_32(row), row.len() as u32, 0);
    texels
}

/// 0x5930 on one source row of 8888 pixels.
fn row_4444(row: &[u8]) -> Vec<u16> {
    let mut texels = vec![0; row.len() / 4];
    fparkan_x87::ngi32::texel::rows_4444_5930(&mut texels, &pixels_32(row), row.len() as u32, 0);
    texels
}

/// 0xf730 on one source row of 16-bit texels.
fn row_raw(row: &[u8]) -> Vec<u16> {
    row.as_chunks::<2>()
        .0
        .iter()
        .map(|&b| u16::from_le_bytes(b))
        .collect()
}

/// Renderer slot +0x38 (0x7e10) on a wear texture's Texm entry at `src`,
/// as World3D 0x4b10 calls it @0x4c8b with the flags `[0x10795110]` | entry
/// size | EDX | 0x400000 and no palette, and its checks: the texture
/// object's format row (+0x58), alpha byte (+0x5c), Page byte (+0x5d) and
/// level count (+0xc), the records, GetAttachedSurface ending in
/// DDERR_NOTFOUND, and every level of the surface chain: size, pitch,
/// remaining level count, pixel format, the 0xf9b0 Unlock and every texel.
/// Returns (texture, records, top surface).
#[allow(clippy::too_many_arguments)]
fn check_wear_texture(
    dx7: &mut Dx7,
    ngi: &mut Ngi,
    src: u32,
    flags: u32,
    side: u32,
    row: u32,
    records: &[[u32; 8]],
    texels: &[Vec<u16>],
) -> [u32; 3] {
    use fparkan_x87::ngi32::texture_object::TEXTURE_VTABLE;

    let head = ngi.lists.textures;
    let t = ngi.create_texture_38(dx7, src, flags, 0);
    assert_ne!(t, 0);
    let word = |ngi: &Ngi, at: u32| ngi.heap.word(at, 0);
    let levels = texels.len() as u32;
    let pages = records.len() as u32 - 1;
    for (offset, value) in [
        (0, TEXTURE_VTABLE),
        (4, 1),
        (8, 0),
        (0xc, levels),
        (0x10, src),
        (0x14, flags),
        (0x18, (flags >> 21) & 1),
        (0x1c, head),
        (0x20, 0),
        (0x28, pages),
        (0x2c, ngi.world_renderer),
        (0x30, 0xffff_ffff),
        (0x3c, side),
        (0x40, side),
        (0x58, row),
    ] {
        assert_eq!(word(ngi, t + offset), value, "texture +{offset:#x}");
    }
    // Row 2 is 565, row 4 is 4444 with the alpha byte.
    let format = profile::TEXTURE_FORMATS[if row == 4 { PF_4444 } else { PF_565 }];
    assert_eq!(ngi.heap.byte(t + 0x5c, 0), u8::from(row == 4));
    assert_eq!(ngi.heap.byte(t + 0x5d, 0), u8::from(pages != 0));
    let r = word(ngi, t + 0x24);
    assert_eq!(ngi.heap.blocks[&r], records.concat());
    assert_eq!(ngi.globals.hresult, 0x8876_00ff);
    assert_eq!(ngi.lists.textures, t);

    let top = word(ngi, t + 0x34);
    let mut surface = Some(top);
    for (level, expected) in texels.iter().enumerate() {
        let s = surface.unwrap_or_else(|| panic!("level {level} is not attached"));
        let (desc, attached, words, unlocks) = dx7.texture_level(s).expect("unlocked level");
        let side = side >> level;
        assert_eq!(
            (desc[2], desc[3], desc[4], desc[6]),
            (side, side, side * 2, levels - level as u32),
            "level {level}"
        );
        assert_eq!(desc[18..26], format, "level {level}");
        assert_eq!(
            desc[27],
            if level == 0 { 0x90 } else { 0x10090 },
            "level {level}"
        );
        assert_eq!(unlocks, 1, "level {level}");
        assert_eq!(expected.len() as u32, side * side);
        let stored: Vec<u16> = words
            .iter()
            .flat_map(|word| [*word as u16, (*word >> 16) as u16])
            .collect();
        assert_eq!(stored, *expected, "level {level}");
        surface = attached;
    }
    assert_eq!(surface, None, "a level below the last one");
    [t, r, top]
}

/// The whole-surface record of a `side` x `side` texture.
fn base_record(side: u32) -> [u32; 8] {
    [0, 0, side, side, 0, 0x3f80_0000, 0, 0x3f80_0000]
}

/// The textures of World3D 0x4b10 on the started renderer, on synthetic
/// Textures.lib entries in a file view, one per shape the GOG object wears
/// take through 0xfb30 with `[0x10795110]` = 0: 8888 with EDX 0x80000 (565,
/// 0x5cc0) and without (4444 with alpha, 0x5930), 4444 with a Page chunk
/// (raw copy, the heap records), paletted 16x16 (565 through the palette
/// table of 0xf620), 565 (raw copy) and 888 (565, 0x5cc0). A chain ends at
/// the 8x8 level (0x10290), whatever the entry holds below it.
#[test]
fn wear_textures_from_a_file_view() {
    use fparkan_x87::ngi32::texel::pal_565_5c90;
    use fparkan_x87::ngi32::texture_object::release_heap;
    use std::sync::Arc;

    let (mut dx7, mut ngi) = started_textures();
    let before = dx7.live_objects().len();
    let pixel = |level: u32, x: u32, y: u32| {
        if (level, x, y) == (0, 0, 0) {
            return 0x80ff_8040;
        }
        (x.wrapping_mul(0x0101_0d05) ^ y.wrapping_mul(0x0703_0b11))
            .wrapping_add(level.wrapping_mul(0x1357_9bdf))
            .rotate_left(x + y)
    };
    let mut palette = Vec::new();
    for i in 0..0x100_u32 {
        palette.extend([(i * 7) as u8, (i * 13 + 5) as u8, (255 - i) as u8, 0xff]);
    }
    palette[4..8].copy_from_slice(&[0x10, 0x20, 0xf8, 0x33]);
    let rows = [[0, 64, 0, 64], [64, 32, 32, 16]];
    let entries = [
        texm_entry(64, 5, 0x22b8, 4, None, pixel, None),
        texm_entry(128, 1, 0x115c, 2, None, pixel, Some(&rows)),
        texm_entry(16, 1, 0, 1, Some(&palette), |_, x, y| x + y * 16, None),
        texm_entry(256, 7, 0x235, 2, None, pixel, None),
        texm_entry(64, 5, 0x378, 4, None, pixel, None),
    ];
    assert_eq!(
        entries.each_ref().map(Vec::len),
        [0x5560, 0x8038, 0x520, 0x2_aac0, 0x5560]
    );
    // Entry offsets of every residue mod 4 (unaligned header reads).
    let mut file = vec![0; 0x11];
    let mut offsets = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        offsets.push(file.len() as u32);
        file.extend(entry);
        file.extend(vec![0; 5 + index]);
    }
    let view = 0x4000_0000;
    ngi.heap.map_view(view, Arc::from(file));
    assert_eq!(ngi.lists.textures, 0);
    let mut made = Vec::new();

    // 8888, EDX 0x80000: 565, four levels (64, 32, 16, 8) of five.
    let expected = converted_levels(&entries[0][0x20..], 64, 4, 4, row_565);
    assert_eq!(expected[0][0], 0xfc08);
    made.push(check_wear_texture(
        &mut dx7,
        &mut ngi,
        view + offsets[0],
        0x0048_5560,
        64,
        2,
        &[base_record(64)],
        &expected,
    ));

    // The same entry, EDX 0: 4444 with the alpha byte.
    let expected = converted_levels(&entries[0][0x20..], 64, 4, 4, row_4444);
    assert_eq!(expected[0][0], 0x8f84);
    made.push(check_wear_texture(
        &mut dx7,
        &mut ngi,
        view + offsets[0],
        0x0040_5560,
        64,
        4,
        &[base_record(64)],
        &expected,
    ));

    // 4444 with a Page chunk of two rects: the raw copy and three records
    // (x0, y0, x1, y1, U, dU, V, dV).
    let expected = converted_levels(&entries[1][0x20..], 128, 1, 2, row_raw);
    assert_eq!(expected[0][0], 0x8040);
    let [_, r, _] = check_wear_texture(
        &mut dx7,
        &mut ngi,
        view + offsets[1],
        0x0040_8038,
        128,
        4,
        &[
            base_record(128),
            [0, 0, 64, 64, 0, 0.5_f32.to_bits(), 0, 0.5_f32.to_bits()],
            [
                64,
                32,
                96,
                48,
                0.5_f32.to_bits(),
                0.25_f32.to_bits(),
                0.25_f32.to_bits(),
                0.125_f32.to_bits(),
            ],
        ],
        &expected,
    );
    // The record World3D's consumers read for page 1 (0x101c0 after
    // 0x101d0): the table + 1 * 0x20 + 0x30.
    assert_eq!(
        [0, 4, 8, 0xc].map(|k| ngi.heap.word(r + 0x20 + 0x30 + k, 0)),
        [0.5_f32, 0.25, 0.25, 0.125].map(f32::to_bits)
    );
    made.push([ngi.lists.textures, r, 0]);

    // Paletted 16x16 (DEFAULT.0's shape): 565 through the palette, whose
    // file bytes are blue, green, red.
    let expected = converted_levels(&entries[2][0x420..], 16, 1, 1, |row| {
        row.iter()
            .map(|&index| {
                let at = usize::from(index) * 4;
                pal_565_5c90(u32::from_le_bytes([
                    palette[at + 2],
                    palette[at + 1],
                    palette[at],
                    0,
                ])) as u16
            })
            .collect()
    });
    assert_eq!(expected[0][1], 0xf902);
    made.push(check_wear_texture(
        &mut dx7,
        &mut ngi,
        view + offsets[2],
        0x0040_0520,
        16,
        2,
        &[base_record(16)],
        &expected,
    ));

    // 565, seven levels in the entry: the raw copy of six (256 .. 8).
    let expected = converted_levels(&entries[3][0x20..], 256, 6, 2, row_raw);
    made.push(check_wear_texture(
        &mut dx7,
        &mut ngi,
        view + offsets[3],
        0x0042_aac0,
        256,
        2,
        &[base_record(256)],
        &expected,
    ));

    // 888 (four bytes a pixel): 565 without the alpha row, EDX 0 too.
    let expected = converted_levels(&entries[4][0x20..], 64, 4, 4, row_565);
    assert_eq!(expected[0][0], 0xfc08);
    made.push(check_wear_texture(
        &mut dx7,
        &mut ngi,
        view + offsets[4],
        0x0040_5560,
        64,
        2,
        &[base_record(64)],
        &expected,
    ));

    // 1 + 1 + 1 + 1 + 6 + 4 + 4 + 4 levels are alive, each once.
    assert_eq!(dx7.live_objects().len(), before + 20);
    // The close loop's Releases (World3D 0x14411), newest first here.
    for [t, r, _] in made.into_iter().rev() {
        assert_eq!(release_heap(&mut ngi.lists, &mut ngi.heap, &mut dx7, t), 0);
        assert!(!ngi.heap.blocks.contains_key(&t) && !ngi.heap.blocks.contains_key(&r));
    }
    assert_eq!(ngi.lists.textures, 0);
    assert_eq!(dx7.live_objects().len(), before);
}

/// Wear textures on the GOG Textures.lib through the library's slots as
/// World3D 0x4b10 makes them (find @0x4b2c, size @0x4c5b, data @0x4c80,
/// renderer slot +0x38 @0x4c8b), with the flags of capture-20261220-181108
/// (`[0x10795110]` = 0): PLT_02.0 (128x128 8888, EDX 0x80000: 565, five
/// levels), PG27.0 (256x256 8888 with a Page chunk of 12 rects, 565, six
/// levels), DEFAULT.0 (paletted 16x16, 565), SUN4.0 of fr_b_bunker.wea
/// (256x256 4444 with a Page chunk of 6 rects, raw copy) and NE_SP2.0 of
/// FR_L_MTP.WEA (64x64 8888, EDX 0: 4444, four levels). Every level's
/// texels are the converter's on the file's bytes; a Page record is the
/// rect over the side (a power of two, so the x87 quotient is exact).
#[test]
#[ignore = "requires the GOG game files (FPARKAN_GOG_ROOT)"]
fn wear_textures_from_gog_textures_lib() {
    use fparkan_x87::ngi32::resfile::{
        data_11f80, entry_size_11f50, find_11e60, open_res_file_11a70,
    };
    use fparkan_x87::ngi32::texel::pal_565_5c90;
    use std::sync::Arc;

    let root = std::env::var("FPARKAN_GOG_ROOT").expect("FPARKAN_GOG_ROOT");
    let file: Arc<[u8]> = Arc::from(
        std::fs::read(std::path::Path::new(&root).join("Textures.lib")).expect("Textures.lib"),
    );
    let (mut dx7, mut ngi) = started_textures();
    dx7.set_files(Arc::new(TestFiles(
        [(&b"Textures.lib"[..], Arc::clone(&file))]
            .into_iter()
            .collect(),
    )));
    let names = 0x1010_3958;
    ngi.heap.map_module(
        names,
        Arc::from(&b"Textures.lib\0PLT_02.0\0PG27.0\0DEFAULT.0\0SUN4.0\0NE_SP2.0\0"[..]),
    );
    let library = open_res_file_11a70(&mut ngi.res_files, &mut ngi.heap, &mut dx7, names);
    assert_ne!(library, 0);
    let view = ngi.heap.word(library + 8, 0);
    // (name offset, entry, EDX, flags, side, mips, format, row, levels,
    // Page rects)
    for (name, entry, edx, flags, side, mips, format, row, levels, rects) in [
        (13, 150, 0x8_0000, 0x0049_5560, 128, 6, 0x22b8, 2, 5, 0),
        (22, 269, 0x8_0000, 0x004d_55c8, 256, 7, 0x22b8, 2, 6, 12),
        (29, 23, 0, 0x0040_0520, 16, 1, 0, 2, 1, 0),
        (39, 50, 0, 0x0042_0058, 256, 1, 0x115c, 4, 1, 6),
        (46, 349, 0, 0x0040_5560, 64, 5, 0x22b8, 4, 4, 0_usize),
    ] {
        let index = find_11e60(&mut ngi.documents, &ngi.heap, library, names + name);
        assert_eq!(index, entry);
        let size = entry_size_11f50(&mut ngi.documents, &ngi.heap, library, index);
        assert_eq!(size | edx | 0x40_0000, flags);
        let data = data_11f80(&mut ngi.documents, &ngi.heap, library, index, 1);
        let at = (data - view) as usize;
        let header: Vec<u32> = file[at..at + 0x20]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&b| u32::from_le_bytes(b))
            .collect();
        assert_eq!(
            [header[0], header[1], header[2], header[3], header[7]],
            [0x6d78_6554, side, side, mips, format]
        );
        let (bpp, pixels) = match format {
            0 => (1, at + 0x420),
            0x22b8 => (4, at + 0x20),
            _ => (2, at + 0x20),
        };
        let chain: usize = (0..mips)
            .map(|k| ((side >> k) * (side >> k)) as usize)
            .sum();
        let end = pixels + chain * bpp;
        let mut records = vec![base_record(side)];
        if rects != 0 {
            assert_eq!(file[end..end + 4], *b"Page");
            assert_eq!(file[end + 4..end + 8], (rects as u32).to_le_bytes());
            assert_eq!(end + 8 + rects * 8, at + size as usize);
            for rect in file[end + 8..end + 8 + rects * 8].as_chunks::<8>().0 {
                let [x, w, y, h] =
                    [0, 2, 4, 6].map(|k| i32::from(i16::from_le_bytes([rect[k], rect[k + 1]])));
                let part = |value: i32| (value as f32 / side as f32).to_bits();
                records.push([
                    x as u32,
                    y as u32,
                    (x + w) as u32,
                    (y + h) as u32,
                    part(x),
                    part(w),
                    part(y),
                    part(h),
                ]);
            }
        } else {
            assert_eq!(end, at + size as usize);
        }
        let palette = &file[at + 0x20..at + 0x420];
        let expected = converted_levels(&file[pixels..end], side, levels, bpp, |source| {
            match (format, row) {
                (0, _) => source
                    .iter()
                    .map(|&index| {
                        let at = usize::from(index) * 4;
                        pal_565_5c90(u32::from_le_bytes([
                            palette[at + 2],
                            palette[at + 1],
                            palette[at],
                            0,
                        ])) as u16
                    })
                    .collect(),
                (0x22b8, 2) => row_565(source),
                (0x22b8, _) => row_4444(source),
                _ => row_raw(source),
            }
        });
        let [t, _, _] = check_wear_texture(
            &mut dx7, &mut ngi, data, flags, side, row, &records, &expected,
        );
        assert_eq!(ngi.heap.word(t + 0x48, 0), view + (pixels as u32));
        assert_eq!(ngi.heap.word(t + 0x44, 0), mips);
        assert_eq!(ngi.heap.word(t + 0x54, 0), format);
    }
}

/// The land and sky wear shapes of World3D 0x4b10 that the object wears do
/// not have, on the started renderer and synthetic Textures.lib entries
/// (spec S4b, section 2.2): 565 256x256 with one level (NEBULA_0.0's shape,
/// raw copy), 4444 256x256 with one level and a Page chunk of 26 rects
/// (EFFECT6.0's shape, 27 heap records), 8888 with EDX 0x200000 (STAR0.0's
/// shape: 4444, the same texels as without the flag, the texture stage bit
/// 21 at +0x18), paletted 64x64 (WATER0.0's shape, 565 through the palette)
/// and 8888 16x16 with three levels (TOK51.0's shape: 4444, two levels down
/// to 8x8).
#[test]
fn land_and_sky_wear_textures_from_a_file_view() {
    use fparkan_x87::ngi32::texel::pal_565_5c90;
    use fparkan_x87::ngi32::texture_object::release_heap;
    use std::sync::Arc;

    let (mut dx7, mut ngi) = started_textures();
    let before = dx7.live_objects().len();
    let pixel = |level: u32, x: u32, y: u32| {
        (x.wrapping_mul(0x0301_0b07) ^ y.wrapping_mul(0x0b05_0d13))
            .wrapping_add(level.wrapping_mul(0x2468_ace1))
            .rotate_left(x ^ y)
    };
    let mut palette = Vec::new();
    for i in 0..0x100_u32 {
        palette.extend([
            (i * 11) as u8,
            (i * 3 + 7) as u8,
            (200_u32.wrapping_sub(i)) as u8,
            0xff,
        ]);
    }
    let rects: Vec<[i16; 4]> = (0..26)
        .map(|i| [(i % 8) * 32, 32, (i / 8) * 32, 32 + (i % 2) * 16])
        .collect();
    let entries = [
        texm_entry(256, 1, 0x235, 2, None, pixel, None),
        texm_entry(256, 1, 0x115c, 2, None, pixel, Some(&rects)),
        texm_entry(256, 7, 0x22b8, 4, None, pixel, None),
        texm_entry(
            64,
            1,
            0,
            1,
            Some(&palette),
            |_, x, y| (x * 3 + y * 5) & 0xff,
            None,
        ),
        texm_entry(16, 3, 0x22b8, 4, None, pixel, None),
    ];
    assert_eq!(
        entries.each_ref().map(Vec::len),
        [0x2_0020, 0x2_00f8, 0x5_5560, 0x1420, 0x560]
    );
    let mut file = vec![0; 0x13];
    let mut offsets = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        offsets.push(file.len() as u32);
        file.extend(entry);
        file.extend(vec![0; 3 + index]);
    }
    let view = 0x4000_0000;
    ngi.heap.map_view(view, Arc::from(file));
    let mut made = Vec::new();

    // 565, one level: the raw copy.
    let expected = converted_levels(&entries[0][0x20..], 256, 1, 2, row_raw);
    made.push(check_wear_texture(
        &mut dx7,
        &mut ngi,
        view + offsets[0],
        0x0042_0020,
        256,
        2,
        &[base_record(256)],
        &expected,
    ));

    // 4444, one level, a Page chunk of 26 rects: the raw copy, 27 records.
    let expected = converted_levels(&entries[1][0x20..], 256, 1, 2, row_raw);
    let part = |value: i16| (f32::from(value) / 256.0).to_bits();
    let mut records = vec![base_record(256)];
    for &[x, w, y, h] in &rects {
        records.push([
            x as u32,
            y as u32,
            (x + w) as u32,
            (y + h) as u32,
            part(x),
            part(w),
            part(y),
            part(h),
        ]);
    }
    assert_eq!(records.len(), 27);
    made.push(check_wear_texture(
        &mut dx7,
        &mut ngi,
        view + offsets[1],
        0x0042_00f8,
        256,
        4,
        &records,
        &expected,
    ));

    // 8888 with EDX 0x200000 and without: 4444, six levels (256 .. 8), the
    // same texels.
    let expected = converted_levels(&entries[2][0x20..], 256, 6, 4, row_4444);
    for flags in [0x0065_5560, 0x0045_5560] {
        made.push(check_wear_texture(
            &mut dx7,
            &mut ngi,
            view + offsets[2],
            flags,
            256,
            4,
            &[base_record(256)],
            &expected,
        ));
    }

    // Paletted 64x64: 565 through the palette (file bytes blue, green, red).
    let expected = converted_levels(&entries[3][0x420..], 64, 1, 1, |row| {
        row.iter()
            .map(|&index| {
                let at = usize::from(index) * 4;
                pal_565_5c90(u32::from_le_bytes([
                    palette[at + 2],
                    palette[at + 1],
                    palette[at],
                    0,
                ])) as u16
            })
            .collect()
    });
    made.push(check_wear_texture(
        &mut dx7,
        &mut ngi,
        view + offsets[3],
        0x0040_1420,
        64,
        2,
        &[base_record(64)],
        &expected,
    ));

    // 8888 16x16, three levels in the entry: 4444, two levels (16, 8).
    let expected = converted_levels(&entries[4][0x20..], 16, 2, 4, row_4444);
    made.push(check_wear_texture(
        &mut dx7,
        &mut ngi,
        view + offsets[4],
        0x0040_0560,
        16,
        4,
        &[base_record(16)],
        &expected,
    ));

    // 1 + 1 + 6 + 6 + 1 + 2 levels are alive, each once.
    assert_eq!(dx7.live_objects().len(), before + 17);
    for [t, _, _] in made.into_iter().rev() {
        assert_eq!(release_heap(&mut ngi.lists, &mut ngi.heap, &mut dx7, t), 0);
    }
    assert_eq!(ngi.lists.textures, 0);
    assert_eq!(dx7.live_objects().len(), before);
}

/// Land and sky wear textures on the GOG Textures.lib through the library's
/// slots as World3D 0x4b10 makes them, with the EDX of their wears (spec
/// S4b, section 2.2) and, where AutoDemo creates them, the flags of
/// capture-20261220-181108 (n = 57, 58, 70, 71, 74, 75): L04.0 (565, raw,
/// six levels), L04M.0 (888: 565, six levels), WATER0.0 (paletted 64x64:
/// 565), NEBULA_0.0 (565, one level), STAR0.0 (8888 with EDX 0x200000:
/// 4444, six levels), SUN.0 (8888 with a Page chunk of 4: 4444, six
/// levels), EFFECT6.0 (4444 with a Page chunk of 26, one level) and TOK51.0
/// (8888 16x16: 4444, two levels). Every level's texels are the converter's
/// on the file's bytes, from the first level to the last.
#[test]
#[ignore = "requires the GOG game files (FPARKAN_GOG_ROOT)"]
fn land_and_sky_wear_textures_from_gog_textures_lib() {
    use fparkan_x87::ngi32::resfile::{
        data_11f80, entry_size_11f50, find_11e60, open_res_file_11a70,
    };
    use fparkan_x87::ngi32::texel::pal_565_5c90;
    use std::sync::Arc;

    let root = std::env::var("FPARKAN_GOG_ROOT").expect("FPARKAN_GOG_ROOT");
    let file: Arc<[u8]> = Arc::from(
        std::fs::read(std::path::Path::new(&root).join("Textures.lib")).expect("Textures.lib"),
    );
    let (mut dx7, mut ngi) = started_textures();
    dx7.set_files(Arc::new(TestFiles(
        [(&b"Textures.lib"[..], Arc::clone(&file))]
            .into_iter()
            .collect(),
    )));
    let strings: &[u8] =
        b"Textures.lib\0L04.0\0L04M.0\0WATER0.0\0NEBULA_0.0\0STAR0.0\0SUN.0\0EFFECT6.0\0TOK51.0\0";
    let names = 0x1010_3958;
    ngi.heap.map_module(names, Arc::from(strings));
    let library = open_res_file_11a70(&mut ngi.res_files, &mut ngi.heap, &mut dx7, names);
    assert_ne!(library, 0);
    let view = ngi.heap.word(library + 8, 0);
    let name_at = |name: &str| {
        strings
            .windows(name.len() + 1)
            .position(|window| window[..name.len()] == *name.as_bytes() && window[name.len()] == 0)
            .expect("name") as u32
    };
    // (name, EDX, captured flags or 0, side, mips, format, row, levels,
    // Page rects)
    for (name, edx, captured, side, mips, format, row, levels, rects) in [
        ("L04.0", 0, 0x0042_aac0, 256, 7, 0x235, 2, 6, 0),
        ("L04M.0", 0, 0x0045_5560, 256, 7, 0x378, 2, 6, 0),
        ("WATER0.0", 0, 0, 64, 1, 0, 2, 1, 0),
        ("NEBULA_0.0", 0, 0x0042_0020, 256, 1, 0x235, 2, 1, 0),
        ("STAR0.0", 0x20_0000, 0x0065_5560, 256, 7, 0x22b8, 4, 6, 0),
        ("SUN.0", 0, 0x0045_5588, 256, 7, 0x22b8, 4, 6, 4),
        ("EFFECT6.0", 0, 0x0042_00f8, 256, 1, 0x115c, 4, 1, 26),
        ("TOK51.0", 0, 0, 16, 3, 0x22b8, 4, 2, 0_usize),
    ] {
        let index = find_11e60(
            &mut ngi.documents,
            &ngi.heap,
            library,
            names + name_at(name),
        );
        assert!((index as i32) >= 0, "{name}");
        let size = entry_size_11f50(&mut ngi.documents, &ngi.heap, library, index);
        let flags = size | edx | 0x40_0000;
        if captured != 0 {
            assert_eq!(flags, captured, "{name}");
        }
        let data = data_11f80(&mut ngi.documents, &ngi.heap, library, index, 1);
        let at = (data - view) as usize;
        let header: Vec<u32> = file[at..at + 0x20]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&b| u32::from_le_bytes(b))
            .collect();
        assert_eq!(
            [header[0], header[1], header[2], header[3], header[7]],
            [0x6d78_6554, side, side, mips, format],
            "{name}"
        );
        let (bpp, pixels) = match format {
            0 => (1, at + 0x420),
            0x22b8 | 0x378 => (4, at + 0x20),
            _ => (2, at + 0x20),
        };
        let chain: usize = (0..mips)
            .map(|k| ((side >> k) * (side >> k)) as usize)
            .sum();
        let end = pixels + chain * bpp;
        let mut records = vec![base_record(side)];
        if rects != 0 {
            assert_eq!(file[end..end + 4], *b"Page", "{name}");
            assert_eq!(file[end + 4..end + 8], (rects as u32).to_le_bytes());
            assert_eq!(end + 8 + rects * 8, at + size as usize);
            for rect in file[end + 8..end + 8 + rects * 8].as_chunks::<8>().0 {
                let [x, w, y, h] =
                    [0, 2, 4, 6].map(|k| i32::from(i16::from_le_bytes([rect[k], rect[k + 1]])));
                let part = |value: i32| (value as f32 / side as f32).to_bits();
                records.push([
                    x as u32,
                    y as u32,
                    (x + w) as u32,
                    (y + h) as u32,
                    part(x),
                    part(w),
                    part(y),
                    part(h),
                ]);
            }
        } else {
            assert_eq!(end, at + size as usize, "{name}");
        }
        let palette = &file[at + 0x20..at + 0x420];
        let expected = converted_levels(&file[pixels..end], side, levels, bpp, |source| {
            match (format, row) {
                (0, _) => source
                    .iter()
                    .map(|&index| {
                        let at = usize::from(index) * 4;
                        pal_565_5c90(u32::from_le_bytes([
                            palette[at + 2],
                            palette[at + 1],
                            palette[at],
                            0,
                        ])) as u16
                    })
                    .collect(),
                (0x22b8 | 0x378, 2) => row_565(source),
                (0x22b8, _) => row_4444(source),
                _ => row_raw(source),
            }
        });
        let [t, _, _] = check_wear_texture(
            &mut dx7, &mut ngi, data, flags, side, row, &records, &expected,
        );
        assert_eq!(ngi.heap.word(t + 0x48, 0), view + (pixels as u32), "{name}");
        assert_eq!(ngi.heap.word(t + 0x44, 0), mips, "{name}");
        assert_eq!(ngi.heap.word(t + 0x54, 0), format, "{name}");
    }
}

/// services.dll 0x92a0 on the started renderer: the actual whole Texm
/// entries from the three UI libraries, converted by Ngi32 0x7e10.
#[test]
#[ignore = "requires the GOG game files (FPARKAN_GOG_ROOT)"]
fn services_textures_from_gog_libraries() {
    use fparkan_x87::ngi32::resfile::{
        data_11f80, entry_size_11f50, open_res_file_ex_11a80, release_12060,
    };
    use fparkan_x87::ngi32::texture_object::release_heap;
    use std::sync::Arc;

    let root =
        std::path::PathBuf::from(std::env::var_os("FPARKAN_GOG_ROOT").expect("FPARKAN_GOG_ROOT"));
    let files = [
        (br"ui\\ui.lib".as_slice(), "ui/ui.lib", 15),
        (br"ui\\ui_back.lib", "ui/ui_back.lib", 32),
        (br"ui\minimap.lib", "ui/minimap.lib", 53),
    ];
    let data = files.map(|(name, path, count)| {
        (
            name,
            Arc::<[u8]>::from(std::fs::read(root.join(path)).expect(path)),
            count,
        )
    });
    let (mut dx7, mut ngi) = started_textures();
    dx7.set_files(Arc::new(TestFiles(
        data.iter()
            .map(|(name, bytes, _)| (*name, Arc::clone(bytes)))
            .collect(),
    )));
    dx7.set_clock(Arc::new(|| 0));
    let renderer = ngi.world_renderer;
    let before = ngi.heap.word(renderer + 4, 0);
    let address = 0x0019_c000;
    for (library_index, (name, file, count)) in data.into_iter().enumerate() {
        let mut string = name.to_vec();
        string.push(0);
        ngi.heap.map_module(address, Arc::from(string));
        let library =
            open_res_file_ex_11a80(&mut ngi.res_files, &mut ngi.heap, &mut dx7, address, 0);
        assert!(ngi.heap.modules.remove(&address).is_some());
        assert_ne!(library, 0);
        let view = ngi.heap.word(library + 8, 0);
        for index in 0..count {
            let row = if library_index == 0 || (library_index == 1 && index >= 30) {
                4
            } else {
                2
            };
            let format = if row == 4 { 0x115c } else { 0x235 };
            assert_eq!(ngi.services_renderer(&mut dx7), renderer);
            assert_eq!(ngi.heap.word(renderer + 4, 0), before);
            let src = data_11f80(&mut ngi.documents, &ngi.heap, library, index, 1);
            let size = entry_size_11f50(&mut ngi.documents, &ngi.heap, library, index);
            let at = (src - view) as usize;
            assert_eq!(at, 0x10 + 0x20020 * index as usize);
            assert_eq!(size, 0x20020);
            let word =
                |offset| u32::from_le_bytes(file[at + offset..at + offset + 4].try_into().unwrap());
            assert_eq!(
                [word(0), word(4), word(8), word(12), word(28)],
                [0x6d78_6554, 256, 256, 1, format]
            );
            let expected = row_raw(&file[at + 0x20..at + size as usize]);
            let [texture, _, _] = check_wear_texture(
                &mut dx7,
                &mut ngi,
                src,
                size | 0x0040_0000,
                256,
                row,
                &[base_record(256)],
                &[expected],
            );
            assert_eq!(
                release_heap(&mut ngi.lists, &mut ngi.heap, &mut dx7, texture),
                0
            );
        }
        assert_eq!(
            release_12060(&mut ngi.res_files, &mut ngi.heap, &mut dx7, library),
            0
        );
    }
    assert_eq!(ngi.lists.textures, 0);
    assert_eq!(ngi.res_files.head, 0);
    assert_eq!(ngi.heap.word(renderer + 4, 0), before);
}

/// The two RGB565 conversion routes through the renderer's CreateTexture.
/// The basis outputs below are from the GOG ngitexel vectors in
/// fparkan-x87/src/tests/ngi_texel.rs, palette 0x5c90 and row 0x5cc0
/// (row vector 144, repeat 0). The zero and all-ones row values are from vector 150.
/// The synthetic square inputs exercise the live adapter boundary. They
/// do not establish that a particular game frame selected these formats.
#[test]
fn rgb565_upload_matches_captured_texel_basis() {
    use fparkan_x87::ngi32::texture_object::release_heap;
    use std::sync::Arc;

    const ROW: [u16; 34] = [
        0x0000, 0x0000, 0x0000, 0x0001, 0x0002, 0x0004, 0x0008, 0x0010, 0x0000, 0x0000, 0x0020,
        0x0040, 0x0080, 0x0100, 0x0200, 0x0400, 0x0000, 0x0000, 0x0000, 0x0800, 0x1000, 0x2000,
        0x4000, 0x8000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
        0xffff,
    ];
    const PALETTE: [u16; 34] = [
        0x0000, 0x0000, 0x0000, 0x0800, 0x1000, 0x2000, 0x4000, 0x8000, 0x0000, 0x0000, 0x0020,
        0x0040, 0x0080, 0x0100, 0x0200, 0x0400, 0x0000, 0x0000, 0x0000, 0x0001, 0x0002, 0x0004,
        0x0008, 0x0010, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0000,
        0xffff,
    ];
    let color = |index: usize| match index {
        0..=31 => 1_u32 << index,
        32 => 0,
        33 => u32::MAX,
        _ => unreachable!(),
    };
    let mut palette = [0_u8; 0x400];
    for index in 0..34 {
        let c = color(index);
        // Texm stores B,G,R,unused. Ngi reads the RGB bytes into PALETTEENTRY.
        palette[index * 4..][..4].copy_from_slice(&[
            (c >> 16) as u8,
            (c >> 8) as u8,
            c as u8,
            (c >> 24) as u8,
        ]);
    }
    let index = |x: u32, y: u32| ((x + y * 8) % 34) as usize;
    let direct = texm_entry(8, 1, 0x22b8, 4, None, |_, x, y| color(index(x, y)), None);
    let indexed = texm_entry(
        8,
        1,
        0,
        1,
        Some(&palette),
        |_, x, y| index(x, y) as u32,
        None,
    );
    let direct_size = direct.len() as u32;
    let indexed_size = indexed.len() as u32;
    let mut file = direct;
    file.extend_from_slice(&indexed);
    let view = 0x4000_0000;
    let (mut dx7, mut ngi) = started_textures();
    let before = dx7.live_objects().len();
    ngi.heap.map_view(view, Arc::from(file));

    let mut made = Vec::new();
    for (src, flags, basis) in [
        (view, 0x0048_0000 | direct_size, &ROW),
        (view + direct_size, 0x0040_0000 | indexed_size, &PALETTE),
    ] {
        let expected = (0..8)
            .flat_map(|y| (0..8).map(move |x| basis[index(x, y)]))
            .collect();
        made.push(check_wear_texture(
            &mut dx7,
            &mut ngi,
            src,
            flags,
            8,
            2,
            &[base_record(8)],
            &[expected],
        ));
    }
    for [texture, records, _] in made.into_iter().rev() {
        assert_eq!(
            release_heap(&mut ngi.lists, &mut ngi.heap, &mut dx7, texture),
            0
        );
        assert!(!ngi.heap.blocks.contains_key(&records));
    }
    assert_eq!(ngi.lists.textures, 0);
    assert_eq!(dx7.live_objects().len(), before);
}

mod quality_live37;

#[test]
fn renderer_release_uses_dx7_texture_ownership() {
    use fparkan_x87::ngi32::construct::CtorData;
    use fparkan_x87::ngi32::create::{release_7d80, RENDERER_BYTES, RENDERER_VTABLE};
    use fparkan_x87::ngi32::driver::{Drivers, Heap};
    use fparkan_x87::ngi32::render::Globals;
    use fparkan_x87::ngi32::resource::ResourceLists;
    use fparkan_x87::ngi32::texture_object::{LOCKABLE_VTABLE, TEXTURE_VTABLE};

    const RENDERER: u32 = 0x0711_0000;
    const A: u32 = 0x0710_0000;
    const B: u32 = 0x0710_0100;
    let mut heap = Heap::default();
    let mut renderer = vec![0; RENDERER_BYTES as usize / 4];
    renderer[0] = RENDERER_VTABLE;
    renderer[1] = 1;
    renderer[0x74 / 4] = B;
    renderer[0x6c / 4] = A;
    renderer[0x68 / 4] = A;
    heap.blocks.insert(RENDERER, renderer);
    for (address, refs, next, vtable, bytes) in [
        (A, 3, 0, TEXTURE_VTABLE, 0x60),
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
    let mut globals = Globals {
        hresult: 0,
        driver_ptr: 0,
        draw: 0,
        device: 0,
        window: 0,
    };
    let mut drivers = Drivers {
        renderer: RENDERER,
        ..Drivers::default()
    };
    let mut data = CtorData::default();
    let mut dx7 = Dx7::captured();
    assert_eq!(
        release_7d80(
            &mut globals,
            &mut drivers,
            &mut data,
            &mut heap,
            &mut lists,
            &mut dx7,
            RENDERER,
        ),
        0
    );
    assert!(!heap.blocks.contains_key(&RENDERER));
    assert!(!heap.blocks.contains_key(&B));
    assert_eq!(lists.textures, A);
    assert_eq!(heap.word(A + 4, 0), 1);
    assert_eq!(drivers.renderer, 0);
    assert_eq!(dx7.release_texture(&mut lists, &mut heap, A), 0);
    assert_eq!(lists.textures, 0);
    assert!(heap.blocks.is_empty());
    let deletes: Vec<_> = dx7
        .release_log
        .iter()
        .filter(|entry| entry[0] == 2 && [A, B, RENDERER].contains(&entry[1]))
        .map(|entry| entry[1])
        .collect();
    assert_eq!(deletes, [B, RENDERER, A]);
}
