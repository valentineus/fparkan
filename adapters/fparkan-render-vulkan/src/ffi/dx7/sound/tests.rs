use super::*;
use crate::ffi::dx7_profile;
use fparkan_x87::ngi32::construct::{CtorData, DISABLE_DSOUND};
use fparkan_x87::ngi32::driver::{delete_block, new_block, Heap};
use fparkan_x87::ngi32::render::Globals;
use fparkan_x87::ngi32::sound::lifetime::{add_ref_c910, create_sound_c3e0, release_c920};
use fparkan_x87::ngi32::sound::{enum_sound_c230, sound_caps_c390, Sound};
use fparkan_x87::X87Stack;

fn captured_data() -> CtorData {
    let mut data = CtorData {
        direct_sound: dx7_profile::DIRECT_SOUND_PROCS,
        ..CtorData::default()
    };
    data.dispatch[DISABLE_DSOUND] = 0;
    data
}

#[test]
fn sound_enumeration_preserves_callback_order_and_releases_each_device() {
    // Ngi32.dll RVA 0xc435 and 0xc230. ENUMDS through ENUMDONE,
    // s7m15-origin-20261224-065731/native.log lines 3631–3736.
    let expected = [
        (0, [0; 4]),
        (0x03290b40, [0xc91cb750, 0x4e1bb33b, 0x17c52f80, 0x11dc2b55]),
        (0x03290860, [0x09989917, 0x4c638196, 0x694e28a4, 0xa441a01f]),
        (0x03290ec8, [0xf2d839e4, 0x4e336619, 0x25936f85, 0x2b0e3611]),
    ];
    let data = captured_data();
    for limit in [4, 1] {
        let mut dx7 = Dx7::captured();
        let mut sound = Sound::default();
        let window = dx7.window();
        let objects = dx7.live_objects();
        let mut rows = Vec::new();
        assert_eq!(
            dx7.direct_sound_enumerate_a(0x1000c230, window, &mut |dx7, guid, words, context| {
                assert_eq!(context, window);
                assert_eq!(dx7.sound_enumeration_window, Some(window));
                assert_eq!(dx7.live_objects(), objects);
                assert_eq!(
                    enum_sound_c230(dx7, &data, &mut sound, guid, words, context),
                    1
                );
                assert_eq!(dx7.live_objects(), objects);
                rows.push((guid, *words));
                u32::from(limit == 4)
            }),
            0
        );
        assert_eq!(rows, expected[..limit]);
        assert_eq!(dx7.live_objects(), objects);
        assert_eq!(dx7.sound_enumeration_window, None);
    }
}

#[test]
fn sound_caps_enumerates_with_no_context_even_when_sound_is_disabled() {
    // Ngi32.dll RVA 0xc390. The four D 3f067e rows in s7m18-windows.log.
    for disable_sound in [0, 1] {
        let mut data = captured_data();
        data.dispatch[DISABLE_DSOUND] = disable_sound;
        for flags in [0, 0x10032] {
            let mut dx7 = Dx7::captured();
            let initial_objects = dx7.live_objects();
            let mut globals = Globals {
                hresult: 0x32143210,
                driver_ptr: 0,
                draw: 0,
                device: 0,
                window: dx7.window(),
            };
            let mut sound = Sound {
                min_36e38: 0x400,
                max_36e3c: 0x499,
                flags_3a58c: flags,
                ..Sound::default()
            };
            let initial = sound;
            let no_store = |_, _| panic!("unexpected capability output store");
            assert_eq!(
                sound_caps_c390(&mut dx7, &data, &mut sound, &mut globals, 0, 0, no_store),
                0x10032
            );
            if flags == 0 {
                assert_eq!(globals.hresult, 0);
                assert_eq!(
                    sound,
                    Sound {
                        mix_36e30: 1,
                        buffers_36e34: 0,
                        min_36e38: 100,
                        max_36e3c: 200000,
                        guid_3a4a0: [0; 4],
                        singleton_3a580: 0,
                        selected_3a584: 0,
                        memory_3a588: 0,
                        flags_3a58c: 0x10032,
                        mode_3a590: 0,
                    }
                );
            } else {
                assert_eq!(globals.hresult, 0x32143210);
                assert_eq!(sound, initial);
            }
            assert_eq!(dx7.live_objects(), initial_objects);
            assert_eq!(dx7.sound_enumeration_window, None);

            let cached = sound;
            globals.hresult = 0x32143210;
            assert_eq!(
                sound_caps_c390(&mut dx7, &data, &mut sound, &mut globals, 0, 0, no_store),
                0x10032
            );
            assert_eq!(globals.hresult, 0x32143210);
            assert_eq!(sound, cached);
            assert_eq!(dx7.live_objects(), initial_objects);
            assert_eq!(dx7.sound_enumeration_window, None);
        }
    }
}

#[test]
#[should_panic(expected = "Ngi32.dll RVA 0xc435 / 0xc3aa: unsupported sound enumeration window")]
fn sound_enumeration_rejects_foreign_context() {
    let mut dx7 = Dx7::captured();
    dx7.direct_sound_enumerate_a(ENUM_SOUND, 0x11223897, &mut |_, _, _, _| 0);
}

