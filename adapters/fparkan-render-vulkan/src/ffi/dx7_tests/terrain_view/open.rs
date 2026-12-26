use super::*;
use crate::CockpitTerrainProjection;
use fparkan_world::ObjectHandle;
use fparkan_x87::X87Stack;

const TAG4_PROJECTION: CockpitTerrainProjection = CockpitTerrainProjection {
    object: ObjectHandle {
        slot: 8,
        generation: 1,
    },
    component_index: 6,
    words: [0x3dcccccd, 0x447a0000, 0x3fa66666],
};

fn registered_camera_layers() -> (Dx7, Ngi) {
    let (mut dx7, mut ngi) = started_layers();
    ngi.terrain_view = crate::ffi::terrain_view::TerrainView::new();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    let window = dx7.window();
    assert!(ngi.open_sound_11900(&mut dx7, window));
    let row = ngi.components.count_795284 as usize;
    ngi.components.rows_666b8[row] = [2, 0x026e0000, 0, 0x0272ebe0];
    ngi.components.count_795284 += 1;
    (dx7, ngi)
}

fn camera_id(pair: &crate::ffi::terrain_view::CameraPair) -> u32 {
    fparkan_x87::terrain::scene::object_id_55240((&pair.owner[1..0x134 / 4]).try_into().unwrap())
}

#[test]
fn registered_camera_release_keeps_sibling_and_allows_reload() {
    use fparkan_world::registry::{class_objects_7a00, get_ig_object};

    let (mut dx7, mut ngi) = registered_camera_layers();
    let clock = (1u64 << 32) | 1;
    let queue = ngi.world_queue_79516c;
    let class_row = fparkan_terrain::camera_kind() as usize * 3001;
    let count_before = ngi.heap.word(queue + 4, 0x5a14);
    let mut class_before = 0;
    class_objects_7a00(&ngi.classes_3a758, 5, &mut class_before);
    ngi.register_camera_7a50(&mut dx7, 0, 1, clock).unwrap();
    ngi.register_camera_7a50(&mut dx7, 1, 1, clock).unwrap();

    let a = ngi.terrain_view.main;
    let b = ngi.terrain_view.instruments[0];
    let ids = [camera_id(&a), camera_id(&b)];
    let scenes = [a.wrapper[2], b.wrapper[2]];
    let resolve = |ngi: &Ngi, id| get_ig_object(&ngi.groups_1554a8, id, &mut [0; 128]);
    let class_count = |ngi: &Ngi| {
        let mut count = 0;
        class_objects_7a00(&ngi.classes_3a758, 5, &mut count);
        count
    };
    assert_ne!(scenes[0], scenes[1]);
    assert_ne!(a.component_address, b.component_address);
    assert_ne!(ids[0], 0);
    assert_ne!(ids[1], 0);
    assert_ne!(ids[0], ids[1]);
    assert_eq!(ids.map(|id| resolve(&ngi, id)), scenes);
    assert_eq!(class_count(&ngi), class_before + 2);
    assert_eq!(&ngi.classes_3a758[class_row + 1..class_row + 3], &scenes);
    assert_eq!(ngi.heap.word(queue + 4, 0x5a19), count_before + 2);

    ngi.release_camera_pair(&mut dx7, 0);
    assert_eq!(ngi.terrain_view.main.wrapper[1..], [0, 0]);
    assert_eq!(ngi.terrain_view.main.owner_address, 0);
    assert_eq!(ngi.terrain_view.main.component_address, 0);
    assert_eq!(resolve(&ngi, ids[0]), 0);
    assert_eq!(resolve(&ngi, ids[1]), scenes[1]);
    let sibling = ngi.terrain_view.instruments[0];
    assert_eq!(
        (
            sibling.wrapper,
            sibling.owner_address,
            sibling.component_address
        ),
        (b.wrapper, b.owner_address, b.component_address)
    );
    assert_eq!(camera_id(&sibling), ids[1]);
    assert_eq!(sibling.owner, b.owner);
    assert_eq!(sibling.component, b.component);
    assert_eq!(class_count(&ngi), class_before + 1);
    assert_eq!(ngi.classes_3a758[class_row + 1], scenes[1]);
    assert_eq!(ngi.heap.word(queue + 4, 0x5a19), count_before + 1);

    ngi.register_camera_7a50(&mut dx7, 0, 1, clock).unwrap();
    let reloaded = ngi.terrain_view.main;
    assert_eq!(resolve(&ngi, camera_id(&reloaded)), reloaded.wrapper[2]);
    assert_eq!(resolve(&ngi, ids[1]), scenes[1]);
    assert_eq!(ngi.terrain_view.instruments[0].owner, b.owner);
    assert_eq!(class_count(&ngi), class_before + 2);

    let reloaded_id = camera_id(&reloaded);
    ngi.release_cameras_888e(&mut dx7);
    assert_eq!([reloaded_id, ids[1]].map(|id| resolve(&ngi, id)), [0; 2]);
    assert_eq!(class_count(&ngi), class_before);
    assert_eq!(ngi.heap.word(queue + 4, 0x5a19), count_before);
    ngi.release_cameras_888e(&mut dx7);
    assert_eq!(class_count(&ngi), class_before);
    assert_eq!(ngi.heap.word(queue + 4, 0x5a19), count_before);
}

