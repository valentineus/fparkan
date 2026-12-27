use std::path::PathBuf;
use std::sync::Arc;

use fparkan_world::registry::{class_objects_7a00, first_landscape_79d0, get_queue_5230};

use crate::ffi::{
    dx7_tests::{construct_terrain_shade_for_test, started_textures},
    NgiFiles,
};

use super::query_scene_10680;

struct StockFiles(PathBuf);

impl NgiFiles for StockFiles {
    fn read(&self, name: &[u8]) -> Option<Arc<[u8]>> {
        let name = std::str::from_utf8(name).ok()?;
        std::fs::read(self.0.join(name)).ok().map(Arc::from)
    }

    fn attributes(&self, name: &[u8]) -> Option<u32> {
        let name = std::str::from_utf8(name).ok()?;
        self.0.join(name).is_file().then_some(0x20)
    }
}

#[test]
#[ignore = "requires GOG AutoMAP and Comp.ini"]
fn stock_landscape_registers_its_owned_arealmap() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let (mut dx7, mut ngi) = started_textures();
    ngi.load_components_13f9c([0; 36], |name| {
        assert_eq!(name, b"Comp.ini");
        Some(Arc::from(std::fs::read(root.join("Comp.ini")).unwrap()))
    })
    .unwrap();
    dx7.set_files(Arc::new(StockFiles(root)));
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    let window = dx7.window();
    assert!(ngi.open_sound_11900(&mut dx7, window));
    construct_terrain_shade_for_test(&mut ngi, &mut dx7);
    let scene = ngi
        .register_landscape_7a50(&mut dx7, br"DATA\MAPS\AutoMAP\Land", 0x138e_b591)
        .unwrap();
    let queue = get_queue_5230(ngi.queue_count_7951d0, ngi.queue_7951f0);
    assert_eq!(queue, ngi.world_queue_79516c);
    let first = first_landscape_79d0(
        queue,
        |_, kind, count| class_objects_7a00(&ngi.classes_3a758, kind, count),
        |pointer| ngi.classes_3a758[((pointer - 0x1003a758) / 4) as usize],
    );
    assert_eq!(first, scene);
    let mut system = 0;
    assert_eq!(
        query_scene_10680(&ngi.heap, scene, 0x302, &mut system, |_, _, _| {
            panic!("unexpected outer Terrain scene")
        }),
        1
    );
    assert_eq!(system, ngi.heap.word(scene - 4 + 0x7bec, 0x1082d));
    assert!(
        system != 0 && ngi.heap.mapped(system),
        "Terrain.dll RVA 0xee3a: landscape published without its ArealMap System, owner+7bec={system:08x}"
    );
    assert_eq!(ngi.heap.word(system + 0x28, 0x20304), 343);

    let effect = ngi.heap.word(scene + 0x7be4, 0xedfb);
    assert_ne!(effect, 0, "landscape published without its Effect manager");
    assert!(ngi.heap.mapped(effect));
    assert_eq!(ngi.heap.word(effect, 0), 0x1001_e478);
    assert_eq!(ngi.heap.word(effect + 8, 0), scene);

    assert_eq!(ngi.notify_landscape_light_13d65(&mut dx7, scene, 0), Ok(1));
    assert_eq!(ngi.delete_landscape_87e0(&mut dx7, scene, 1), 0);
    assert!(!ngi.heap.mapped(system));
    assert!(!ngi.heap.mapped(effect));
    ngi.close_world_queue_136b1(&mut dx7);
    ngi.detach_net_4930(&mut dx7);
    ngi.close_sound_11950(&mut dx7);
}

#[test]
#[ignore = "requires GOG AutoMAP and Comp.ini"]
fn stock_landscape_notifies_its_system_before_reflection() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let (mut dx7, mut ngi) = started_textures();
    ngi.load_components_13f9c([0; 36], |name| {
        assert_eq!(name, b"Comp.ini");
        Some(Arc::from(std::fs::read(root.join("Comp.ini")).unwrap()))
    })
    .unwrap();
    dx7.set_files(Arc::new(StockFiles(root)));
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    let window = dx7.window();
    assert!(ngi.open_sound_11900(&mut dx7, window));
    construct_terrain_shade_for_test(&mut ngi, &mut dx7);
    ngi.acquire_terrain_world_14198(&mut dx7);
    let expected_world = ngi.world_7951a4;
    assert_ne!(expected_world, 0);
    let scene = ngi
        .register_landscape_7a50(&mut dx7, br"DATA\MAPS\AutoMAP\Land", 0x138e_b591)
        .unwrap();
    let system = ngi.heap.word(scene.wrapping_add(0x7be8), 0x13d19);
    assert_ne!(system, 0);
    assert_eq!(ngi.heap.word(system + 0xc, 0), scene);
    assert_ne!(ngi.heap.word(system + 0x10, 0), scene.wrapping_add(0x134));

    // World3D sends 4/0, then 4/time through Terrain.dll +0x13d21.
    ngi.add_landscape_8310(&mut dx7, scene, 42).unwrap();
    assert_eq!(ngi.heap.word(system + 0x10, 0), scene.wrapping_add(0x134));
    let world = ngi.heap.word(system + 0x18, 0);
    assert_ne!(world, 0, "System did not acquire Terrain World");
    assert_eq!(world, expected_world);
    let queue = get_queue_5230(ngi.queue_count_7951d0, ngi.queue_7951f0);
    assert_ne!(queue, 0);
    assert_eq!(ngi.heap.word(system + 0x14, 0), queue);
    let bounds_scene = ngi.heap.word(system + 0x10, 0);
    for axis in 0..3u32 {
        let corners: Vec<_> = (0..8)
            .map(|i| f32::from_bits(ngi.heap.word(bounds_scene + 0x7a48 + i * 12 + axis * 4, 0)))
            .collect();
        assert!(corners.iter().all(|value| value.is_finite()));
        let minimum = corners.iter().copied().fold(f32::INFINITY, f32::min);
        let maximum = corners.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        assert_eq!(
            ngi.heap.word(system + 0x198 + axis * 4, 0),
            minimum.to_bits()
        );
        assert_eq!(
            ngi.heap.word(system + 0x1a4 + axis * 4, 0),
            maximum.to_bits()
        );
    }
    let rows = ngi.heap.word(system + 0x30, 0);
    let count = ngi.heap.word(system + 0x28, 0);
    assert!(count > 0);
    let mut heights = 0;
    for index in 0..count {
        let row = rows + index * 0x78;
        let vertices = ngi.heap.word(row + 8, 0);
        let values = ngi.heap.word(row + 0x70, 0);
        for vertex in 0..vertices {
            assert!(f32::from_bits(ngi.heap.word(values + vertex * 4, 0)).is_finite());
            heights += 1;
        }
    }
    assert!(heights > 0);
    eprintln!(
        "LAND_BRIDGE_SYSTEM scene={scene:08x} system={system:08x} mesh={:08x} queue={queue:08x} world={world:08x}",
        ngi.heap.word(system + 0x10, 0)
    );

    assert_eq!(ngi.delete_landscape_87e0(&mut dx7, scene, 1), 0);
    assert!(!ngi.heap.mapped(system));
    ngi.close_terrain_world_144fa(&mut dx7);
    ngi.close_world_queue_136b1(&mut dx7);
    ngi.detach_net_4930(&mut dx7);
    ngi.close_sound_11950(&mut dx7);
}
