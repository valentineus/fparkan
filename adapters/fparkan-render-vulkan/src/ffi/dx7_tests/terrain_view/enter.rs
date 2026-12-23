use super::*;
use fparkan_x87::X87Stack;

const WINDOW_A: [u32; 5] = [0xbf000000, 0x3f400000, 0xbf800000, 0x40000000, 0x3f200000];
const WINDOW_B: [u32; 5] = [0xbe800000, 0x3f000000, 0xbfc00000, 0x40200000, 0x3f000000];
const LAYER_TYPES: [(usize, u32, u32); 5] = [
    (0, 0, 0x10064cd4),
    (9, 1, 0x10064d34),
    (4, 2, 0x10064d64),
    (10, 3, 0x10064d04),
    (16, 5, 0x10064ca4),
];
const PROJECTION_99: [u32; 16] = [
    0x3f4b1934, 0, 0, 0, 0, 0x3fb4882e, 0, 0, 0, 0, 0x3f1bf44f, 0x3f1bd7ca, 0, 0, 0xbe9bf44f, 0,
];
const PROJECTION_A: [u32; 16] = [
    0xbfa00000, 0, 0, 0, 0, 0x3f200000, 0, 0, 0x40000000, 0xbfe00000, 0x3f80176c, 0x3f800000, 0, 0,
    0xbf00176c, 0,
];
const PROJECTION_B: [u32; 16] = [
    0xbf2aaaab, 0, 0, 0, 0, 0x3ecccccd, 0, 0, 0x3faaaaab, 0xbfb33333, 0x3f80176c, 0x3f800000, 0, 0,
    0xbf00176c, 0,
];