#[test]
fn failed_camera_registration_preserves_the_live_sibling() {
    use fparkan_world::registry::get_ig_object;

    let (mut dx7, mut ngi) = registered_camera_layers();
    let clock = (1u64 << 32) | 1;
    ngi.register_camera_7a50(&mut dx7, 1, 1, clock).unwrap();
    let sibling = ngi.terrain_view.instruments[0];
    let id = camera_id(&sibling);
    let last = ngi.components.last_795288;
    let queue = ngi.world_queue_79516c;
    let count = ngi.heap.word(queue + 4, 0x5a14);

    // The low word alone leaves every unused slot inside the reuse delay.
    assert!(ngi
        .register_camera_7a50(&mut dx7, 0, 1, 1)
        .unwrap_err()
        .contains("0x100237d0"));
    assert_eq!(ngi.terrain_view.main.owner_address, 0);
    assert_eq!(ngi.terrain_view.main.component_address, 0);
    assert_eq!(ngi.components.last_795288, last);
    assert_eq!(ngi.heap.word(queue + 4, 0x5a14), count);
    assert_eq!(ngi.terrain_view.instruments[0].owner, sibling.owner);
    assert_eq!(
        get_ig_object(&ngi.groups_1554a8, id, &mut [0; 128]),
        sibling.wrapper[2]
    );
    ngi.register_camera_7a50(&mut dx7, 0, 1, clock).unwrap();
    ngi.release_cameras_888e(&mut dx7);
}

#[test]
fn cockpit_projection_camera_lifetime_reloads_same_object_after_zero_notification() {
    let (mut dx7, mut ngi) = started_layers();
    ngi.terrain_view = crate::ffi::terrain_view::TerrainView::new();
    let window = dx7.window();
    assert!(ngi.open_sound_11900(&mut dx7, window));
    let row = ngi.components.count_795284 as usize;
    ngi.components.rows_666b8[row] = [2, 0x026e0000, 0, 0x0272ebe0];
    ngi.components.count_795284 += 1;
    ngi.load_camera_7a50(&mut dx7, 0, 1).unwrap();
    ngi.update_cockpit_projection(Some(TAG4_PROJECTION))
        .unwrap();
    let address = ngi.terrain_view.main.owner_address;
    assert_eq!(
        ngi.terrain_view.main.owner[0x180 / 4],
        TAG4_PROJECTION.words[2]
    );

    ngi.release_cameras_888e(&mut dx7);
    assert_eq!(ngi.terrain_view.main.owner_address, 0);
    ngi.load_camera_7a50(&mut dx7, 0, 0).unwrap();
    let replacement = ngi.terrain_view.main;
    assert_eq!(replacement.owner_address, address);
    assert_ne!(replacement.owner[0x180 / 4], TAG4_PROJECTION.words[2]);
    ngi.update_cockpit_projection(Some(TAG4_PROJECTION))
        .unwrap();

    assert_eq!(
        ngi.terrain_view.main.owner[0x180 / 4],
        TAG4_PROJECTION.words[2]
    );
    assert_eq!(
        ngi.terrain_view.main.component[0x234 / 4],
        TAG4_PROJECTION.words[2]
    );
    ngi.update_cockpit_projection(None).unwrap();
    assert_eq!(ngi.terrain_view.main.owner, replacement.owner);
    assert_eq!(ngi.terrain_view.main.component, replacement.component);
}

#[test]
fn cockpit_projection_camera_lifetime_needs_an_owner_before_writing() {
    let (_, mut ngi) = started_layers();
    ngi.terrain_view = crate::ffi::terrain_view::TerrainView::new();
    let before = ngi.terrain_view.main;
    let stack = ngi.terrain_view.stack;

    assert!(matches!(
        ngi.update_cockpit_projection(Some(TAG4_PROJECTION)),
        Err(crate::VulkanSmokeRendererError::InvariantViolation {
            context: "Control.dll RVA 0x23947: missing Terrain camera owner",
        })
    ));
    ngi.update_cockpit_projection(None).unwrap();

    assert_eq!(ngi.terrain_view.main.owner, before.owner);
    assert_eq!(ngi.terrain_view.main.component, before.component);
    assert_eq!(ngi.terrain_view.stack, stack);
}

