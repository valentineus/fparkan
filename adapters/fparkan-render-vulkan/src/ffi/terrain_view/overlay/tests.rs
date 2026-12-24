use super::*;
use crate::ffi::dx7_tests::started_textures;
use std::panic::{catch_unwind, AssertUnwindSafe};

const STATES: [u32; 5] = [28, 7, 14, 23, 8];

// GOG iron3d.dll d1dc4ea8535e2069b0a05c9e8be2724dd438ba44cca7a83007d8b2e50f9e35fa,
// Terrain.dll af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead,
// Ngi32.dll bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
// s7m9-chain.cpp/.py, iron3d RVAs 0x60de0, 0x35e00.
fn check_vectors(text: &str) -> usize {
    let (_, mut ngi) = started_textures();
    let renderer = ngi.world_renderer;
    let captured_device = ngi.globals.device;
    let initial_renderer = *renderer_ref(&ngi.heap, renderer);
    let mut count = 0;
    for line in text.lines().filter(|line| !line.is_empty()) {
        let row: Vec<u32> = line
            .split_whitespace()
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect();
        let id = row[0];
        assert_eq!(row.len(), 27 + 2 * row[26] as usize, "case {id} words");
        ngi.terrain_view.main.owner[0x164 / 4] = row[1];
        ngi.terrain_view.debug_keys_ea = row[2] as u8;
        ngi.terrain_view.main.wrapper[1] = if row[3] == 0 {
            0
        } else {
            ngi.terrain_view.main.owner_address
        };
        ngi.terrain_view.overlay_toggle_10a618 = 0;
        ngi.globals.device = if row[4] == 0 { 0 } else { captured_device };
        ngi.globals.hresult = 0x11223344;
        *renderer_mut(&mut ngi.heap, renderer) = initial_renderer;
        for (i, state) in STATES.into_iter().enumerate() {
            ngi.heap
                .set_word(renderer + 0x11c + 4 * state, row[8 + i], 0);
            ngi.heap
                .set_byte(renderer + 0x38c + state, ((row[5] >> i) & 1) as u8, 0);
        }
        ngi.heap.set_word(renderer + 0x890, 1, 0);
        let mut expected = *renderer_ref(&ngi.heap, renderer);
        for (i, state) in STATES.into_iter().enumerate() {
            expected[0x11c / 4 + state as usize] = row[18 + i];
        }
        expected[0x890 / 4] = row[24];
        let owner_before = ngi.terrain_view.main;
        let device = ngi.globals.device;
        let result = row[6];
        let mask = row[7];
        let mut slot = 0x12345678;
        let mut events = Vec::new();
        for call in 0..2 {
            ngi.camera_callback_60de0(
                &mut events,
                renderer,
                &mut slot,
                |events, actual_device, state, value| {
                    assert_eq!(actual_device, device, "case {id} device");
                    events.push([state, value]);
                    result
                },
                |events, words, address, globals, _| {
                    assert_eq!(address, renderer, "case {id} reset address");
                    assert_eq!(words[0], RENDERER_VTABLE);
                    if globals.device != 0 {
                        events.push([0x8090, 1]);
                        globals.hresult = result;
                    }
                    words[0x890 / 4] = 0;
                },
                |events, args| {
                    assert_eq!(args, [0, 0, 640, 480, 0xff000000, 0], "case {id} plate");
                    events.push([0x60ebb, 0xff000000]);
                    Ok(())
                },
                |events, ngi| {
                    events.push([0x60f6f, mask]);
                    let r = renderer_mut(&mut ngi.heap, renderer);
                    let before = STATES.map(|state| r[0x11c / 4 + state as usize]);
                    assert_eq!(before, row[13..18], "case {id} body states");
                    if mask != 0 {
                        for (i, state) in STATES.into_iter().enumerate() {
                            r[0x11c / 4 + state as usize] = row[8 + i] ^ mask;
                        }
                    }
                    Ok(())
                },
            )
            .unwrap();
            assert_eq!(
                ngi.terrain_view.overlay_toggle_10a618,
                u8::from(call == 0),
                "case {id} toggle {call}"
            );
        }
        assert_eq!(ngi.globals.hresult, row[23], "case {id} HRESULT");
        assert_eq!(slot, row[25], "case {id} stack slot");
        assert_eq!(
            *renderer_ref(&ngi.heap, renderer),
            expected,
            "case {id} renderer"
        );
        assert_eq!(events.as_flattened(), &row[27..], "case {id} events");
        assert_eq!(
            ngi.terrain_view.main.owner, owner_before.owner,
            "case {id} owner"
        );
        assert_eq!(
            ngi.terrain_view.main.component, owner_before.component,
            "case {id} component"
        );
        assert_eq!(
            ngi.terrain_view.main.wrapper, owner_before.wrapper,
            "case {id} wrapper"
        );
        count += 1;
    }
    count
}

