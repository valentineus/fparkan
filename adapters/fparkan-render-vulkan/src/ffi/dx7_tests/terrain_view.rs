use super::{profile, started_textures, CtorCom, Dx7, Ngi};
use crate::ffi::terrain_view::world_viewport;
use crate::VulkanStaticCamera;
use fparkan_render::{LegacyD3d7Projection, RawCameraTransform};
use fparkan_x87::ngi32::create::{renderer_mut, renderer_ref};

mod instrument;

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

#[test]
fn first_camera_and_world_layer() {
    let (mut dx7, mut ngi) = started_textures();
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
    ngi.terrain_view.layers[0].desc[6..15].copy_from_slice(&preserved);
    let world = ngi.begin_terrain_layer(&mut dx7, 0, None);
    assert_log(&mut dx7, &[(0, &LAYER_VP), (3, &LAYER_P)]);
    assert_state(&ngi, 1, &LAYER_STATE);
    assert_eq!(world.viewport, LAYER_VP);
    assert_eq!(world.view, VIEW);
    assert_eq!(world.projection, LAYER_P);
    let layer = &ngi.terrain_view.layers[0];
    assert_eq!(
        layer.desc,
        [
            100, 0x3f000000, 0x442f0000, FOV, 0, 0, 0xc0de0006, 0xc0de0007, 0xc0de0008, 0xc0de0009,
            0xc0de000a, 0xc0de000b, 0xc0de000c, 0xc0de000d, 0xc0de000e, 0, 0, 800, 600, 0x3dcccccd,
            0x3f7d70a4, 0, 0, 0, 0
        ]
    );
    assert_eq!(layer.saved, [0x40a00000, 0x442f0000, 0, 0x3f800000]);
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
    ngi.end_terrain_layer(&mut dx7, 0);
    assert_log(&mut dx7, &[(0, &CAMERA_VP)]);
    let mut state = LAYER_STATE;
    state[6..8].copy_from_slice(&CAMERA_VP[4..]);
    assert_state(&ngi, 1, &state);
    assert_eq!(dx7.transform(2), Some(VIEW));
    assert_eq!(dx7.transform(3), Some(LAYER_P));
    assert_eq!(dx7.viewport(), Some(CAMERA_VP));
    assert_eq!(renderer(&ngi)[1], refs);
    let layer = &ngi.terrain_view.layers[0];
    assert_eq!(
        [layer.desc[1], layer.desc[2], layer.desc[19], layer.desc[20]],
        layer.saved
    );
    assert_eq!(&layer.desc[6..15], &preserved);
    assert_eq!(ngi.heap.modules, maps);
    assert_eq!(ngi.heap.blocks.len(), blocks);
}

