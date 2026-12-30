use super::*;
use crate::ffi::dx7_tests::{open_terrain_shade_for_test, started_textures};

fn loaded_world_camera() -> (Dx7, Ngi) {
    let (mut dx7, mut ngi) = started_textures();
    open_terrain_shade_for_test(&mut ngi, &mut dx7);
    ngi.terrain_view = crate::ffi::terrain_view::TerrainView::new();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    let window = dx7.window();
    assert!(ngi.open_sound_11900(&mut dx7, window));
    let row = ngi.components.count_795284 as usize;
    ngi.components.rows_666b8[row] = [2, 0x026e0000, 0, 0x0272ebe0];
    ngi.components.count_795284 += 1;
    ngi.load_camera_7a50(&mut dx7, 0, 1).unwrap();
    (dx7, ngi)
}

#[test]
fn world_camera_activates_its_real_listener() {
    let (mut dx7, mut ngi) = loaded_world_camera();
    let listener = ngi.terrain_view.main.owner[0x194 / 4];
    let device = ngi.sound.singleton_3a580;
    assert_ne!(listener, 0);
    assert_ne!(device, 0);
    assert_eq!(ngi.heap.word(listener + 8, 0) & 1, 0);
    assert_eq!(ngi.heap.word(device + 0x58, 0), 0);
    let _ = crate::ffi::smoke::select_world_camera_13be5(&mut ngi, &mut dx7);
    assert_eq!(ngi.heap.word(listener + 8, 0), 1);
    assert_eq!(ngi.heap.word(device + 0x58, 0), listener);
    let _ = crate::ffi::smoke::select_world_camera_13be5(&mut ngi, &mut dx7);
    assert_eq!(ngi.heap.word(listener + 8, 0), 1);
    assert_eq!(ngi.heap.word(device + 0x58, 0), listener);
}

#[test]
#[should_panic(expected = "World3D.dll RVA 0x13c2f: access to unmapped address 0x0")]
fn world_camera_successful_null_listener_query_faults() {
    let (mut dx7, mut ngi) = loaded_world_camera();
    ngi.terrain_view.main.owner[0x194 / 4] = 0;
    let _ = crate::ffi::smoke::select_world_camera_13be5(&mut ngi, &mut dx7);
}

#[test]
fn world_camera_set_failure_precedes_listener_activation() {
    let (mut dx7, mut ngi) = loaded_world_camera();
    let listener = ngi.terrain_view.main.owner[0x194 / 4];
    let device = ngi.sound.singleton_3a580;
    ngi.terrain_view.owner_7355c = ngi.terrain_view.main.owner_address;
    ngi.terrain_view.main.component[0] = 0;
    let error = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        crate::ffi::smoke::select_world_camera_13be5(&mut ngi, &mut dx7)
    }))
    .expect_err("invalid camera component must fail during camera selection");
    let message = error
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| error.downcast_ref::<&str>().copied())
        .unwrap_or("");
    assert!(
        message.contains("Terrain.dll RVA 0x4fd79: invalid camera component vtable"),
        "{message}"
    );
    assert_eq!(ngi.heap.word(listener + 8, 0) & 1, 0);
    assert_eq!(ngi.heap.word(device + 0x58, 0), 0);
}