#[test]
fn camera_overlay_matches_original_vectors() {
    assert_eq!(check_vectors(SMALL_VECTORS), 12);
}

#[test]
#[ignore = "requires the original GOG camera overlay vector table"]
fn camera_overlay_matches_original_full() {
    let path = std::env::var_os("FPARKAN_TERRAIN_OVERLAY_VECTORS")
        .expect("FPARKAN_TERRAIN_OVERLAY_VECTORS");
    let text = std::fs::read_to_string(path).unwrap();
    assert_eq!(check_vectors(&text), 3584);
}

fn panic_text(f: impl FnOnce()) -> String {
    let err = catch_unwind(AssertUnwindSafe(f)).expect_err("expected a panic");
    err.downcast_ref::<String>()
        .cloned()
        .or_else(|| err.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap()
}

#[test]
fn camera_overlay_owner_flag_35e00() {
    let (_, ngi) = started_textures();
    let mut main = ngi.terrain_view.main;
    // GOG iron3d.dll 0x35e00, s7m9-flag.cpp/.log.
    for (eax, expected) in [(0, 0), (0x01234567, 0x01234500), (0xffffffff, 0xffffff00)] {
        assert_eq!(main.camera_overlay_flag_35e00(0, eax), expected);
    }
    for (flags, expected) in [
        (0, 0),
        (1, 0),
        (0x10, 1),
        (0x20, 0),
        (0x31, 1),
        (0x80000000, 0),
        (0xffffffee, 0),
        (0xffffffff, 1),
    ] {
        main.owner[0x164 / 4] = flags;
        assert_eq!(
            main.camera_overlay_flag_35e00(main.owner_address, 0x1234),
            expected
        );
    }
    assert!(panic_text(|| {
        main.camera_overlay_flag_35e00(main.owner_address + 4, 0);
    })
    .contains("0x35e04"));
    main.owner[0] = 0x12345678;
    assert!(panic_text(|| {
        main.camera_overlay_flag_35e00(main.owner_address, 0);
    })
    .contains("0x35e04"));
}

#[test]
fn camera_overlay_checks_renderer_only_when_needed() {
    let (_, mut ngi) = started_textures();
    let renderer = ngi.world_renderer;
    let main_owner = ngi.terrain_view.main.owner_address;
    let mut slot = 0x11223344;
    for (debug, owner, flags) in [
        (0, main_owner + 4, 0x10),
        (1, 0, 0x10),
        (0xff, main_owner, 0),
    ] {
        ngi.terrain_view.overlay_toggle_10a618 = 0;
        ngi.terrain_view.debug_keys_ea = debug;
        ngi.terrain_view.main.wrapper[1] = owner;
        ngi.terrain_view.main.owner[0x164 / 4] = flags;
        ngi.camera_callback_60de0(
            &mut (),
            0,
            &mut slot,
            |_, _, _, _| unreachable!(),
            |_, _, _, _, _| unreachable!(),
            |_, _| unreachable!(),
            |_, _| unreachable!(),
        )
        .unwrap();
        assert_eq!(ngi.terrain_view.overlay_toggle_10a618, 1);
        assert_eq!(slot, 0x11223344);
    }
    ngi.terrain_view.debug_keys_ea = 1;
    ngi.terrain_view.main.wrapper[1] = main_owner;
    ngi.terrain_view.main.owner[0x164 / 4] = 0x10;
    for (old, rva) in [(0, "0x60e2a"), (0x80, "0x60f08")] {
        for invalid in [0, renderer + 4, 0x12345678] {
            ngi.terrain_view.overlay_toggle_10a618 = old;
            let message = panic_text(|| {
                ngi.camera_callback_60de0(
                    &mut (),
                    invalid,
                    &mut slot,
                    |_, _, _, _| unreachable!(),
                    |_, _, _, _, _| unreachable!(),
                    |_, _| unreachable!(),
                    |_, _| unreachable!(),
                )
                .unwrap();
            });
            assert!(message.contains(rva), "{message}");
            assert_eq!(ngi.terrain_view.overlay_toggle_10a618, u8::from(old == 0));
            assert_eq!(slot, 0x11223344);
        }
    }
    // A noncanonical nonzero old byte selects the main path, even without
    // a device. The last pushed state still updates the stack word.
    ngi.terrain_view.overlay_toggle_10a618 = 0x80;
    ngi.globals.device = 0;
    let mut calls = Vec::new();
    ngi.camera_callback_60de0(
        &mut calls,
        renderer,
        &mut slot,
        |_, _, _, _| unreachable!(),
        |calls, _, _, _, _| calls.push(0x8090),
        |_, _| unreachable!(),
        |calls, _| {
            calls.push(0x60f6f);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(calls, [0x8090, 0x60f6f]);
    assert_eq!(ngi.terrain_view.overlay_toggle_10a618, 0);
    assert_eq!(slot, 23);
}

const SMALL_VECTORS: &str = r#"00000000 00000001 00000000 00000001 00000001 00000000 00000000 00000000 00000001 00000001 00000001 00000004 00000003 00000000 00000000 00000000 00000008 00000003 00000001 00000001 00000001 00000004 00000003 00000000 00000000 00000017 0000000a 0000001c 00000000 00000007 00000000 0000000e 00000000 00000017 00000008 00008090 00000001 00060f6f 00000000 0000001c 00000001 00000007 00000001 0000000e 00000001 00000017 00000004
00000001 00000031 00000001 00000001 00000001 00000000 00000000 00000000 00000001 00000001 00000001 00000004 00000003 00000000 00000000 00000000 00000008 00000003 00000001 00000001 00000001 00000004 00000003 00000000 00000000 00000017 00000013 0000001c 00000000 00000007 00000000 0000000e 00000000 00000017 00000008 00060ebb ff000000 0000001c 00000001 00000007 00000001 0000000e 00000001 00000017 00000004 0000001c 00000000 00000007 00000000 0000000e 00000000 00000017 00000008 00008090 00000001 00060f6f 00000000 0000001c 00000001 00000007 00000001 0000000e 00000001 00000017 00000004
00000002 00000010 00000080 00000000 00000001 00000000 80004005 00000000 00000001 00000001 00000001 00000004 00000003 00000000 00000000 00000000 00000008 00000003 00000001 00000001 00000001 00000004 00000003 80004005 00000000 00000017 0000000a 0000001c 00000000 00000007 00000000 0000000e 00000000 00000017 00000008 00008090 00000001 00060f6f 00000000 0000001c 00000001 00000007 00000001 0000000e 00000001 00000017 00000004
00000003 00000008 000000ff 00000001 00000001 00000000 80004005 00000040 00000001 00000001 00000001 00000004 00000003 00000000 00000000 00000000 00000008 00000003 00000001 00000001 00000001 00000004 00000043 80004005 00000000 00000017 0000000a 0000001c 00000000 00000007 00000000 0000000e 00000000 00000017 00000008 00008090 00000001 00060f6f 00000040 0000001c 00000001 00000007 00000001 0000000e 00000001 00000017 00000004
00000004 00000020 00000000 00000001 00000001 00000001 00000000 00000040 00000001 00000001 00000001 00000004 00000003 00000001 00000000 00000000 00000008 00000003 00000041 00000001 00000001 00000004 00000043 00000000 00000000 00000017 00000008 00000007 00000000 0000000e 00000000 00000017 00000008 00008090 00000001 00060f6f 00000040 00000007 00000001 0000000e 00000001 00000017 00000004
00000005 80000008 00000001 00000001 00000001 00000001 00000000 00000040 00000001 00000001 00000001 00000004 00000003 00000001 00000000 00000000 00000008 00000003 00000041 00000001 00000001 00000004 00000043 00000000 00000000 00000017 00000008 00000007 00000000 0000000e 00000000 00000017 00000008 00008090 00000001 00060f6f 00000040 00000007 00000001 0000000e 00000001 00000017 00000004
00000006 ffffffff 00000080 00000001 00000000 00000001 00001234 00000000 00000001 00000001 00000001 00000004 00000003 00000001 00000001 00000001 00000004 00000003 00000001 00000001 00000001 00000004 00000003 11223344 00000000 00000017 00000002 00060ebb ff000000 00060f6f 00000000
00000008 00000001 00000000 00000000 00000001 00000002 00000000 00000000 00000001 00000001 00000001 00000004 00000003 00000000 00000001 00000000 00000008 00000003 00000001 00000001 00000001 00000004 00000003 00000000 00000000 00000017 00000008 0000001c 00000000 0000000e 00000000 00000017 00000008 00008090 00000001 00060f6f 00000000 0000001c 00000001 0000000e 00000001 00000017 00000004
00000009 00000011 00000001 00000001 00000001 00000002 00000000 ffffffff 00000001 00000001 00000001 00000004 00000003 00000000 00000001 00000000 00000008 00000003 00000001 fffffffe 00000001 00000004 fffffffc 00000000 00000000 00000017 0000000f 0000001c 00000000 0000000e 00000000 00000017 00000008 00060ebb ff000000 0000001c 00000001 0000000e 00000001 00000017 00000004 0000001c 00000000 0000000e 00000000 00000017 00000008 00008090 00000001 00060f6f ffffffff 0000001c 00000001 0000000e 00000001 00000017 00000004
0000000a 00000030 00000080 00000001 00000001 00000002 80004005 ffffffff 00000000 00000000 00000000 00000008 00000001 00000000 00000000 00000000 00000008 00000001 00000000 ffffffff 00000000 00000008 fffffffe 80004005 00000000 00000017 00000008 00000008 00000003 00060ebb ff000000 00000008 00000001 00008090 00000001 00060f6f ffffffff 0000001c 00000000 0000000e 00000000 00000017 00000008
0000000b 000000fe 000000ff 00000001 00000001 00000002 80004005 ffffffff 5b6c9dc7 df8ed151 856e7b8a c9c9b74c 256b375a 00000000 df8ed151 00000000 00000008 256b375a 5b6c9dc7 20712eae 856e7b8a c9c9b74c da94c8a5 80004005 00000000 00000017 00000011 0000001c 00000000 0000000e 00000000 00000017 00000008 00000008 00000003 00060ebb ff000000 00000008 256b375a 0000001c 5b6c9dc7 0000000e 856e7b8a 00000017 c9c9b74c 0000001c 00000000 0000000e 00000000 00000017 00000008 00008090 00000001 00060f6f ffffffff 0000001c 5b6c9dc7 0000000e 856e7b8a 00000017 c9c9b74c
0000000c 00000002 00000000 00000001 00000001 00000003 00000000 00000000 00000001 00000001 00000001 00000004 00000003 00000001 00000001 00000000 00000008 00000003 00000001 00000001 00000001 00000004 00000003 00000000 00000000 00000017 00000006 0000000e 00000000 00000017 00000008 00008090 00000001 00060f6f 00000000 0000000e 00000001 00000017 00000004
"#;
