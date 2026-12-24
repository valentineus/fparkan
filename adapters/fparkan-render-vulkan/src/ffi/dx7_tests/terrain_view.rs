use super::{open_terrain_shade_for_test, profile, started_textures, CtorCom, Dx7, Ngi};
use crate::ffi::terrain_view::{world_viewport, WorldView};
use crate::VulkanStaticCamera;
use fparkan_render::{LegacyD3d7Projection, RawCameraTransform};
use fparkan_terrain::camera_layer::layer_1e940;
use fparkan_x87::ngi32::create::{renderer_mut, renderer_ref};

mod enter;
mod instrument;
mod open;
mod pose;
mod reflections;
mod tables;

// s7-probe.txt and capture-20261213-143345/native.log, 9768, 10131, 11274.
const MATRIX: [u32; 16] = [
    0xb33bbd2e, 0xbf800000, 0, 0x43fa2492, 0x3f800000, 0xb33bbd2e, 0, 0x443bf497, 0, 0, 0x3f800000,
    0x423d0506, 0, 0, 0, 0x3f800000,
];
const DEBUG_BASIS: [u32; 16] = [
    0x3f800000, 0, 0, 0, 0, 0x3f800000, 0, 0, 0, 0, 0, 0xbaadf00d, 0, 0, 0, 0x3f800000,
];
const CAPTURE_BASIS: [u32; 16] = [
    0x3f800000, 0, 0, 0, 0, 0x3f800000, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x3f800000,
];
const VIEW: [u32; 16] = [
    0x3f800000, 0, 0xb33bbd2e, 0, 0x333bbd2e, 0, 0x3f800000, 0, 0x80000000, 0x3f800000, 0, 0,
    0xc3fa2493, 0xc23d0506, 0xc43bf497, 0x3f800000,
];
const CAMERA_P: [u32; 16] = [
    0x3f5e2966, 0, 0, 0, 0, 0x3f941b9a, 0, 0, 0, 0, 0x3f001dce, 0x3efe6712, 0, 0, 0xc0202542, 0,
];
const LAYER_P: [u32; 16] = [
    0x3f5e2966, 0, 0, 0, 0, 0x3f941b9a, 0, 0, 0, 0, 0x3efe95a0, 0x3efe6712, 0, 0, 0xbe7e95a0, 0,
];
const CAMERA_VP: [u32; 6] = [0, 0, 800, 600, 0, 0x3f800000];
const LAYER_VP: [u32; 6] = [0, 0, 800, 600, 0x3dcccccd, 0x3f7d70a4];
const FOV: u32 = 0x3f851eb8;
const CAMERA_STATE: [u32; 17] = [
    0, 0, 800, 600, 800, 600, 0, 0x3f800000, 0x40a00000, 0x442f0000, 0, 0, 0, 0, 0x3f800000, FOV,
    0x3abb3ee7,
];
const LAYER_STATE: [u32; 17] = [
    0, 0, 800, 600, 800, 600, 0x3dcccccd, 0x3f7d70a4, 0x3f000000, 0x442f0000, 0, 0, 0, 0,
    0x3f800000, FOV, 0x3abb3ee7,
];

fn started_layers() -> (Dx7, Ngi) {
    let (mut dx7, mut ngi) = started_textures();
    open_terrain_shade_for_test(&mut ngi, &mut dx7);
    // The isolated 4d3d0 tests start with the main camera's layer binding.
    // Full 4d4d0 calls subsequently write the real selected component.
    let camera = ngi.terrain_view.main.component_address;
    for index in 0..18 {
        let layer = layer_va(&ngi, index);
        ngi.heap.set_word(layer + 0x90, camera, 0);
        ngi.heap.set_word(layer + 0x94, camera + 4, 0);
    }
    (dx7, ngi)
}

fn layer_va(ngi: &Ngi, index: usize) -> u32 {
    let owner = ngi.terrain_buffers.primitive_buffers[0];
    if index < 4 {
        layer_1e940(&ngi.heap, owner, 0, index as u32)
    } else {
        layer_1e940(&ngi.heap, owner, 1, (index - 4) as u32)
    }
}

fn layer_desc(ngi: &Ngi, index: usize) -> [u32; 25] {
    ngi.heap.blocks[&layer_va(ngi, index)][7..32]
        .try_into()
        .unwrap()
}

fn layer_saved(ngi: &Ngi, index: usize) -> [u32; 4] {
    ngi.heap.blocks[&layer_va(ngi, index)][32..36]
        .try_into()
        .unwrap()
}

#[test]
fn terrain_camera_owners_bind_the_first_primitive_buffer() {
    // s7j5-setters.txt O vectors: before the nonzero notification these
    // three fields are zero, afterwards they retain the full DWORDs.
    for kind in [0, 1, 2, 0x80, 0x80000000, 0xffffffff] {
        let (mut dx7, mut ngi) = started_textures();
        for pair in
            std::iter::once(&mut ngi.terrain_view.main).chain(&mut ngi.terrain_view.instruments)
        {
            pair.owner[0x1a0 / 4] = kind;
            assert_eq!(pair.owner[0x184 / 4], 0);
            assert_eq!(
                [
                    pair.component[0x280 / 4],
                    pair.component[0x21c / 4],
                    pair.component[0x220 / 4]
                ],
                [0; 3]
            );
        }
        open_terrain_shade_for_test(&mut ngi, &mut dx7);
        let owner = ngi.terrain_buffers.primitive_buffers[0];
        assert_ne!(owner, 0);
        assert_ne!(owner, ngi.terrain_buffers.primitive_buffers[1]);
        assert_eq!(ngi.heap.word(owner, 0x4d591), 0x10064df0);
        for pair in std::iter::once(&ngi.terrain_view.main).chain(&ngi.terrain_view.instruments) {
            assert_eq!(pair.owner[0x184 / 4], ngi.world_renderer);
            assert_eq!(pair.owner[0x19c / 4], pair.component_address);
            assert_eq!(
                [
                    pair.component[0x280 / 4],
                    pair.component[0x21c / 4],
                    pair.component[0x220 / 4]
                ],
                [kind, ngi.world_renderer, owner]
            );
        }
    }
}