#[test]
fn cockpit_camera_applies_tag4_projection_to_owner() {
    let (_, mut ngi) = started_layers();
    let main = ngi.terrain_view.main;
    let [_, _, fov] = TAG4_PROJECTION.words;
    assert_eq!(main.owner[0x180 / 4], 0x3fd9999a);

    ngi.update_cockpit_projection(Some(TAG4_PROJECTION))
        .unwrap();
    let mut expected_owner = main.owner;
    expected_owner[0x148 / 4..0x154 / 4].copy_from_slice(&TAG4_PROJECTION.words);
    expected_owner[0x15c / 4] = 0x3e00a132;
    expected_owner[0x180 / 4] = fov;
    let mut expected_component = main.component;
    expected_component[0x234 / 4] = fov;
    assert_eq!(ngi.terrain_view.main.owner, expected_owner);
    assert_eq!(ngi.terrain_view.main.component, expected_component);

    ngi.terrain_view.stack = X87Stack::EMPTY;
    ngi.update_cockpit_projection(Some(TAG4_PROJECTION))
        .unwrap();
    assert_eq!(ngi.terrain_view.stack, X87Stack::EMPTY);

    // The five other descriptor words belong to the main owner even when a
    // cockpit projection is selected. An intervening change must survive.
    let unrelated_word = 0x3f800000;
    ngi.terrain_view.main.owner[0x144 / 4] = unrelated_word;
    ngi.terrain_view.stack = X87Stack::EMPTY;
    ngi.update_cockpit_projection(None).unwrap();
    let mut restored_owner = main.owner;
    restored_owner[0x144 / 4] = unrelated_word;
    assert_eq!(ngi.terrain_view.main.owner, restored_owner);
    assert_eq!(ngi.terrain_view.main.component, main.component);
    assert_eq!(ngi.terrain_view.stack, X87Stack::EMPTY);

    ngi.update_cockpit_projection(Some(TAG4_PROJECTION))
        .unwrap();
    assert_eq!(ngi.terrain_view.stack.status, 0x20);
    expected_owner[0x144 / 4] = unrelated_word;
    assert_eq!(ngi.terrain_view.main.owner, expected_owner);
    assert_eq!(ngi.terrain_view.main.component, expected_component);

    ngi.terrain_view.stack = X87Stack::EMPTY;
    let replacement = CockpitTerrainProjection {
        object: ObjectHandle {
            generation: 2,
            ..TAG4_PROJECTION.object
        },
        ..TAG4_PROJECTION
    };
    ngi.update_cockpit_projection(Some(replacement)).unwrap();
    assert_eq!(ngi.terrain_view.stack.status, 0x20);
    assert_eq!(ngi.terrain_view.main.owner, expected_owner);
}

#[test]
fn cockpit_tag4_preserves_layer_projection_and_view() {
    // Raw camera and D3D output from pre-camera-c03b976b-mission2.log.
    let matrix = [
        0x3f7f699b, 0x3d8aaa98, 0x80000000, 0x43d88389, 0xbd8aaa98, 0x3f7f699b, 0, 0x43ee88db, 0,
        0, 0x3f800000, 0x416e8f25, 0, 0, 0, 0x3f800000,
    ];
    let (mut dx7, mut ngi) = started_layers();
    ngi.update_cockpit_projection(Some(TAG4_PROJECTION))
        .unwrap();
    ngi.terrain_camera(
        &mut dx7,
        Some(&matrix),
        TAG4_PROJECTION.words[2],
        [0, 0, 1280, 1024],
        None,
    );
    let world = ngi.begin_terrain_layer(&mut dx7, layer_va(&ngi, 0));
    assert_eq!(world.viewport, [0, 0, 1280, 1024, 0x3dcccccd, 0x3f7d70a4]);
    assert_eq!(
        world.view,
        [
            0xbd8aaa98, 0x80000000, 0x3f7f699b, 0, 0xbf7f699b, 0, 0xbd8aaa98, 0, 0x80000000,
            0x3f800000, 0, 0, 0x43fca59f, 0xc16e8f25, 0xc3c7ddc0, 0x3f800000,
        ],
    );
    assert_eq!(
        world.projection,
        [
            0x3f4bcc26, 0, 0, 0, 0, 0x3f7ebf30, 0, 0, 0, 0, 0x3f1b09d9, 0x3f1aed7f, 0, 0,
            0xbe9b09d9, 0,
        ],
    );
    for index in [13, 14] {
        let near = ngi.begin_terrain_layer(&mut dx7, layer_va(&ngi, index));
        assert_eq!(near.viewport, [0, 0, 1280, 1024, 0, 0x3dcccccd]);
        assert_eq!(near.view, world.view);
        assert_eq!(
            near.projection,
            [
                0x3f4bcc26, 0, 0, 0, 0, 0x3f7ebf30, 0, 0, 0, 0, 0x3f1bb4cd, 0x3f1aed7f, 0, 0,
                0xbcf92148, 0,
            ],
        );
        assert_eq!(
            &renderer(&ngi)[0x38 / 4..0x40 / 4],
            &[0x3d4ccccd, 0x41200000]
        );
    }
}