fn enter_vectors(use_callbacks: bool) {
    // s7j7b-enter.txt. Every size, mode, initialization byte, caller preset,
    // and native HRESULT, with the latter injected after the real +64 call.
    let (mut dx7, mut ngi) = started_layers();
    assert_eq!(ngi.terrain_view.layer_globals_71c88, [0; 6]);
    ngi.terrain_camera(&mut dx7, Some(&MATRIX), FOV, [0, 0, 800, 600], None);
    let this = ngi.world_renderer;
    let refs = renderer(&ngi)[1];
    let main_camera = ngi.terrain_view.main.component_address;
    let second_camera = ngi.terrain_view.instruments[0].component_address;
    let initial_globals = std::array::from_fn(|i| 0x11110000 + i as u32);
    let mut count = 0;
    for (index, kind, vt) in LAYER_TYPES {
        let layer = layer_va(&ngi, index);
        assert_eq!(ngi.heap.word(layer, 0), vt);
        for mode in [0, 1, 2, 3, 0x102, 0x80000002, 0xffffffff] {
            for ready in [0u32, 0x100, 0x101, 0xffff0001] {
                let initialized = ready & 255 != 0;
                if !use_callbacks && !initialized {
                    continue;
                }
                for size in [99, 100] {
                    for preset in 0..3 {
                        for hr in [0u32, 0x80004005] {
                            if !use_callbacks && hr != 0 {
                                continue;
                            }
                            let location = (vt, mode, ready, size, preset, hr);
                            let renderer_words = renderer_mut(&mut ngi.heap, this);
                            renderer_words[0x18 / 4..=0x58 / 4].copy_from_slice(&CAMERA_STATE);
                            renderer_words[0x118 / 4] = 1;
                            ngi.terrain_view.stack = X87Stack::EMPTY;
                            ngi.mxcsr = 0x1f80;
                            ngi.globals.hresult = 0xdead1122;
                            dx7.view_log.clear();
                            let layer_words = ngi.heap.blocks.get_mut(&layer).unwrap();
                            layer_words[1..7].copy_from_slice(&[
                                kind, 0x3f000000, 0x442f0000, 0x3dcccccd, 0x3f7d70a4, 0,
                            ]);
                            for (i, word) in layer_words[7..36].iter_mut().enumerate() {
                                *word = 0xdcdc0000 + 7 + i as u32;
                            }
                            layer_words[7..11]
                                .copy_from_slice(&[size, 0x3e800000, 0x41a00000, 0x3fa78d36]);
                            layer_words[22..28]
                                .copy_from_slice(&[7, 5, 640, 360, 0x3e000000, 0x3f000000]);
                            layer_words[0x90 / 4] = main_camera;
                            layer_words[0x98 / 4] = this;
                            let input_words: [u32; 6] = std::array::from_fn(|i| match preset {
                                0 => 0,
                                1 => 0xfedc0000 + i as u32,
                                2 => 0xbaadf00d,
                                _ => unreachable!(),
                            });
                            layer_words[0xa0 / 4..=0xb4 / 4].copy_from_slice(&input_words);
                            let mut expected_layer = layer_words.clone();
                            ngi.terrain_view.layer_globals_71c88 = initial_globals;
                            let component = &mut ngi.terrain_view.main.component;
                            component[0x230 / 4] = mode;
                            component[0x288 / 4] = ready;
                            component[0x224 / 4] = if mode == 2 { 1 } else { 2 };
                            component[0x28c / 4..0x2a0 / 4].copy_from_slice(&WINDOW_A);
                            let component = &mut ngi.terrain_view.instruments[0].component;
                            component[0x230 / 4] = 0;
                            component[0x288 / 4] = 1;
                            component[0x28c / 4..0x2a0 / 4].copy_from_slice(&WINDOW_B);
                            let main = ngi.terrain_view.main.component;
                            let second = ngi.terrain_view.instruments[0].component;

                            let (mut desc, saved) = if size == 100 {
                                (
                                    [
                                        100, 0x3f000000, 0x442f0000, FOV, 0, 0, 0xdcdc000d,
                                        0xdcdc000e, 0xdcdc000f, 0xdcdc0010, 0xdcdc0011, 0xdcdc0012,
                                        0xdcdc0013, 0xdcdc0014, 0xdcdc0015, 0, 0, 800, 600,
                                        0x3dcccccd, 0x3f7d70a4, 0, 0, 0, 0,
                                    ],
                                    [0x40a00000, 0x442f0000, 0, 0x3f800000],
                                )
                            } else {
                                (
                                    [
                                        99, 0x3f000000, 0x442f0000, 0x3fa78d36, 0xdcdc000b,
                                        0xdcdc000c, 0xdcdc000d, 0xdcdc000e, 0xdcdc000f, 0xdcdc0010,
                                        0xdcdc0011, 0xdcdc0012, 0xdcdc0013, 0xdcdc0014, 0xdcdc0015,
                                        7, 5, 640, 360, 0x3dcccccd, 0x3f7d70a4, 0xdcdc001c,
                                        0xdcdc001d, 0xdcdc001e, 0xdcdc001f,
                                    ],
                                    [0x3e800000, 0x41a00000, 0x3e000000, 0x3f000000],
                                )
                            };
                            let before_mode = desc;
                            let mut expected_renderer = LAYER_STATE;
                            if size == 99 {
                                expected_renderer[..4].copy_from_slice(&[7, 5, 647, 365]);
                            }
                            let (flags, projection) = if mode == 2 {
                                let window = if initialized { WINDOW_A } else { WINDOW_B };
                                desc[3] = window[4];
                                desc[21..25].copy_from_slice(&window[..4]);
                                expected_renderer[10..15].copy_from_slice(&window);
                                (
                                    0x18,
                                    if initialized {
                                        PROJECTION_A
                                    } else {
                                        PROJECTION_B
                                    },
                                )
                            } else if size == 100 {
                                (9, LAYER_P)
                            } else {
                                expected_renderer[15] = 0x3fa78d36;
                                (9, PROJECTION_99)
                            };
                            let viewport: [u32; 6] = desc[15..21].try_into().unwrap();
                            let mut expected_globals = input_words;
                            if hr != 0 {
                                expected_globals[5] ^= 0x44444444;
                            }
                            let camera = if initialized {
                                main_camera
                            } else {
                                second_camera
                            };
                            expected_layer[7..32].copy_from_slice(&desc);
                            expected_layer[32..36].copy_from_slice(&saved);
                            expected_layer[0x90 / 4] = camera;
                            expected_layer[0xa0 / 4..=0xb4 / 4].copy_from_slice(&expected_globals);
                            if use_callbacks {
                                let mut reports = 0;
                                let mut setter_calls = 0;
                                let eax = ngi.enter_layer_25490(
                                    &mut dx7,
                                    layer,
                                    |heap, method, args| {
                                        reports += 1;
                                        assert_eq!(method, 0x4d930, "{location:x?}");
                                        assert_eq!(
                                            args,
                                            [0x6a3fc, 0x6dc98, 0x6dcac],
                                            "{location:x?}"
                                        );
                                        assert_eq!(heap.word(layer + 0x90, 0), main_camera);
                                        assert_eq!(&heap.blocks[&layer][7..32], &before_mode);
                                        assert_eq!(&heap.blocks[&layer][32..36], &saved);
                                        heap.set_word(layer + 0x90, second_camera, 0);
                                    },
                                    |ngi, dx7, renderer, actual_flags, actual_desc| {
                                        setter_calls += 1;
                                        assert_eq!(renderer, this, "{location:x?}");
                                        assert_eq!(actual_desc, desc, "{location:x?}");
                                        assert_eq!(actual_flags, flags, "{location:x?}");
                                        assert_eq!(
                                            ngi.terrain_view.layer_globals_71c88,
                                            initial_globals
                                        );
                                        assert_eq!(&ngi.heap.blocks[&layer][7..32], &desc);
                                        assert_eq!(&ngi.heap.blocks[&layer][32..36], &saved);
                                        assert_eq!(ngi.heap.word(layer + 0x90, 0), camera);
                                        assert_eq!(
                                            &ngi.heap.blocks[&layer][0xa0 / 4..=0xb4 / 4],
                                            &input_words
                                        );
                                        ngi.set_terrain_view(
                                            dx7,
                                            renderer,
                                            actual_flags,
                                            actual_desc,
                                            None,
                                        );
                                        if hr != 0 {
                                            let value = ngi.heap.word(layer + 0xb4, 0);
                                            ngi.heap.set_word(layer + 0xb4, value ^ 0x44444444, 0);
                                        }
                                    },
                                );
                                assert_eq!(reports, usize::from(!initialized), "{location:x?}");
                                assert_eq!(setter_calls, 1, "{location:x?}");
                                assert_eq!(eax, expected_globals[5], "{location:x?}");
                            } else {
                                let world = ngi.begin_terrain_layer(&mut dx7, layer);
                                assert_eq!(world.viewport, viewport, "{location:x?}");
                                assert_eq!(world.projection, projection, "{location:x?}");
                                assert_eq!(world.view, VIEW, "{location:x?}");
                            }
                            assert_eq!(
                                ngi.heap.blocks[&layer], expected_layer,
                                "{location:x?} layer"
                            );
                            assert_eq!(
                                ngi.terrain_view.layer_globals_71c88, expected_globals,
                                "{location:x?}"
                            );
                            assert_eq!(
                                &renderer(&ngi)[0x18 / 4..=0x58 / 4],
                                &expected_renderer,
                                "{location:x?}"
                            );
                            assert_eq!(
                                renderer(&ngi)[0x118 / 4] & 255,
                                u32::from(mode != 2),
                                "{location:x?}"
                            );
                            assert_eq!(renderer(&ngi)[1], refs);
                            assert_eq!(ngi.terrain_view.main.component, main);
                            assert_eq!(ngi.terrain_view.instruments[0].component, second);
                            assert_eq!(ngi.terrain_view.stack.status, 0x20, "{location:x?} status");
                            assert_eq!(ngi.mxcsr, 0x1f80, "{location:x?} mxcsr");
                            if hr == 0 {
                                assert_eq!(ngi.globals.hresult, 0, "{location:x?} hresult");
                            }
                            assert_log(&mut dx7, &[(0, &viewport), (3, &projection)]);
                            assert_eq!(dx7.viewport(), Some(viewport));
                            assert_eq!(dx7.transform(3), Some(projection));
                            count += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(count, if use_callbacks { 1680 } else { 420 });
}

#[test]
fn terrain_layer_entry_matches_all_native_vectors() {
    enter_vectors(true);
}

#[test]
fn terrain_layer_entry_in_game_caller_matches_initialized_native_vectors() {
    enter_vectors(false);
}

#[test]
fn terrain_layer_entry_reads_the_bound_camera_after_main_restore() {
    // s7j7b-cache.txt, step 6: nonzero words of the seven window projections.
    let restore_projection_words = [
        [
            0xbfa00000, 0x3f200000, 0x40000000, 0xbfe00000, 0x3f80ebbe, 0x3f800000, 0xc0a126ae,
        ],
        [
            0xbfa00000, 0x3f200000, 0x40000000, 0xbfe00000, 0x3f80ebbe, 0x3f800000, 0xc0a126ae,
        ],
        [
            0xbf9fffff, 0x3f200000, 0x3ffffffe, 0xbfe00000, 0x3f80ebbe, 0x3f800000, 0xc0a126ae,
        ],
        [
            0xbfa00000, 0x3f1fffff, 0x40000000, 0xbfdfffff, 0x3f80ebbe, 0x3f800000, 0xc0a126ae,
        ],
        [
            0xbfa00001, 0x3f200001, 0x40000000, 0xbfe00000, 0x3f80ebbe, 0x3f800000, 0xc0a126ae,
        ],
        [
            0xbfa00000, 0x3f200000, 0x40000000, 0xbfe00000, 0x3f80ebbe, 0x3f800000, 0xc0a126ae,
        ],
        [
            0xbfa00000, 0x3f200000, 0x40000000, 0xbfe00000, 0x3f80ebbe, 0x3f800000, 0xc0a126ae,
        ],
    ];
    for opt in 0..8 {
        // Begin with the actual factory, without the binding used by isolated tests.
        let (mut dx7, mut ngi) = started_textures();
        open_terrain_shade_for_test(&mut ngi, &mut dx7);
        let refs = renderer(&ngi)[1];
        let layer = layer_va(&ngi, 0);
        let shade = ngi.terrain_buffers.shade_71f78;
        ngi.prepare_terrain_camera(Some(&MATRIX), FOV, [0, 0, 800, 600], None);
        let mut main = ngi.terrain_view.main;
        assert_eq!(ngi.open_camera_4d4d0(&mut dx7, &mut main), None);
        ngi.terrain_view.main = main;
        let assert_bindings = |ngi: &Ngi, camera: u32| {
            for index in 0..18 {
                let layer = layer_va(ngi, index);
                assert_eq!(ngi.heap.word(layer + 0x90, 0), camera);
                assert_eq!(ngi.heap.word(layer + 0x94, 0), camera + 4);
            }
        };
        assert_bindings(&ngi, main.component_address);
        let initial_words = ngi.heap.blocks[&layer][0xa0 / 4..=0xb4 / 4].to_vec();
        assert_eq!(initial_words, [0xbaadf00d; 6]);
        let selection = ngi.heap.blocks[&shade].clone();
        let ordinary = ngi.begin_terrain_layer(&mut dx7, layer);
        assert_eq!(ordinary.projection, LAYER_P);
        assert_eq!(ngi.terrain_view.layer_globals_71c88, [0xbaadf00d; 6]);
        ngi.end_terrain_layer(&mut dx7, layer);

        let main_component = &mut ngi.terrain_view.main.component;
        main_component[0x230 / 4] = 2;
        main_component[0x28c / 4..0x2a0 / 4].copy_from_slice(&WINDOW_A);
        dx7.view_log.clear();
        let window = ngi.begin_terrain_layer(&mut dx7, layer);
        assert_eq!(window.projection, PROJECTION_A);
        assert_eq!(window.viewport, LAYER_VP);
        assert_eq!(renderer(&ngi)[0x118 / 4] & 255, 0);
        assert_log(&mut dx7, &[(0, &LAYER_VP), (3, &PROJECTION_A)]);
        assert_eq!(ngi.heap.blocks[&shade], selection);
        assert_eq!(ngi.terrain_view.owner_7355c, main.owner_address);
        assert_bindings(&ngi, main.component_address);
        ngi.end_terrain_layer(&mut dx7, layer);

        let mut instrument = ngi.terrain_view.instruments[0];
        instrument.component[0x230 / 4] = 0;
        instrument.component[0x234 / 4] = FOV;
        instrument.component[0x10 / 4..0x20 / 4].copy_from_slice(&[0, 0, 256, 273]);
        instrument.owner[0x60 / 4..0xa0 / 4].copy_from_slice(&MATRIX);
        assert_eq!(ngi.open_camera_4d4d0(&mut dx7, &mut instrument), None);
        ngi.terrain_view.instruments[0] = instrument;
        assert_bindings(&ngi, instrument.component_address);
        let selection = ngi.heap.blocks[&shade].clone();
        let mut main = ngi.terrain_view.main;
        let mut expected_window = WINDOW_A;
        match opt {
            1..=5 => {
                main.component[0x28c / 4 + opt - 1] ^= 1;
                expected_window[opt - 1] ^= 1;
            }
            6..=7 => {
                let this = ngi.world_renderer;
                renderer_mut(&mut ngi.heap, this)[0x38 / 4 + opt - 6] ^= 1;
            }
            _ => {}
        }
        dx7.view_log.clear();
        assert_eq!(ngi.submit_camera_pair(&mut dx7, &mut main), refs);
        ngi.terrain_view.main = main;
        // Ngi32.dll 0x72ba..0x7313 compares seven words without considering
        // the current mode, skipping the store at 0x733f when they match.
        let restored_projection = if opt == 0 {
            CAMERA_P
        } else {
            let mut projection = [0; 16];
            for (index, word) in [0, 5, 8, 9, 10, 11, 14]
                .into_iter()
                .zip(restore_projection_words[opt - 1])
            {
                projection[index] = word;
            }
            projection
        };
        assert_eq!(
            renderer(&ngi)[0x118 / 4] & 255,
            u32::from(opt == 0),
            "opt {opt}"
        );
        assert_eq!(
            &renderer(&ngi)[0x38 / 4..=0x3c / 4],
            &[0x40a00000, 0x442f0000],
            "opt {opt}"
        );
        assert_eq!(
            &renderer(&ngi)[0x40 / 4..=0x50 / 4],
            &expected_window,
            "opt {opt}"
        );
        assert_log(&mut dx7, &[(0, &CAMERA_VP), (3, &restored_projection)]);
        assert_eq!(dx7.viewport(), Some(CAMERA_VP), "opt {opt}");
        assert_eq!(dx7.transform(3), Some(restored_projection), "opt {opt}");
        assert_bindings(&ngi, instrument.component_address);
        let view = ngi.begin_terrain_layer(&mut dx7, layer);
        assert_ne!(view.projection, PROJECTION_A);
        let projection = match opt {
            0 => LAYER_P,
            5 => [
                0x3f7399f5, 0, 0, 0, 0, 0x3fa266a3, 0, 0, 0, 0, 0x3e9d8564, 0x3e9d6896, 0, 0,
                0xbe1d8564, 0,
            ],
            _ => [
                0x3f7399f5, 0, 0, 0, 0, 0x3fa266a3, 0, 0, 0, 0, 0x3e9d8563, 0x3e9d6895, 0, 0,
                0xbe1d8563, 0,
            ],
        };
        let desc_fov = match opt {
            0 => FOV,
            5 => 0x3f200001,
            _ => 0x3f200000,
        };
        assert_eq!(layer_desc(&ngi, 0)[3], desc_fov, "opt {opt}");
        assert_eq!(view.projection, projection, "opt {opt}");
        assert_log(&mut dx7, &[(0, &LAYER_VP), (3, &projection)]);
        assert_eq!(view.viewport, LAYER_VP);
        assert_eq!(renderer(&ngi)[0x118 / 4] & 255, 1);
        assert_eq!(ngi.heap.blocks[&shade], selection);
        assert_eq!(ngi.terrain_view.owner_7355c, instrument.owner_address);
        assert_bindings(&ngi, instrument.component_address);
        assert_eq!(renderer(&ngi)[1], refs);
        assert_eq!(
            &ngi.heap.blocks[&layer][0xa0 / 4..=0xb4 / 4],
            &initial_words
        );
        assert_eq!(ngi.terrain_view.layer_globals_71c88, [0xbaadf00d; 6]);
    }
}