#[test]
fn buffering_camera_initialization_is_preserved_by_owner_binding() {
    // s7j6-cam-init.txt INIT, CTOR k=0 and NEW; the ownership event follows 0x4cef0.
    let (mut dx7, mut ngi) = started_textures();
    let identity = [
        0x3f800000, 0, 0, 0, 0, 0x3f800000, 0, 0, 0, 0, 0x3f800000, 0, 0, 0, 0, 0x3f800000,
    ];
    let mut globals = [0; 28];
    globals[0] = 0x10073470;
    globals[4..20].copy_from_slice(&identity);
    globals[20..26].fill(0x3f800000);
    globals[26] = 0x00010000;
    globals[27] = 0xfff;
    let check_registration = |ngi: &Ngi| {
        assert_eq!(ngi.terrain_view.camera_globals_73460, globals);
        assert_eq!(ngi.terrain_view.camera_atexit_4e690, 0x1004e690);
        assert_eq!(ngi.terrain_view.atexit, 0);
        assert_eq!(ngi.terrain_view.guard_73994, 0);
        assert_eq!(ngi.terrain_view.owner_7355c, 0);
    };
    let check_component = |pair: &crate::ffi::terrain_view::CameraPair,
                           renderer,
                           owner,
                           reflection,
                           rect: [u32; 2],
                           fov| {
        let component = &pair.component;
        let base = pair.component_address;
        let parent = pair.owner_address;
        assert_eq!(
            &component[..4],
            &[0x10066344, 0x10066334, 0x1006632c, parent]
        );
        assert_eq!(&component[0x10 / 4..0x24 / 4], &[0, 0, rect[0], rect[1], 0]);
        assert_eq!(
            &component[0x214 / 4..0x240 / 4],
            &[
                base + 0x30,
                0,
                renderer,
                owner,
                1,
                0,
                0,
                0,
                fov,
                parent + 4,
                parent
            ]
        );
        assert_eq!(&component[0x240 / 4..0x280 / 4], &identity);
        assert_eq!(&component[0x280 / 4..0x28c / 4], &[reflection, 0, 1]);
        assert_eq!(&component[0x2a0 / 4..0x2ac / 4], &[0xfff, 0xfff, 0x48a]);
        assert_eq!(&pair.owner[..2], &[0x100665b4, 0x10066558]);
        assert_eq!(pair.owner[0x134 / 4], 0x10066550);
        assert_eq!(pair.owner[0x184 / 4], renderer);
        assert_eq!(pair.owner[0x198 / 4], base + 8);
        assert_eq!(pair.owner[0x19c / 4], base);
        assert_eq!(pair.wrapper[1..], [parent, parent + 4]);
    };
    check_registration(&ngi);
    assert_eq!(ngi.terrain_view.stack.status, 0);
    assert_eq!(ngi.terrain_view.stack.tags, 0xffff);
    assert_eq!(ngi.terrain_view.stack.st[..7], [[0; 10]; 7]);
    assert_eq!(
        ngi.terrain_view.stack.st[7],
        [0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f]
    );
    let reflections = [0, 0x80000000, 0xffffffff];
    for (pair, reflection) in std::iter::once(&mut ngi.terrain_view.main)
        .chain(&mut ngi.terrain_view.instruments)
        .zip(reflections)
    {
        pair.owner[0x1a0 / 4] = reflection;
        check_component(pair, 0, 0, 0, [320, 200], 0x3f800000);
    }
    open_terrain_shade_for_test(&mut ngi, &mut dx7);
    let owner = ngi.terrain_buffers.primitive_buffers[0];
    let rect = [renderer(&ngi)[0x28 / 4], renderer(&ngi)[0x2c / 4]];
    for (pair, reflection) in std::iter::once(&ngi.terrain_view.main)
        .chain(&ngi.terrain_view.instruments)
        .zip(reflections)
    {
        check_component(
            pair,
            ngi.world_renderer,
            owner,
            reflection,
            rect,
            0x3fd9999a,
        );
    }
    check_registration(&ngi);
    // The repeated notification runs the projection arithmetic. Isolate it
    // on the empty input and zero driver guard band of s7m13-notify.log,
    // N 00000001 00000000 2 00000320 00000258 0 0.
    let driver = ngi.globals.driver_ptr;
    for offset in [0x4b0, 0x4b4, 0x4b8, 0x4bc] {
        ngi.heap.set_word(driver + offset, 0, 0x54b0);
    }
    ngi.terrain_view.stack = fparkan_x87::X87Stack::EMPTY;
    let before = [
        ngi.terrain_view.main,
        ngi.terrain_view.instruments[0],
        ngi.terrain_view.instruments[1],
    ];
    for index in 0..3 {
        let eax = ngi.notify_camera_pair_4fb60(index, 1);
        assert_eq!(eax, (before[index].component_address & !0xff) | 1);
    }
    let after = [
        ngi.terrain_view.main,
        ngi.terrain_view.instruments[0],
        ngi.terrain_view.instruments[1],
    ];
    for (expected, actual) in before.into_iter().zip(after) {
        assert_eq!(actual.owner, expected.owner);
        assert_eq!(actual.component, expected.component);
        assert_eq!(actual.wrapper, expected.wrapper);
        assert_eq!(actual.owner_address, expected.owner_address);
        assert_eq!(actual.component_address, expected.component_address);
    }
    let mut expected = fparkan_x87::X87Stack::EMPTY;
    expected.status = 0x4020;
    expected.st[6] = [0xda, 0x54, 0x5b, 0x8e, 0x7e, 0xa7, 0xf4, 0xa8, 0xfe, 0x3f];
    expected.st[7] = [0, 0, 0, 0, 0, 0xce, 0x27, 0x9b, 0xfd, 0x3f];
    assert_eq!(ngi.terrain_view.stack, expected);
    check_registration(&ngi);
}

fn renderer(ngi: &Ngi) -> &fparkan_x87::ngi32::render::Renderer {
    renderer_ref(&ngi.heap, ngi.world_renderer)
}

fn basis_index(ngi: &Ngi) -> usize {
    let pointer = renderer(ngi)[0x840 / 4];
    assert_eq!(pointer, (ngi.world_renderer + 0x850) & !15);
    ((pointer - ngi.world_renderer) / 4) as usize
}

fn basis(ngi: &Ngi) -> &[u32] {
    let index = basis_index(ngi);
    &renderer(ngi)[index..index + 16]
}

fn assert_state(ngi: &Ngi, kind: u32, state: &[u32; 17]) {
    assert_eq!(renderer(ngi)[0x118 / 4] & 0xff, kind);
    assert_eq!(&renderer(ngi)[0x18 / 4..=0x58 / 4], state);
    assert_eq!(basis(ngi), MATRIX);
}

fn assert_log(dx7: &mut Dx7, calls: &[(u32, &[u32])]) {
    let expected: Vec<_> = calls
        .iter()
        .map(|(tag, words)| (*tag, words.to_vec()))
        .collect();
    assert_eq!(dx7.view_log, expected);
    dx7.view_log.clear();
}

fn table_subset_views<const N: usize>(
    ngi: &mut Ngi,
    dx7: &mut Dx7,
    offset: usize,
    counts: [u32; N],
) -> [Option<WorldView>; N] {
    let mut pending = [0; 18];
    pending[offset..offset + N].copy_from_slice(&counts);
    let owner = ngi.terrain_view.main.component[0x220 / 4];
    let mut views =
        ngi.terrain_layer_views(dx7, |dx7| dx7, |_, _, _| panic!(), owner, 0, &mut pending);
    assert_eq!(pending, [0; 18]);
    let selected = std::array::from_fn(|index| views[offset + index].take());
    assert!(views.iter().all(Option::is_none));
    selected
}