#[test]
fn terrain_open_keeps_the_instrument_selected_until_the_next_main_open() {
    let (mut dx7, mut ngi) = started_layers();
    let shade = ngi.terrain_buffers.shade_71f78;
    let buffers = ngi.terrain_buffers.primitive_buffers;
    let refs = renderer(&ngi)[1];
    let main = ngi.terrain_view.main;
    let instrument = ngi.terrain_view.instruments[0];
    assert_ne!(buffers[0], buffers[1]);
    assert_ne!(buffers[1], 0);
    ngi.terrain_view.instruments[0].component[0x220 / 4] = buffers[1];
    let assert_selected = |ngi: &Ngi, owner, component, buffer| {
        assert_eq!(ngi.terrain_view.owner_7355c, owner);
        assert_eq!(
            [0xc, 0x10, 0xbb8, 0xbcc].map(|offset| ngi.heap.word(shade + offset, 0)),
            [owner, buffer, component, 0]
        );
        assert_eq!(renderer(ngi)[1], refs);
    };
    let rect = [0, 0, 800, 600];
    ngi.prepare_terrain_camera(Some(&MATRIX), FOV, rect, None);
    let heap = ngi.heap.clone();
    assert_eq!(ngi.terrain_view.owner_7355c, 0);
    dx7.view_log.clear();
    assert_eq!(ngi.set_current_main_camera_13be5(&mut dx7), Some(0));
    assert_eq!(ngi.heap, heap);
    assert_log(&mut dx7, &[]);
    assert_eq!(ngi.terrain_view.owner_7355c, 0);
    assert_eq!(basis(&ngi), DEBUG_BASIS);
    assert_eq!(renderer(&ngi)[1], refs);

    let mut pair = ngi.terrain_view.main;
    assert_eq!(ngi.open_camera_4d4d0(&mut dx7, &mut pair), None);
    ngi.terrain_view.main = pair;
    assert_selected(&ngi, main.owner_address, main.component_address, buffers[0]);
    assert_log(&mut dx7, &[(3, &CAMERA_P), (2, &VIEW)]);
    assert_eq!(basis(&ngi), MATRIX);

    let mut matrix = MATRIX;
    matrix[3] = 0x43d00000;
    let small_rect = [0, 0, 256, 273];
    let mut clears = Vec::new();
    assert!(ngi
        .instrument_view(
            &mut dx7,
            |dx7| dx7,
            |_, _, rect| clears.push(rect),
            0,
            &matrix,
            0x3fa78d36,
            small_rect,
            false,
            0
        )
        .is_none());
    assert_eq!(clears, [Some(small_rect.map(|word| word as i32))]);
    assert_selected(
        &ngi,
        instrument.owner_address,
        instrument.component_address,
        buffers[1],
    );
    assert_eq!(basis(&ngi), MATRIX);
    assert_eq!(renderer(&ngi)[0x54 / 4], FOV);
    let views: Vec<_> = dx7.view_log.iter().filter(|(tag, _)| *tag == 2).collect();
    assert_eq!(views.len(), 2);
    assert_ne!(views[0].1.as_slice(), VIEW);
    assert_eq!(views[1].1.as_slice(), VIEW);
    dx7.view_log.clear();

    let mut next = MATRIX;
    next[7] = 0x44000000;
    let fov = 0x3fa66666;
    ngi.prepare_terrain_camera(Some(&next), fov, rect, None);
    assert_eq!(ngi.set_current_main_camera_13be5(&mut dx7), None);
    assert_selected(&ngi, main.owner_address, main.component_address, buffers[0]);
    assert_eq!(basis(&ngi), next);
    assert_eq!(renderer(&ngi)[0x54 / 4], fov);
    assert_eq!(dx7.view_log.iter().filter(|(tag, _)| *tag == 2).count(), 1);
    dx7.view_log.clear();
    let mut pair = ngi.terrain_view.main;
    assert_eq!(ngi.open_camera_4d4d0(&mut dx7, &mut pair), None);
    ngi.terrain_view.main = pair;
    assert_selected(&ngi, main.owner_address, main.component_address, buffers[0]);
    assert_log(&mut dx7, &[]);
}
