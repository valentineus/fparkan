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

use fparkan_x87::ngi32::construct::{CtorCom, CtorData, ALIGNED_BLOCK, MATRIX_DIFFERS};
use fparkan_x87::ngi32::create::load_renderer;
use fparkan_x87::ngi32::driver::DriverCom;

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
    let first = ngi.create_palette_3c(&mut dx7, view + 0x10, 0x40_0000);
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
    let second = ngi.create_palette_3c(&mut dx7, view + 0x10, 0x40_0000);
    assert_eq!(ngi.lists.palettes, second);
    assert_eq!(ngi.heap.word(second + 0x40c, 0), first);
    assert_eq!(ngi.heap.blocks.len(), blocks + 2);
    assert_eq!(dx7.release_log.len(), calls);
    // Without 0x400000 `src` is an rsLoad handle: not on the heap yet.
    assert_eq!(
        panic_text(|| {
            ngi.create_palette_3c(&mut dx7, view + 0x10, 0);
        }),
        "Ngi32.dll RVA 0x7f6c: rsLoad on a library handle is not ported"
    );
}