// s7j3-vectors.json, sets[0..32] (identical basis and FoV in all sets).
const SORTED_RAW: [u32; 16] = [
    0x3f293b4f, 0x3f3fe016, 0xbd07f433, 0x43c0b293, 0xbf3f9f2f, 0x3f297547, 0x3d1941fa, 0x444ab03d,
    0x3d4cdff0, 0x38e748b4, 0x3f7fa557, 0x40ddce36, 0, 0, 0, 0x3f800000,
];
const SORTED_VIEW: [u32; 16] = [
    0xbf3fe016, 0xbd07f433, 0x3f293b4f, 0, 0xbf297547, 0x3d1941fa, 0xbf3f9f2f, 0, 0xb8e748b4,
    0x3f7fa557, 0x3d4cdff0, 0, 0x444e6234, 0xc1c3b910, 0x43afe024, 0x3f800000,
];
const SORTED_PROJECTIONS: [[[u32; 16]; 2]; 2] = [
    [
        [
            0x3f4bcc26, 0, 0, 0, 0, 0x3f87dd6f, 0, 0, 0, 0, 0x3f1b09d9, 0x3f1aed7f, 0, 0,
            0xbe9b09d9, 0,
        ],
        [
            0x3f4bcc26, 0, 0, 0, 0, 0x3f87dd6f, 0, 0, 0, 0, 0x3f1af8d4, 0x3f1aed7f, 0, 0,
            0xbdf7f487, 0,
        ],
    ],
    [
        [
            0x3f4bcc26, 0, 0, 0, 0, 0x3f7ebf30, 0, 0, 0, 0, 0x3f1b09d9, 0x3f1aed7f, 0, 0,
            0xbe9b09d9, 0,
        ],
        [
            0x3f4bcc26, 0, 0, 0, 0, 0x3f7ebf30, 0, 0, 0, 0, 0x3f1af8d4, 0x3f1aed7f, 0, 0,
            0xbdf7f487, 0,
        ],
    ],
];
const SORTED_CLIPS: [[[u32; 16]; 2]; 2] = [
    [
        [
            0xbf18bfb4, 0x3d104ebf, 0x3eccfad7, 0x3eccd55b, 0xbf06e722, 0xbd22acb6, 0xbee81981,
            0xbee7ef0f, 0xb8b81f17, 0xbf87ad51, 0x3cf826f0, 0x3cf7f98f, 0x44244c74, 0x41cfbfc6,
            0x4354b96f, 0x4354dfff,
        ],
        [
            0xbf18bfb4, 0x3d104ebf, 0x3ecce456, 0x3eccd55b, 0xbf06e722, 0xbd22acb6, 0xbee80006,
            0xbee7ef0f, 0xb8b81f17, 0xbf87ad51, 0x3cf80bb2, 0x3cf7f98f, 0x44244c74, 0x41cfbfc6,
            0x4354d092, 0x4354dfff,
        ],
    ],
    [
        [
            0xbf18bfb4, 0x3d0749d3, 0x3eccfad7, 0x3eccd55b, 0xbf06e722, 0xbd1881eb, 0xbee81981,
            0xbee7ef0f, 0xb8b81f17, 0xbf7e64f9, 0x3cf826f0, 0x3cf7f98f, 0x44244c74, 0x41c2c3ca,
            0x4354b96f, 0x4354dfff,
        ],
        [
            0xbf18bfb4, 0x3d0749d3, 0x3ecce456, 0x3eccd55b, 0xbf06e722, 0xbd1881eb, 0xbee80006,
            0xbee7ef0f, 0xb8b81f17, 0xbf7e64f9, 0x3cf80bb2, 0x3cf7f98f, 0x44244c74, 0x41c2c3ca,
            0x4354d092, 0x4354dfff,
        ],
    ],
];

#[test]
fn terrain_sorted_views_match_original_for_all_masks() {
    for (size, [width, height]) in [[800, 600], [1280, 1024]].into_iter().enumerate() {
        let vp = [0, 0, width, height, 0x3dcccccd, 0x3f7d70a4];
        let exit_vp = [0, 0, width, height, 0, 0x3f800000];
        for sky in [false, true] {
            for mask in 0..8u32 {
                let (mut dx7, mut ngi) = started_layers();
                let refs = renderer(&ngi)[1];
                let maps = ngi.heap.modules.clone();
                // Renderer construction obtains these words from GetClientRect.
                renderer_mut(&mut ngi.heap, ngi.world_renderer)[0x28 / 4..0x30 / 4]
                    .copy_from_slice(&[width, height]);
                ngi.terrain_camera(
                    &mut dx7,
                    Some(&SORTED_RAW),
                    0x3fa66666,
                    [0, 0, width, height],
                    None,
                );
                let world = ngi.begin_terrain_layer(&mut dx7, layer_va(&ngi, 0));
                ngi.end_terrain_layer(&mut dx7, layer_va(&ngi, 0));
                if sky {
                    ngi.begin_terrain_layer(&mut dx7, layer_va(&ngi, 4));
                    ngi.end_terrain_layer(&mut dx7, layer_va(&ngi, 4));
                }
                let before = *renderer(&ngi);
                let before_p = dx7.transform(3);
                let before_layers: [([u32; 25], [u32; 4]); 3] = std::array::from_fn(|index| {
                    (layer_desc(&ngi, 9 + index), layer_saved(&ngi, 9 + index))
                });
                dx7.view_log.clear();
                let views = table_subset_views::<3>(
                    &mut ngi,
                    &mut dx7,
                    9,
                    std::array::from_fn(|index| (mask >> index) & 1),
                );
                let mut expected_calls: Vec<(u32, &[u32])> = Vec::new();
                let mut last_p = before_p;
                let mut first = true;
                for (index, view) in views.into_iter().enumerate() {
                    let actual_desc = layer_desc(&ngi, 9 + index);
                    let actual_saved = layer_saved(&ngi, 9 + index);
                    if mask & (1 << index) == 0 {
                        assert!(view.is_none());
                        assert_eq!((actual_desc, actual_saved), before_layers[index]);
                        continue;
                    }
                    let view = view.expect("nonempty sorted layer");
                    let effect = usize::from(index == 2);
                    let projection = &SORTED_PROJECTIONS[size][effect];
                    assert_eq!(view.viewport, vp);
                    assert_eq!(view.view, SORTED_VIEW);
                    assert_eq!(&view.projection, projection);
                    assert_eq!(
                        view.vulkan_camera()
                            .unwrap()
                            .clip_from_world
                            .map(f32::to_bits),
                        SORTED_CLIPS[size][effect]
                    );
                    if index != 2 {
                        assert_eq!(view, world);
                    }
                    let saved = if first && sky {
                        [0x442f0000, 0x47435000, 0, 0x3f800000]
                    } else {
                        [0x3f000000, 0x442f0000, 0, 0x3f800000]
                    };
                    assert_eq!(actual_saved, saved);
                    let mut desc = [0; 25];
                    desc[..4].copy_from_slice(&[100, saved[0], saved[1], 0x3fa66666]);
                    desc[6..15].fill(0xbaadf00d);
                    desc[15..21].copy_from_slice(&exit_vp);
                    assert_eq!(actual_desc, desc);
                    expected_calls.push((0, &vp));
                    if (first && sky) || index == 2 {
                        expected_calls.push((3, projection));
                    }
                    expected_calls.push((0, &exit_vp));
                    first = false;
                    last_p = Some(*projection);
                }
                assert_log(&mut dx7, &expected_calls);
                assert_eq!(dx7.viewport(), Some(exit_vp));
                assert_eq!(dx7.transform(3), last_p);
                if mask == 0 {
                    assert_eq!(renderer(&ngi), &before);
                } else {
                    let near = if mask & 4 != 0 {
                        0x3e4ccccd
                    } else {
                        0x3f000000
                    };
                    let expected_r18 = [
                        0, 0, width, height, width, height, 0, 0x3f800000, near, 0x442f0000, 0, 0,
                        0, 0, 0x3f800000, 0x3fa66666, 0x3abb3ee7,
                    ];
                    assert_eq!(&renderer(&ngi)[0x18 / 4..=0x58 / 4], &expected_r18);
                    assert_eq!(basis(&ngi), SORTED_RAW);
                }
                assert_eq!(renderer(&ngi)[1], refs);
                assert_eq!(ngi.heap.modules, maps);

                if size == 0 && mask == 7 && !sky {
                    // 7 -> 9 -> 10: the camera remains on the last projection until the next entry.
                    let near = table_subset_views(&mut ngi, &mut dx7, 13, [1, 1]);
                    assert_eq!(near[0], near[1]);
                    let near_vp = [0, 0, 800, 600, 0, 0x3dcccccd];
                    let near_projection = [
                        0x3f4bcc26, 0, 0, 0, 0, 0x3f87dd6f, 0, 0, 0, 0, 0x3f1bb4cd, 0x3f1aed7f, 0,
                        0, 0xbcf92148, 0,
                    ];
                    for view in near.into_iter().flatten() {
                        assert_eq!(view.viewport, near_vp);
                        assert_eq!(view.view, SORTED_VIEW);
                        assert_eq!(view.projection, near_projection);
                    }
                    assert_log(
                        &mut dx7,
                        &[
                            (0, &near_vp),
                            (3, &near_projection),
                            (0, &exit_vp),
                            (0, &near_vp),
                            (0, &exit_vp),
                        ],
                    );
                    assert_eq!(dx7.viewport(), Some(exit_vp));
                    assert_eq!(dx7.transform(3), Some(near_projection));
                }
            }
        }
    }
}