#[test]
#[should_panic(expected = "Ngi32.dll RVA 0xc278: unsupported SetCooperativeLevel request")]
fn sound_enumeration_requires_the_window_returned_by_the_query() {
    let mut dx7 = Dx7::captured();
    dx7.direct_sound_enumerate_a(ENUM_SOUND, 0, &mut |dx7, guid, _, _| {
        let mut device = 0;
        dx7.direct_sound_create(guid, &mut device, 0);
        assert_eq!(dx7.get_foreground_window(), 0x003f067e);
        dx7.sound_set_cooperative_level(device, 0x11223897, 1)
    });
}

#[test]
#[should_panic(expected = "Ngi32.dll RVA 0xc268: unsupported desktop window request")]
fn captured_sound_profile_has_no_desktop_window() {
    Dx7::captured().get_desktop_window();
}

#[test]
fn sound_create_and_release_match_native_profile() {
    // Ngi32.dll RVA 0xc3e0, 0xc910 and 0xc920. SCREATEX, DSEND and
    // SREADY in s7m15-origin-20261224-065731/native.log (3582, 3752, 4042).
    let mut dx7 = Dx7::captured();
    let window = dx7.window();
    let mut sound = Sound::default();
    let data = captured_data();
    let mut globals = Globals {
        hresult: 0x32143210,
        driver_ptr: 0,
        draw: 0,
        device: 0,
        window,
    };
    let mut heap = Heap::default();
    let before = heap.clone();
    let initial_objects = dx7.live_objects();
    let mut stack = X87Stack {
        status: 0x120,
        ..X87Stack::EMPTY
    };
    let this = create_sound_c3e0(
        &mut dx7,
        &mut stack,
        &mut heap,
        &data,
        &mut globals,
        &mut sound,
        0x120,
        window,
        |heap, com, size, rva| {
            assert_eq!((size, rva), (0x88, 0xc5a5));
            new_block(heap, com, size, rva)
        },
        |_, _, _| panic!("unexpected singleton AddRef"),
    );
    assert_ne!(this, 0);
    assert_eq!(globals.hresult, 0);
    assert_eq!(
        sound,
        Sound {
            mix_36e30: 1,
            buffers_36e34: 0,
            min_36e38: 100,
            max_36e3c: 200000,
            guid_3a4a0: [0; 4],
            singleton_3a580: this,
            selected_3a584: 0,
            memory_3a588: 0,
            flags_3a58c: 0x10032,
            mode_3a590: 0,
        }
    );
    let expected = [
        0x100316b8, 0x032912a8, 0x03299908, 0x032998b0, 0xbaadf00d, 0xbaadf00d, 0xbaadf00d,
        0xbaadf00d, 0xbaadf00d, 0xbaadf00d, 0xbaadf00d, 0xbaadf00d, 0xbaadf00d, 0xbaadf00d,
        0xbaadf00d, 0xbaadf00d, 0xbaadf00d, 0xbaadf00d, 0xbaadf00d, 0xbaadf00d, 1, 0x3f800000, 0,
        0, 0, window, 0x3f800000, 0, 0, 0, 0, 0, 0x3e4ccccd, 0x3e4ccccd,
    ];
    assert_eq!(heap.blocks[&this], expected);
    let live = dx7.live_objects();
    assert_eq!(live, [(0x032912a8, 1), (0x032998b0, 1), (0x03299908, 1)]);
    assert_eq!((stack.status, stack.tags), (0x120, 0xffff));
    assert_eq!(dx7.mixer_values, [[0x3333; 2]; 3]);
    assert_eq!(add_ref_c910(&mut heap, this), 2);
    assert_eq!(
        release_c920(
            &mut dx7,
            &mut stack,
            &mut heap,
            &mut sound,
            this,
            |_, _, _, _| { panic!("released a referenced sound object") }
        ),
        1
    );
    assert_eq!(sound.singleton_3a580, this);
    assert_eq!(heap.blocks[&this], expected);
    assert_eq!(dx7.live_objects(), live);
    assert_eq!(
        release_c920(
            &mut dx7,
            &mut stack,
            &mut heap,
            &mut sound,
            this,
            |heap, com, address, rva| {
                assert_eq!((address, rva), (this, 0xc939));
                assert_eq!(com.live_objects(), initial_objects);
                let mut released = expected;
                released[1..4].fill(0);
                released[0x50 / 4] = 0;
                assert_eq!(heap.blocks[&address], released);
                delete_block(heap, com, address, rva);
            }
        ),
        0
    );
    assert_eq!(sound.singleton_3a580, 0);
    assert_eq!(dx7.live_objects(), initial_objects);
    assert_eq!(heap, before);
    assert_eq!(dx7.mixer_values, [[0x3333; 2]; 3]);
    assert_eq!((stack.status, stack.tags), (0x120, 0xffff));
}