#[test]
fn auxiliary_camera_offcentre_and_null_renderer() {
    let (mut dx7, mut ngi) = started_textures();
    let refs = renderer(&ngi)[1];
    let maps = ngi.heap.modules.clone();
    dx7.view_log.clear();
    ngi.terrain_camera(&mut dx7, Some(&MATRIX), FOV, [0, 0, 800, 600], None);
    assert_log(&mut dx7, &[(3, &CAMERA_P), (2, &VIEW)]);
    ngi.begin_terrain_layer(&mut dx7, 0, None);
    assert_log(&mut dx7, &[(0, &LAYER_VP), (3, &LAYER_P)]);
    ngi.end_terrain_layer(&mut dx7, 0);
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
    let aux = ngi.begin_terrain_layer(&mut dx7, 0, None);
    assert_log(&mut dx7, &[(0, &aux_layer_vp), (3, &aux_layer_p)]);
    assert_eq!(aux.viewport, aux_layer_vp);
    assert_eq!(aux.projection, aux_layer_p);
    assert_eq!(aux.view, VIEW);
    ngi.end_terrain_layer(&mut dx7, 0);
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
    ngi.terrain_view.layers[0].desc[6..15].copy_from_slice(&preserved);
    let world = ngi.begin_terrain_layer(&mut dx7, 0, Some(window));
    assert_log(&mut dx7, &[(0, &off_layer_vp), (3, &off_layer_p)]);
    assert_eq!(world.viewport, off_layer_vp);
    assert_eq!(world.projection, off_layer_p);
    assert_eq!(world.view, VIEW);
    let mut post = off_state;
    post[6..9].copy_from_slice(&[0x3dcccccd, 0x3f7d70a4, 0x3f000000]);
    assert_state(&ngi, 0, &post);
    assert_eq!(
        ngi.terrain_view.layers[0].desc,
        [
            100, 0x3f000000, 0x442f0000, 0x3f200000, 0, 0, 0xc0de0006, 0xc0de0007, 0xc0de0008,
            0xc0de0009, 0xc0de000a, 0xc0de000b, 0xc0de000c, 0xc0de000d, 0xc0de000e, 7, 5, 640, 360,
            0x3dcccccd, 0x3f7d70a4, 0xbf000000, 0x3f400000, 0xbf800000, 0x40000000
        ]
    );
    assert_eq!(
        ngi.terrain_view.layers[0].saved,
        [0x40a00000, 0x442f0000, 0, 0x3f800000]
    );
    ngi.end_terrain_layer(&mut dx7, 0);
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
    let perspective = ngi.begin_terrain_layer(&mut dx7, 0, None);
    assert_log(&mut dx7, &[(0, &off_layer_vp), (3, &perspective_layer_p)]);
    assert_eq!(perspective.viewport, off_layer_vp);
    assert_eq!(perspective.projection, perspective_layer_p);
    assert_eq!(perspective.view, VIEW);
    ngi.end_terrain_layer(&mut dx7, 0);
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
    let (mut dx7, mut ngi) = started_textures();
    ngi.drivers.renderer = 0;
    dx7.view_log.clear();
    let before = ngi.heap.blocks.clone();
    let maps = ngi.heap.modules.clone();
    assert_eq!(ngi.terrain_view.stack.status, 0);
    assert_eq!(
        ngi.terrain_camera(&mut dx7, None, 0x7f812345, [0, 0, 800, 600], None),
        0
    );
    assert_eq!(ngi.terrain_view.stack.status, 1);
    assert_eq!(ngi.terrain_view.stack.tags, 0xffff);
    assert_log(&mut dx7, &[]);
    assert_eq!(ngi.heap.blocks, before);
    assert_eq!(ngi.heap.modules, maps);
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
    let (mut dx7, mut ngi) = started_textures();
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
                    &ngi.terrain_view.layers[index].params[1..5],
                    &[d[1], d[2], d[19], d[20]],
                );
                ngi.begin_terrain_layer(&mut dx7, index, None);
                sky_layers += usize::from(index == 4);
            }
            8 => ngi.end_terrain_layer(&mut dx7, index),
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
    let (mut dx7, mut ngi) = started_textures();
    let refs = renderer(&ngi)[1];
    let maps = ngi.heap.modules.clone();
    let blocks = ngi.heap.blocks.len();
    assert_eq!(
        ngi.terrain_view.layers.each_ref().map(|layer| layer.vtable),
        [
            0x10064cd4, 0x10064cd4, 0x10064cd4, 0x10064cd4, 0x10064d64, 0x10064d64, 0x10064d64,
            0x10064d64, 0x10064d64, 0x10064d34, 0x10064d04, 0x10064d04, 0x10064d64, 0x10064cd4,
            0x10064d64, 0x10064cd4, 0x10064ca4, 0x10064d64
        ]
    );
    dx7.view_log.clear();
    ngi.terrain_camera(&mut dx7, Some(&MATRIX), FOV, [0, 0, 800, 600], None);
    assert_log(&mut dx7, &[(3, &CAMERA_P), (2, &VIEW)]);
    let world = ngi.begin_terrain_layer(&mut dx7, 0, None);
    assert_log(&mut dx7, &[(0, &LAYER_VP), (3, &LAYER_P)]);
    assert_eq!(world.viewport, LAYER_VP);
    assert_eq!(world.projection, LAYER_P);
    assert_eq!(world.view, VIEW);
    ngi.end_terrain_layer(&mut dx7, 0);
    assert_log(&mut dx7, &[(0, &CAMERA_VP)]);
    let world = ngi.begin_terrain_layer(&mut dx7, 2, None);
    assert_log(&mut dx7, &[(0, &LAYER_VP)]);
    assert_eq!(world.projection, LAYER_P);
    assert_eq!(world.viewport, LAYER_VP);
    assert_eq!(world.view, VIEW);
    ngi.end_terrain_layer(&mut dx7, 2);
    assert_log(&mut dx7, &[(0, &CAMERA_VP)]);
    let sky = ngi.begin_terrain_layer(&mut dx7, 4, None);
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
        ngi.terrain_view.layers[4].saved,
        [0x3f000000, 0x442f0000, 0, 0x3f800000]
    );
    ngi.end_terrain_layer(&mut dx7, 4);
    assert_log(&mut dx7, &[(0, &CAMERA_VP)]);
    sky_state[6] = 0;
    assert_state(&ngi, 1, &sky_state);
    assert_eq!(dx7.viewport(), Some(CAMERA_VP));
    assert_eq!(dx7.transform(2), Some(VIEW));
    assert_eq!(dx7.transform(3), Some(sky_p));
    let world = ngi.begin_terrain_layer(&mut dx7, 8, None);
    assert_log(&mut dx7, &[(0, &LAYER_VP), (3, &LAYER_P)]);
    assert_eq!(world.viewport, LAYER_VP);
    assert_eq!(world.projection, LAYER_P);
    assert_eq!(world.view, VIEW);
    ngi.end_terrain_layer(&mut dx7, 8);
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
        let (mut dx7, mut ngi) = started_textures();
        ngi.terrain_camera(&mut dx7, Some(&RAW), 0x3fa66666, [0, 0, 800, 600], None);
        let world = ngi.begin_terrain_layer(&mut dx7, 0, None);
        ngi.end_terrain_layer(&mut dx7, 0);
        let sky = ngi.begin_terrain_layer(&mut dx7, 4, None);
        ngi.end_terrain_layer(&mut dx7, 4);
        assert_eq!(
            &renderer(&ngi)[0x38 / 4..=0x3c / 4],
            &[0x442f0000, 0x47435000]
        );
        dx7.view_log.clear();
        let views = ngi.terrain_near_views(&mut dx7, nonempty).unwrap();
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
                assert_eq!(ngi.terrain_view.layers[13 + index].saved, saved);
            } else {
                assert!(views[index].is_none());
                assert_eq!(ngi.terrain_view.layers[13 + index].saved, [0; 4]);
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