#[test]
fn terrain_row7_captured_camera_vectors() {
    // s7j3-vectors.json capture: frame, line, mask, basis, view, clip.
    let vectors = r"00000068 00009960 00000006 bf08c7d8 3f582573 3d1f2f93 4400fb01 bf57a932 bf092987 3d5f7114 445dae40 3d88fa75 bb6b9115 3f7f5f78 403ea9fa 00000000 00000000 00000000 3f800000 bf582573 3d1f2f93 bf08c7d8 00000000 3f092987 3d5f7114 bf57a932 00000000 3b6b9115 3f7f5f78 3d88fa75 00000000 c21e03e8 c28ec9dd 447f9d23 3f800000 bf2c1210 bd28f78f bea59a56 bea58e3a 3eda629f bd6d2bce bf028d67 bf0283db 3b3b87e6 bf87883c 3d25d79d 3d25cb7c c1fb9637 42978feb 441ab53b 441ab1aa
0000006a 00009fb3 00000006 bf2e2c55 3f3b94be 3bed7bfc 43f8450a bf3b2f6c bf2e07b0 3d620a02 444f65a9 3d39caf4 3d042304 3f7f8fca 40415709 00000000 00000000 00000000 3f800000 bf3b94be 3bed7bfc bf2e2c55 00000000 3f2e07b0 3d620a02 bf3b2f6c 00000000 bd042304 3f7f8fca 3d39caf4 00000000 c34806fc c2519502 446c11de 3f800000 bf155489 bbfc139a bed2dfed bed2d081 3f0a8ae1 bd6fed97 bee2a0f0 bee2905d bcd26247 bf87a1e1 3ce0f15b 3ce0e0e8 c31f3d0d 425e75b9 440ee074 440eddc1
0000006b 0000a0bc 00000006 be12fbeb 3f7d4810 bc8fd8a2 43ec9875 bf7cebf5 be11bb75 3d6d8c3a 4448d219 3d60d626 3cd25f74 3f7f772c 403fc6e6 00000000 00000000 00000000 3f800000 bf7d4810 bc8fd8a2 be12fbeb 00000000 3e11bb75 3d6d8c3a bf7cebf5 00000000 bcd25f74 3f7f772c 3d60d626 00000000 43b0f618 c2251230 4457585c 3f800000 bf49a220 3c98af54 bdb1f4d2 bdb1e7cf 3de807ba bd7c24d7 bf191bc7 bf191095 bca77974 bf8794d1 3d081b5d 3d081169 438ce043 422f36bf 440254b7 440252ef
0000006d 0000a519 00000007 3f231819 3f450393 bd223e80 43e2edd2 bf4469fd 3f23669f 3d770f85 44420322 3d92e2a5 bc03b6f9 3f7f4227 40402cd8 00000000 00000000 00000000 3f800000 bf450393 bd223e80 3f231819 00000000 bf23669f 3d770f85 bf4469fd 00000000 3c03b6f9 3f7f4227 3d92e2a5 00000000 44532650 c1fe9b76 43990718 3f800000 bf1cd6f2 3d2c3698 3ec5760b 3ec5679b bf0214ae bd831ee3 beedcd57 beedbbf4 3bd1b642 bf8778ad 3d31d639 3d31c938 442817c3 42072036 43392705 43393878
0000006e 0000adf6 00000007 3f3303eb 3f36dcd0 bcde54f2 43e25679 bf36a4a9 3f33308e 3d01bd40 443ff431 3d2a7436 bb36a5cd 3f7fc44e 403de850 00000000 00000000 00000000 3f800000 bf36dcd0 bcde54f2 3f3303eb 00000000 bf33308e 3d01bd40 bf36a4a9 00000000 3b36a5cd 3f7fc44e 3d2a7436 00000000 445731fa c16ffcbb 436720d2 3f800000 bf1192ec 3cebfe37 3ed8bcb7 3ed8acde bf0ea666 bd09b60b bedd2129 bedd10fd 3b116721 bf87bdc0 3cce5f2c 3cce5015 442b503d 417ebbb8 430bcb67 430be02a";
    let (mut dx7, mut ngi) = started_layers();
    for vector in vectors.lines() {
        let words: Vec<u32> = vector
            .split_whitespace()
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect();
        let line = words[1];
        let mask = words[2];
        ngi.terrain_camera(
            &mut dx7,
            Some(words[3..19].try_into().unwrap()),
            0x3fa66666,
            [0, 0, 800, 600],
            None,
        );
        let world = ngi.begin_terrain_layer(&mut dx7, layer_va(&ngi, 0));
        ngi.end_terrain_layer(&mut dx7, layer_va(&ngi, 0));
        let views = table_subset_views::<3>(
            &mut ngi,
            &mut dx7,
            9,
            std::array::from_fn(|index| (mask >> index) & 1),
        );
        for (index, view) in views.iter().enumerate().take(2) {
            if mask & (1 << index) != 0 {
                assert_eq!(view.as_ref(), Some(&world));
            } else {
                assert!(view.is_none());
            }
        }
        let view = views[2].as_ref().unwrap();
        compare_row(line, "row 7 viewport", &view.viewport, &LAYER_VP);
        compare_row(
            line,
            "row 7 projection",
            &view.projection,
            &SORTED_PROJECTIONS[0][1],
        );
        compare_row(line, "row 7 view", &view.view, &words[19..35]);
        compare_row(
            line,
            "row 7 clip",
            &view
                .vulkan_camera()
                .unwrap()
                .clip_from_world
                .map(f32::to_bits),
            &words[35..51],
        );
        assert_eq!(dx7.viewport(), Some(CAMERA_VP));
        assert_eq!(dx7.transform(3), Some(view.projection));
    }
}

#[test]
fn first_camera_and_world_layer() {
    let (mut dx7, mut ngi) = started_layers();
    let refs = renderer(&ngi)[1];
    let maps = ngi.heap.modules.clone();
    let blocks = ngi.heap.blocks.len();
    assert_eq!(basis(&ngi), DEBUG_BASIS);
    assert_eq!(ngi.control_word, 0x007f);
    dx7.view_log.clear();
    assert_eq!(
        ngi.terrain_camera(&mut dx7, Some(&MATRIX), FOV, [0, 0, 800, 600], None),
        refs
    );
    assert_log(&mut dx7, &[(3, &CAMERA_P), (2, &VIEW)]);
    assert_state(&ngi, 1, &CAMERA_STATE);
    assert_eq!(dx7.viewport(), Some(CAMERA_VP));
    assert_eq!(dx7.transform(2), Some(VIEW));
    assert_eq!(dx7.transform(3), Some(CAMERA_P));
    ngi.terrain_camera(&mut dx7, Some(&MATRIX), FOV, [0, 0, 800, 600], None);
    assert_log(&mut dx7, &[]);
    assert_eq!(
        ngi.terrain_camera(&mut dx7, None, FOV, [0, 0, 800, 600], None),
        refs
    );
    assert_log(&mut dx7, &[]);
    assert_state(&ngi, 1, &CAMERA_STATE);
    let preserved = std::array::from_fn::<_, 9, _>(|index| 0xc0de0006 + index as u32);
    let layer = layer_va(&ngi, 0);
    ngi.heap.blocks.get_mut(&layer).unwrap()[7 + 6..7 + 15].copy_from_slice(&preserved);
    let world = ngi.begin_terrain_layer(&mut dx7, layer_va(&ngi, 0));
    assert_log(&mut dx7, &[(0, &LAYER_VP), (3, &LAYER_P)]);
    assert_state(&ngi, 1, &LAYER_STATE);
    assert_eq!(world.viewport, LAYER_VP);
    assert_eq!(world.view, VIEW);
    assert_eq!(world.projection, LAYER_P);
    assert_eq!(
        layer_desc(&ngi, 0),
        [
            100, 0x3f000000, 0x442f0000, FOV, 0, 0, 0xc0de0006, 0xc0de0007, 0xc0de0008, 0xc0de0009,
            0xc0de000a, 0xc0de000b, 0xc0de000c, 0xc0de000d, 0xc0de000e, 0, 0, 800, 600, 0x3dcccccd,
            0x3f7d70a4, 0, 0, 0, 0
        ]
    );
    assert_eq!(
        layer_saved(&ngi, 0),
        [0x40a00000, 0x442f0000, 0, 0x3f800000]
    );
    let clip = world
        .vulkan_camera()
        .unwrap()
        .clip_from_world
        .map(f32::to_bits);
    let legacy = VulkanStaticCamera::from_legacy_d3d7(
        RawCameraTransform { words: MATRIX },
        LegacyD3d7Projection {
            viewport: [0, 0, 800, 600],
            near_plane: 0.5,
            far_plane: 700.0,
            field_of_view_radians: f32::from_bits(FOV),
        },
    )
    .unwrap();
    assert_eq!(clip, legacy.clip_from_world.map(f32::to_bits));
    let vp = world_viewport(world.viewport);
    assert_eq!([vp.x, vp.y, vp.width, vp.height], [0.5, 0.5, 800.0, 600.0]);
    assert_eq!(
        [vp.min_depth.to_bits(), vp.max_depth.to_bits()],
        LAYER_VP[4..]
    );
    ngi.end_terrain_layer(&mut dx7, layer_va(&ngi, 0));
    assert_log(&mut dx7, &[(0, &CAMERA_VP)]);
    let mut state = LAYER_STATE;
    state[6..8].copy_from_slice(&CAMERA_VP[4..]);
    assert_state(&ngi, 1, &state);
    assert_eq!(dx7.transform(2), Some(VIEW));
    assert_eq!(dx7.transform(3), Some(LAYER_P));
    assert_eq!(dx7.viewport(), Some(CAMERA_VP));
    assert_eq!(renderer(&ngi)[1], refs);
    let desc = layer_desc(&ngi, 0);
    assert_eq!([desc[1], desc[2], desc[19], desc[20]], layer_saved(&ngi, 0));
    assert_eq!(&desc[6..15], &preserved);
    assert_eq!(ngi.heap.modules, maps);
    assert_eq!(ngi.heap.blocks.len(), blocks);
}

#[test]
fn auxiliary_camera_offcentre_and_null_renderer() {
    let (mut dx7, mut ngi) = started_layers();
    let refs = renderer(&ngi)[1];
    let maps = ngi.heap.modules.clone();
    dx7.view_log.clear();
    ngi.terrain_camera(&mut dx7, Some(&MATRIX), FOV, [0, 0, 800, 600], None);
    assert_log(&mut dx7, &[(3, &CAMERA_P), (2, &VIEW)]);
    ngi.begin_terrain_layer(&mut dx7, layer_va(&ngi, 0));
    assert_log(&mut dx7, &[(0, &LAYER_VP), (3, &LAYER_P)]);
    ngi.end_terrain_layer(&mut dx7, layer_va(&ngi, 0));
    assert_log(&mut dx7, &[(0, &CAMERA_VP)]);
    let aux_p = [
        0x3f4b1934, 0, 0, 0, 0, 0x3f4b1934, 0, 0, 0, 0, 0x3f1cf6cf, 0x3f1bd7ca, 0, 0, 0xc0443483, 0,
    ];
    let aux_vp = [629, 394, 160, 160, 0, 0x3f800000];
    ngi.terrain_camera(
        &mut dx7,
        Some(&MATRIX),
        0x3fa78d36,
        [629, 394, 789, 554],
        None,
    );
    assert_log(&mut dx7, &[(0, &aux_vp), (3, &aux_p)]);
    assert_state(
        &ngi,
        1,
        &[
            629, 394, 789, 554, 800, 600, 0, 0x3f800000, 0x40a00000, 0x442f0000, 0, 0, 0, 0,
            0x3f800000, 0x3fa78d36, 0x3abb3ee7,
        ],
    );

    let aux_layer_vp = [629, 394, 160, 160, 0x3dcccccd, 0x3f7d70a4];
    let aux_layer_p = [
        0x3f4b1934, 0, 0, 0, 0, 0x3f4b1934, 0, 0, 0, 0, 0x3f1bf44f, 0x3f1bd7ca, 0, 0, 0xbe9bf44f, 0,
    ];
    let aux = ngi.begin_terrain_layer(&mut dx7, layer_va(&ngi, 0));
    assert_log(&mut dx7, &[(0, &aux_layer_vp), (3, &aux_layer_p)]);
    assert_eq!(aux.viewport, aux_layer_vp);
    assert_eq!(aux.projection, aux_layer_p);
    assert_eq!(aux.view, VIEW);
    ngi.end_terrain_layer(&mut dx7, layer_va(&ngi, 0));
    assert_log(&mut dx7, &[(0, &aux_vp)]);

    let window = [0xbf000000, 0x3f400000, 0xbf800000, 0x40000000, 0x3f200000];
    let rect = [7, 5, 647, 365];
    let off_vp = [7, 5, 640, 360, 0, 0x3f800000];
    let off_p = [
        0xbfa00000, 0, 0, 0, 0, 0x3f200000, 0, 0, 0x40000000, 0xbfe00000, 0x3f80ebbe, 0x3f800000,
        0, 0, 0xc0a126ae, 0,
    ];
    assert_eq!(
        ngi.terrain_camera(&mut dx7, Some(&MATRIX), 0x3fa78d36, rect, Some(window)),
        refs
    );
    assert_log(&mut dx7, &[(0, &off_vp), (3, &off_p)]);
    let off_state = [
        7, 5, 647, 365, 800, 600, 0, 0x3f800000, 0x40a00000, 0x442f0000, 0xbf000000, 0x3f400000,
        0xbf800000, 0x40000000, 0x3f200000, 0x3fa78d36, 0x3abb3ee7,
    ];
    assert_state(&ngi, 0, &off_state);
    let off_layer_vp = [7, 5, 640, 360, 0x3dcccccd, 0x3f7d70a4];
    let off_layer_p = [
        0xbfa00000, 0, 0, 0, 0, 0x3f200000, 0, 0, 0x40000000, 0xbfe00000, 0x3f80176c, 0x3f800000,
        0, 0, 0xbf00176c, 0,
    ];
    let preserved = std::array::from_fn::<_, 9, _>(|index| 0xc0de0006 + index as u32);
    let layer = layer_va(&ngi, 0);
    ngi.heap.blocks.get_mut(&layer).unwrap()[7 + 6..7 + 15].copy_from_slice(&preserved);
    let world = ngi.begin_terrain_layer(&mut dx7, layer_va(&ngi, 0));
    assert_log(&mut dx7, &[(0, &off_layer_vp), (3, &off_layer_p)]);
    assert_eq!(world.viewport, off_layer_vp);
    assert_eq!(world.projection, off_layer_p);
    assert_eq!(world.view, VIEW);
    let mut post = off_state;
    post[6..9].copy_from_slice(&[0x3dcccccd, 0x3f7d70a4, 0x3f000000]);
    assert_state(&ngi, 0, &post);
    assert_eq!(
        layer_desc(&ngi, 0),
        [
            100, 0x3f000000, 0x442f0000, 0x3f200000, 0, 0, 0xc0de0006, 0xc0de0007, 0xc0de0008,
            0xc0de0009, 0xc0de000a, 0xc0de000b, 0xc0de000c, 0xc0de000d, 0xc0de000e, 7, 5, 640, 360,
            0x3dcccccd, 0x3f7d70a4, 0xbf000000, 0x3f400000, 0xbf800000, 0x40000000
        ]
    );
    assert_eq!(
        layer_saved(&ngi, 0),
        [0x40a00000, 0x442f0000, 0, 0x3f800000]
    );
    ngi.end_terrain_layer(&mut dx7, layer_va(&ngi, 0));
    assert_log(&mut dx7, &[(0, &off_vp)]);
    post[6..8].copy_from_slice(&off_vp[4..]);
    assert_state(&ngi, 0, &post);
    assert_eq!(dx7.transform(3), Some(off_layer_p));
    ngi.terrain_camera(&mut dx7, Some(&MATRIX), 0x3fa66666, rect, None);
    let perspective_p = [
        0x3f4bcc26, 0, 0, 0, 0, 0x3fb5273f, 0, 0, 0, 0, 0x3f1c0ad4, 0x3f1aed7f, 0, 0, 0xc0430d89, 0,
    ];
    assert_log(&mut dx7, &[(3, &perspective_p)]);
    post[8] = 0x40a00000;
    post[15] = 0x3fa66666;
    assert_state(&ngi, 1, &post);
    let perspective_layer_p = [
        0x3f4bcc26, 0, 0, 0, 0, 0x3fb5273f, 0, 0, 0, 0, 0x3f1b09d9, 0x3f1aed7f, 0, 0, 0xbe9b09d9, 0,
    ];
    let perspective = ngi.begin_terrain_layer(&mut dx7, layer_va(&ngi, 0));
    assert_log(&mut dx7, &[(0, &off_layer_vp), (3, &perspective_layer_p)]);
    assert_eq!(perspective.viewport, off_layer_vp);
    assert_eq!(perspective.projection, perspective_layer_p);
    assert_eq!(perspective.view, VIEW);
    ngi.end_terrain_layer(&mut dx7, layer_va(&ngi, 0));
    assert_log(&mut dx7, &[(0, &off_vp)]);
    assert_eq!(renderer(&ngi)[1], refs);
    assert_eq!(ngi.heap.modules, maps);

    // niGet3DRender returns null before dispatching or releasing a reference.
    ngi.drivers.renderer = 0;
    let before = ngi.heap.blocks.clone();
    assert_eq!(
        ngi.terrain_camera(&mut dx7, Some(&MATRIX), FOV, rect, None),
        0
    );
    assert_log(&mut dx7, &[]);
    assert_eq!(ngi.heap.blocks, before);
    assert_eq!(ngi.heap.modules, maps);
}

#[test]
fn null_renderer_preserves_camera_fld_exception() {
    use fparkan_x87::X87Stack;

    // GOG s7l1-after.txt, E and C -> N: isolated 0x4d3d0 with null
    // renderer, before and after GetShade without reflection textures.
    // The latter stack comes from the complete original constructor.
    let mut after_shade = X87Stack::EMPTY;
    after_shade.status = 0x0020;
    after_shade.st[5] = [0, 0, 0, 0, 0, 0xd9, 0x57, 0xbf, 0xfe, 0x3f];
    after_shade.st[6] = [0xde, 0xa5, 0x8c, 0xcc, 0x1d, 0x15, 0xef, 0xc3, 0xfd, 0x3f];
    after_shade.st[7] = [0, 0, 0, 0, 0, 0xec, 0xab, 0xdf, 0xfe, 0x3f];
    for (input, status) in [(X87Stack::EMPTY, 0x0001), (after_shade, 0x0021)] {
        let (mut dx7, mut ngi) = started_layers();
        ngi.drivers.renderer = 0;
        ngi.terrain_view.stack = input;
        dx7.view_log.clear();
        let before = ngi.heap.blocks.clone();
        let maps = ngi.heap.modules.clone();
        assert_eq!(
            ngi.terrain_camera(&mut dx7, None, 0x7f812345, [0, 0, 800, 600], None),
            0
        );
        let mut expected = input;
        expected.status = status;
        expected.st[7] = [0, 0, 0, 0, 0, 0x45, 0x23, 0xc1, 0xff, 0x7f];
        assert_eq!(ngi.terrain_view.stack, expected);
        assert_log(&mut dx7, &[]);
        assert_eq!(ngi.heap.blocks, before);
        assert_eq!(ngi.heap.modules, maps);
    }
}

fn compare_row(line: u32, field: &str, actual: &[u32], expected: &[u32]) {
    assert_eq!(
        actual.len(),
        expected.len(),
        "capture line {line} {field} length"
    );
    for (index, (&actual, &expected)) in actual.iter().zip(expected).enumerate() {
        assert_eq!(
            actual, expected,
            "capture line {line} {field}[{index}]: actual {actual:08x}, expected {expected:08x}"
        );
    }
}

#[test]
#[ignore]
fn terrain_view_trace_matches_original() {
    let trace = std::env::var("FPARKAN_VIEW_TRACE").expect("FPARKAN_VIEW_TRACE");
    let text = std::fs::read_to_string(trace).unwrap();
    let rows: Vec<Vec<u32>> = text
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| {
            line.split_whitespace()
                .map(|word| u32::from_str_radix(word, 16).unwrap())
                .collect()
        })
        .collect();
    assert!(matches!(rows.len(), 507 | 33));
    let (mut dx7, mut ngi) = started_layers();
    assert_eq!(basis(&ngi), DEBUG_BASIS);
    assert_eq!(&rows[0][21..37], CAPTURE_BASIS);
    // The live non-debug startup leaves a different complete input basis.
    // Supply it once before the first 0x7170, as proved by both GOG probes.
    let index = basis_index(&ngi);
    renderer_mut(&mut ngi.heap, ngi.world_renderer)[index..index + 16]
        .copy_from_slice(&rows[0][21..37]);
    let maps = ngi.heap.modules.clone();
    let mut sky_layers = 0;
    for row in &rows {
        let index = row[0] as usize;
        let words = &row[1..];
        let line = words[0];
        let flags = words[1];
        let r = renderer(&ngi);
        compare_row(line, "mode", &[r[0x118 / 4] & 0xff], &words[2..3]);
        compare_row(line, "R18", &r[0x18 / 4..=0x58 / 4], &words[3..20]);
        compare_row(line, "basis", basis(&ngi), &words[20..36]);
        let d = &words[36..61];
        dx7.view_log.clear();
        match flags {
            0xb => {
                assert_eq!(row[0], u32::MAX);
                let matrix = (d[5] != 0).then(|| words[61..77].try_into().unwrap());
                let rect = [
                    d[15],
                    d[16],
                    d[15].wrapping_add(d[17]),
                    d[16].wrapping_add(d[18]),
                ];
                ngi.terrain_camera(&mut dx7, matrix.as_ref(), d[3], rect, None);
            }
            9 => {
                assert!(index < 18);
                compare_row(
                    line,
                    "layer params",
                    &ngi.heap.blocks[&layer_va(&ngi, index)][2..6],
                    &[d[1], d[2], d[19], d[20]],
                );
                ngi.begin_terrain_layer(&mut dx7, layer_va(&ngi, index));
                sky_layers += usize::from(index == 4);
            }
            8 => ngi.end_terrain_layer(&mut dx7, layer_va(&ngi, index)),
            _ => panic!("capture line {line} unexpected flags {flags:x}"),
        }
        assert_eq!(
            dx7.view_log.len(),
            words[77] as usize,
            "capture line {line} call count"
        );
        let mut offset = 78;
        for (tag, payload) in &dx7.view_log {
            compare_row(line, "tag", &[*tag], &words[offset..offset + 1]);
            offset += 1;
            let length = if *tag == 0 { 6 } else { 16 };
            compare_row(
                line,
                "call payload",
                payload,
                &words[offset..offset + length],
            );
            offset += length;
        }
        assert_eq!(offset, words.len(), "capture line {line} trailing data");
        assert_eq!(ngi.heap.modules, maps, "capture line {line} leaked map");
    }
    assert_eq!(sky_layers, if rows.len() == 507 { 30 } else { 2 });
    eprintln!(
        "matched {} original view entries, state and ordered calls ({} sky layers)",
        rows.len(),
        sky_layers
    );
}

#[test]
fn ordered_world_sky_world_layers() {
    // Terrain.dll 0x4d3d0 and 0x25490: camera, world 0, world 2, sky 4, scene 8.
    let (mut dx7, mut ngi) = started_layers();
    let refs = renderer(&ngi)[1];
    let maps = ngi.heap.modules.clone();
    let blocks = ngi.heap.blocks.len();
    assert_eq!(
        std::array::from_fn::<_, 18, _>(|index| ngi.heap.word(layer_va(&ngi, index), 0x1ea40)),
        [
            0x10064cd4, 0x10064cd4, 0x10064cd4, 0x10064cd4, 0x10064d64, 0x10064d64, 0x10064d64,
            0x10064d64, 0x10064d64, 0x10064d34, 0x10064d04, 0x10064d04, 0x10064d64, 0x10064cd4,
            0x10064d64, 0x10064cd4, 0x10064ca4, 0x10064d64
        ]
    );
    dx7.view_log.clear();
    ngi.terrain_camera(&mut dx7, Some(&MATRIX), FOV, [0, 0, 800, 600], None);
    assert_log(&mut dx7, &[(3, &CAMERA_P), (2, &VIEW)]);
    let world = ngi.begin_terrain_layer(&mut dx7, layer_va(&ngi, 0));
    assert_log(&mut dx7, &[(0, &LAYER_VP), (3, &LAYER_P)]);
    assert_eq!(world.viewport, LAYER_VP);
    assert_eq!(world.projection, LAYER_P);
    assert_eq!(world.view, VIEW);
    ngi.end_terrain_layer(&mut dx7, layer_va(&ngi, 0));
    assert_log(&mut dx7, &[(0, &CAMERA_VP)]);
    let world = ngi.begin_terrain_layer(&mut dx7, layer_va(&ngi, 2));
    assert_log(&mut dx7, &[(0, &LAYER_VP)]);
    assert_eq!(world.projection, LAYER_P);
    assert_eq!(world.viewport, LAYER_VP);
    assert_eq!(world.view, VIEW);
    ngi.end_terrain_layer(&mut dx7, layer_va(&ngi, 2));
    assert_log(&mut dx7, &[(0, &CAMERA_VP)]);
    let sky = ngi.begin_terrain_layer(&mut dx7, layer_va(&ngi, 4));
    let sky_p = [
        0x3f5e2966, 0, 0, 0, 0, 0x3f941b9a, 0, 0, 0, 0, 0x3f0101e6, 0x3efe6712, 0, 0, 0xc3b06098, 0,
    ];
    let sky_request = [0, 0, 800, 600, 0x3f800000, 0x3f800000];
    let sky_device = [0, 0, 800, 600, 0x3f7fbe77, 0x3f800000];
    assert_log(&mut dx7, &[(0, &sky_request), (3, &sky_p)]);
    assert_eq!(sky.viewport, sky_device);
    assert_eq!(sky.view, VIEW);
    assert_eq!(sky.projection, sky_p);
    let sky_clip = sky
        .vulkan_camera()
        .unwrap()
        .clip_from_world
        .map(f32::to_bits);
    let legacy_sky = VulkanStaticCamera::from_legacy_d3d7(
        RawCameraTransform { words: MATRIX },
        LegacyD3d7Projection {
            viewport: [0, 0, 800, 600],
            near_plane: 700.0,
            far_plane: 50000.0,
            field_of_view_radians: f32::from_bits(FOV),
        },
    )
    .unwrap();
    assert_eq!(sky_clip, legacy_sky.clip_from_world.map(f32::to_bits));
    assert_ne!(
        sky_clip,
        world
            .vulkan_camera()
            .unwrap()
            .clip_from_world
            .map(f32::to_bits)
    );

    assert_eq!(dx7.viewport(), Some(sky_device));
    let mut sky_state = CAMERA_STATE;
    sky_state[6..10].copy_from_slice(&[0x3f800000, 0x3f800000, 0x442f0000, 0x47435000]);
    sky_state[16] = 0x37a7c5ac;
    assert_state(&ngi, 1, &sky_state);
    assert_eq!(
        layer_saved(&ngi, 4),
        [0x3f000000, 0x442f0000, 0, 0x3f800000]
    );
    ngi.end_terrain_layer(&mut dx7, layer_va(&ngi, 4));
    assert_log(&mut dx7, &[(0, &CAMERA_VP)]);
    sky_state[6] = 0;
    assert_state(&ngi, 1, &sky_state);
    assert_eq!(dx7.viewport(), Some(CAMERA_VP));
    assert_eq!(dx7.transform(2), Some(VIEW));
    assert_eq!(dx7.transform(3), Some(sky_p));
    let world = ngi.begin_terrain_layer(&mut dx7, layer_va(&ngi, 8));
    assert_log(&mut dx7, &[(0, &LAYER_VP), (3, &LAYER_P)]);
    assert_eq!(world.viewport, LAYER_VP);
    assert_eq!(world.projection, LAYER_P);
    assert_eq!(world.view, VIEW);
    ngi.end_terrain_layer(&mut dx7, layer_va(&ngi, 8));
    assert_log(&mut dx7, &[(0, &CAMERA_VP)]);
    assert_eq!(renderer(&ngi)[1], refs);
    assert_eq!(ngi.heap.modules, maps);
    assert_eq!(ngi.heap.blocks.len(), blocks);
}

#[test]
fn direct3d_viewport_depth_copy() {
    // D3DIM700.DLL 0x12dc0 and 0x12826, SetViewport/GetViewport.
    let (mut dx7, _) = started_textures();
    let vectors = [
        ([0x00000000, 0x3f800000], [0x00000000, 0x3f800000]),
        ([0x3dcccccd, 0x3f7d70a4], [0x3dcccccd, 0x3f7d70a4]),
        ([0x00000000, 0x3dcccccd], [0x00000000, 0x3dcccccd]),
        ([0x3f800000, 0x3f800000], [0x3f7fbe77, 0x3f800000]),
        ([0x00000000, 0x00000000], [0x00000000, 0x3a83126f]),
        ([0x3f000000, 0x3f000000], [0x3eff7cee, 0x3f000000]),
        ([0x3f7ff972, 0x3f800000], [0x3f7fbe77, 0x3f800000]),
        ([0x3f7fbe77, 0x3f800000], [0x3f7fbe77, 0x3f800000]),
        ([0x3f7fbe75, 0x3f800000], [0x3f7fbe75, 0x3f800000]),
        ([0x3f00068e, 0x3f000d1b], [0x3eff9724, 0x3f000d1b]),
        ([0x00000000, 0x3a03126f], [0x00000000, 0x3a83126f]),
        ([0x3f7ff972, 0x3f7ffcb9], [0x3f7fbb30, 0x3f7ffcb9]),
        ([0x3e800000, 0x3dcccccd], [0x3e800000, 0x3e808312]),
        ([0x3d99999a, 0x3d99999a], [0x3d99999a, 0x3d9ba5e4]),
        ([0x3efff2e5, 0x3f000000], [0x3eff7cee, 0x3f000000]),
        ([0x3f000000, 0x3efff2e5], [0x3f000000, 0x3f004189]),
        ([0x3efae148, 0x3efae148], [0x3efae148, 0x3efb645a]),
        ([0x3f00068e, 0x3f00068e], [0x3eff8a0a, 0x3f00068e]),
        ([0x3ecccccd, 0x3ecccccd], [0x3ecccccd, 0x3ecd4fdf]),
        ([0x3f666666, 0x3ecccccd], [0x3f666666, 0x3f66a7ef]),
        ([0x3f800000, 0x00000000], [0x3f800000, 0x3f8020c5]),
        ([0x3efffeb0, 0x3f0000a8], [0x3eff7e3e, 0x3f0000a8]),
        ([0x3ecccccd, 0x3ecd4e90], [0x3ecccccd, 0x3ecd4fdf]),
        ([0x3f000000, 0x3f004188], [0x3efffffe, 0x3f004188]),
        ([0x3f000000, 0x3f004189], [0x3f000000, 0x3f004189]),
        ([0x3f0ccccd, 0x3f0d0e56], [0x3f0ccccd, 0x3f0d0e56]),
    ];
    for (input, expected) in vectors {
        let request = [7, 5, 640, 360, input[0], input[1]];
        dx7.view_log.clear();
        assert_eq!(dx7.device_set_viewport(profile::DEVICE, &request), 0);
        assert_eq!(request, [7, 5, 640, 360, input[0], input[1]]);
        assert_log(&mut dx7, &[(0, &request)]);
        assert_eq!(
            dx7.viewport(),
            Some([7, 5, 640, 360, expected[0], expected[1]])
        );
    }
}

// s7c-compare.txt, capture 20261213-143345, frame 2.
#[test]
fn primary_camera_near_layers_match_original() {
    const RAW: [u32; 16] = [
        0xbf47c9a3, 0x3f200761, 0x384d70a0, 0x43d772e9, 0xbf2002cb, 0xbf47cf5e, 0x382489b1,
        0x443cf754, 0x38839b48, 0, 0x3f7ff607, 0x401cdf36, 0, 0, 0, 0x3f800000,
    ];
    const V: [u32; 16] = [
        0xbf200761, 0x384d70a0, 0xbf47c9a3, 0, 0x3f47cf5e, 0x382489b1, 0xbf2002cb, 0, 0x80000000,
        0x3f7ff607, 0x38839b48, 0, 0xc3a04ca1, 0xc02018b6, 0x444a2ea5, 0x3f800000,
    ];
    const P: [u32; 16] = [
        0x3f4bcc26, 0, 0, 0, 0, 0x3f87dd6f, 0, 0, 0, 0, 0x3f1bb4cd, 0x3f1aed7f, 0, 0, 0xbcf92148, 0,
    ];
    const CLIP: [u32; 16] = [
        0xbefecaef, 0xb85a102f, 0xbef3085f, 0xbef1d14a, 0x3f1f10c6, 0xb82ea5dd, 0xbec2a566,
        0xbec1ac40, 0, 0xbf87d824, 0x382017ee, 0x381f4b03, 0xc37f3931, 0x4029ef05, 0x43f5ee2c,
        0x43f4b741,
    ];
    const VP: [u32; 6] = [0, 0, 800, 600, 0, 0x3dcccccd];
    const EXIT: [u32; 6] = [0, 0, 800, 600, 0, 0x3f800000];
    const STATE: [u32; 17] = [
        0, 0, 800, 600, 800, 600, 0, 0x3f800000, 0x3d4ccccd, 0x41200000, 0, 0, 0, 0, 0x3f800000,
        0x3fa66666, 0x3dcccccd,
    ];
    for nonempty in [[true, true], [true, false], [false, true], [false, false]] {
        let (mut dx7, mut ngi) = started_layers();
        ngi.terrain_camera(&mut dx7, Some(&RAW), 0x3fa66666, [0, 0, 800, 600], None);
        let world = ngi.begin_terrain_layer(&mut dx7, layer_va(&ngi, 0));
        ngi.end_terrain_layer(&mut dx7, layer_va(&ngi, 0));
        let sky = ngi.begin_terrain_layer(&mut dx7, layer_va(&ngi, 4));
        ngi.end_terrain_layer(&mut dx7, layer_va(&ngi, 4));
        assert_eq!(
            &renderer(&ngi)[0x38 / 4..=0x3c / 4],
            &[0x442f0000, 0x47435000]
        );
        dx7.view_log.clear();
        let views = table_subset_views(&mut ngi, &mut dx7, 13, nonempty.map(u32::from));
        if let [Some(first), Some(second)] = &views {
            assert_eq!(first, second);
        }
        let viewports = views
            .each_ref()
            .map(|view| view.as_ref().map(|view| view.viewport));

        let mut calls: Vec<(u32, &[u32])> = Vec::new();
        for (index, used) in nonempty.into_iter().enumerate() {
            if used {
                calls.push((0, &VP));
                if calls.len() == 1 {
                    calls.push((3, &P));
                }
                calls.push((0, &EXIT));
                let view = views[index].as_ref().unwrap();
                assert_eq!(view.viewport, VP);
                assert_eq!(view.view, V);
                assert_eq!(view.projection, P);
                assert_eq!(
                    view.vulkan_camera()
                        .unwrap()
                        .clip_from_world
                        .map(f32::to_bits),
                    CLIP
                );
                let (_, slot, viewport) = crate::ffi::smoke::terrain_draw_view(
                    0,
                    false,
                    false,
                    Some(9 + index as u8),
                    None,
                    Some(world.viewport),
                    Some(sky.viewport),
                    viewports,
                    (800, 600),
                )
                .unwrap();
                assert_eq!(slot, 2);
                assert_eq!(
                    [viewport.x, viewport.y, viewport.width, viewport.height],
                    [0.5, 0.5, 800.0, 600.0]
                );
                assert_eq!(
                    [viewport.min_depth.to_bits(), viewport.max_depth.to_bits()],
                    VP[4..]
                );
                let saved = if index == 1 && nonempty[0] {
                    [0x3d4ccccd, 0x41200000, 0, 0x3f800000]
                } else {
                    [0x442f0000, 0x47435000, 0, 0x3f800000]
                };
                assert_eq!(layer_saved(&ngi, 13 + index), saved);
            } else {
                assert!(views[index].is_none());
                assert_eq!(layer_saved(&ngi, 13 + index), [0xbaadf00d; 4]);
                assert!(crate::ffi::smoke::terrain_draw_view(
                    0,
                    false,
                    false,
                    Some(9 + index as u8),
                    None,
                    Some(world.viewport),
                    Some(sky.viewport),
                    viewports,
                    (800, 600),
                )
                .is_err());
            }
        }
        assert_log(&mut dx7, &calls);
        assert_eq!(dx7.viewport(), Some(EXIT));
        if nonempty.into_iter().any(|used| used) {
            assert_eq!(&renderer(&ngi)[0x18 / 4..=0x58 / 4], &STATE);
            assert_eq!(basis(&ngi), RAW);
            assert_eq!(dx7.transform(3), Some(P));
        }
    }
}
