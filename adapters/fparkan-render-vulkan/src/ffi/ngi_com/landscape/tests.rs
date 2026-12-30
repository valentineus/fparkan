use super::{registration_diagnostics, AUX_WORD, FLAGS_WORD, LIMIT_WORD, STAMP_WORD};
use crate::ffi::dx7_tests::{
    construct_terrain_shade_for_test, open_terrain_shade_for_test, started_textures,
};
use crate::ffi::terrain_view::TerrainView;
use fparkan_terrain::landscape::query_scene_10680;
use fparkan_world::registry::{
    class_objects_7a00, first_landscape_79d0, get_queue_5230, pack_object_id, GROUP_WORDS,
};
use fparkan_x87::ngi32::driver::Heap;
use std::sync::Arc;

mod names;
mod renderer;
mod sound;
mod system_fixture;

// GOG World3D.dll SHA-256 17e4a3089b2583a8cf2356c9db0390b1aba138356a09130d79b4e7e4791da61e.
// Terrain.dll SHA-256 af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
const COMPONENT_ROW: [u32; 4] = [0, 0x026e0000, 0, 0x026ee860];
const STEM: &[u8] = b"DATA\\MAPS\\test\\land";
const CLOCK_MS: u64 = 0x1340b13b;
const GAME_MS: u32 = 0x1352bedf;
const LANDSCAPE_ID: u32 = 0x11000000;
const NAMES: [u32; 4] = [0x3d600a00, 0x3d600a40, 0x3d600a80, 0x3d600ac0];
const LIBRARY: u32 = 0x3d600b00;
const GRID: u32 = 0x3d600c00;
const VIEW: u32 = 0x40010000;
const LIGHT: u32 = 0x4400_0000;
const LIGHT_ROWS: u32 = 0x4410_0000;
const LISTS: [(usize, u32, usize, u32); 6] = [
    (0x278, 0x39000000, 0x1f40, 1000),
    (0x7b74, 0x39002000, 0x190, 100),
    (0x7c00, 0x39004000, 0xfa0, 1000),
    (0x7c0c, 0x39006000, 0x190, 100),
    (0x7c2c, 0x39008000, 0x190, 100),
    (0x7c84, 0x3900a000, 0xa0, 40),
];
const CELLS: [[u32; 7]; 3] = [
    [
        0x39100000, 0x39102000, 0x39104000, 0x39106000, 0x39108000, 0x3910a000, 0x3910c000,
    ],
    [
        0x3910e000, 0x39110000, 0x39112000, 0x39114000, 0x39116000, 0x39118000, 0x3911a000,
    ],
    [
        0x3911c000, 0x3911e000, 0x39120000, 0x39122000, 0x39124000, 0x39126000, 0x39128000,
    ],
];

// Net's ordinary offline owner and its two list nodes, with addresses read
// from the queue and the already attached module's sentinel.
fn expected_offline_queue(initial: &Heap, actual: &Heap, queue: u32) -> Heap {
    let image = super::super::research::NET_IMAGE;
    let head = initial.word(image + 0x2100c, 0);
    let owner = actual.word(queue + 0xc, 0);
    let nested = actual.word(owner + 0x384c, 0);
    let node = actual.word(head, 0);
    assert_eq!(actual.byte(queue + 0x10, 0), 1);
    assert_eq!(actual.word(owner + 4, 0), 0);
    assert_eq!(actual.word(owner + 0x3858, 0), u32::MAX);
    assert_eq!(actual.word(node + 8, 0), owner);

    let mut expected = initial.clone();
    expected.blocks.insert(queue, vec![0xbaad_f00d; 5]);
    expected.set_word(queue, 0x10020a18, 0);
    expected.set_word(queue + 4, 0, 0);
    expected.set_word(queue + 0xc, owner, 0);
    expected.set_byte(queue + 0x10, 1, 0);
    expected.blocks.insert(owner, vec![0xbaad_f00d; 0x3a44 / 4]);
    expected.blocks.insert(nested, vec![0xbaad_f00d; 0x118 / 4]);
    expected.blocks.insert(node, vec![head, head, owner]);
    expected.set_word(nested, nested, 0);
    expected.set_word(nested + 4, nested, 0);
    expected.set_word(head, node, 0);
    expected.set_word(head + 4, node, 0);
    expected.set_word(image + 0x21010, 1, 0);
    expected.set_word(owner, image + 0xe6d8, 0);
    expected.set_word(owner + 4, 0, 0);
    expected.set_word(owner + 8, 0, 0);
    for offset in [
        0xc, 0x20, 0x21, 0x3848, 0x3844, 0x3860, 0x3960, 0x3968, 0x39a8,
    ] {
        expected.set_byte(owner + offset, 0, 0);
    }
    expected.set_byte(owner + 0x22, 1, 0);
    for offset in [
        0x10, 0x14, 0x18, 0x1c, 0x383c, 0x3850, 0x3854, 0x3964, 0x39e8, 0x39ec,
    ] {
        expected.set_word(owner + offset, 0, 0);
    }
    for row in 0..10 {
        let start = owner + 0x28 + row * 0x59c;
        for offset in [0, 4, 8, 0xc, 0x10, 0x590, 0x594] {
            expected.set_word(start + offset, 0, 0);
        }
        expected.set_word(start - 4, 0, 0);
    }
    for offset in [0x3840, 0x3858] {
        expected.set_word(owner + offset, u32::MAX, 0);
    }
    expected.set_word(owner + 0x384c, nested, 0);
    expected.set_word(owner + 0x385c, 8, 0);
    expected.set_word(owner + 0x39f0, 60000, 0);
    expected.set_byte(owner + 0xc, 1, 0);
    expected
}

fn offline_queue_releases(heap: &Heap, queue: u32) -> [[u32; 4]; 4] {
    let image = super::super::research::NET_IMAGE;
    let head = heap.word(image + 0x2100c, 0);
    let node = heap.word(head, 0);
    let owner = heap.word(queue + 0xc, 0);
    let nested = heap.word(owner + 0x384c, 0);
    [node, nested, owner, queue].map(|address| [2, address, 0, 0])
}

#[test]
fn offline_queue_owns_only_the_owner_it_creates() {
    let (mut dx7, mut ngi) = started_textures();
    let initial = ngi.heap.clone();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    let queue = ngi.world_queue_79516c;
    let owner = ngi.heap.word(queue + 0xc, 0);
    let releases = offline_queue_releases(&ngi.heap, queue);
    assert_eq!(ngi.net_get_78c0(&mut dx7, 0), owner);
    assert_eq!(ngi.heap.byte(queue + 0x10, 0), 1);
    assert_eq!(
        super::super::world_queue_mode_33e8(&ngi.heap, 1, queue),
        Ok(u32::MAX)
    );
    let log = dx7.release_log.len();
    ngi.close_world_queue_136b1(&mut dx7);
    assert_eq!(dx7.release_log[log..], releases);
    assert_eq!(ngi.net_get_78c0(&mut dx7, 0), 0);
    assert_eq!(
        super::super::world_queue_mode_33e8(&ngi.heap, 0, queue),
        Err(0x33f0)
    );

    let borrowed = ngi.net_create_7820(&mut dx7, 0).unwrap();
    ngi.net_setup_4ad0(&mut dx7, borrowed);
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    let queue = ngi.world_queue_79516c;
    assert_eq!(ngi.heap.word(queue + 0xc, 0), borrowed);
    assert_eq!(ngi.heap.byte(queue + 0x10, 0), 0);
    assert_eq!(
        super::super::world_queue_mode_33e8(&ngi.heap, 1, queue),
        Ok(u32::MAX)
    );
    let log = dx7.release_log.len();
    ngi.close_world_queue_136b1(&mut dx7);
    assert_eq!(dx7.release_log[log..], [[2, queue, 0, 0]]);
    assert_eq!(ngi.net_get_78c0(&mut dx7, 0), borrowed);
    assert_eq!(ngi.net_release_4d90(&mut dx7, borrowed), Ok(0));
    ngi.detach_net_4930(&mut dx7);
    assert_eq!(ngi.heap, initial);
}

#[test]
fn player_number_is_reset_on_construction_only() {
    let (mut dx7, mut ngi) = started_textures();
    ngi.queue_player.number_a5940 = 0x8000_0181;
    ngi.queue_player.local_id_13b2fc = 0x5555_5555;
    ngi.queue_flag_7951b4 = 0x1234_5678;
    assert_eq!(ngi.queue_player.get_net_player_num_9110(), 0x8000_0181);
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    assert_eq!(ngi.queue_player.get_net_player_num_9110(), 0);
    assert_eq!(ngi.queue_player.local_id_13b2fc, 0);
    assert_eq!(ngi.queue_flag_7951b4, 0);
    assert_eq!(ngi.queue_player.mode_2a470, u32::MAX);

    ngi.queue_player.number_a5940 = 7;
    ngi.queue_flag_7951b4 = 0x8765_4321;
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    assert_eq!(ngi.queue_player.get_net_player_num_9110(), 7);
    assert_eq!(ngi.queue_flag_7951b4, 0x8765_4321);
    ngi.close_world_queue_136b1(&mut dx7);
    assert_eq!(ngi.queue_player.get_net_player_num_9110(), 7);
    assert_eq!(ngi.queue_flag_7951b4, 0);
    ngi.detach_net_4930(&mut dx7);
}

#[test]
fn queue_clock_is_sampled_only_when_the_queue_is_constructed() {
    use std::sync::atomic::{AtomicU32, Ordering};

    let (mut dx7, mut ngi) = started_textures();
    let calls = Arc::new(AtomicU32::new(0));
    let clock_calls = Arc::clone(&calls);
    dx7.set_clock(Arc::new(move || {
        0x138e_b591 + clock_calls.fetch_add(1, Ordering::SeqCst)
    }));
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    let queue = ngi.world_queue_79516c;
    assert_eq!(ngi.queue_init_sample_526a, Some(0x138e_b591));
    assert_eq!(ngi.game_ms_32a38, 0x138e_b591);
    assert_eq!(ngi.queue_player.mode_2a470, u32::MAX);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    assert_eq!(ngi.world_queue_79516c, queue);
    assert_eq!(ngi.queue_init_sample_526a, None);
    assert_eq!(ngi.game_ms_32a38, 0x138e_b591);
    assert_eq!(ngi.queue_player.mode_2a470, u32::MAX);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    ngi.close_world_queue_136b1(&mut dx7);
    ngi.detach_net_4930(&mut dx7);
}

fn landscape_allocations(base: u32, list: u32, group: u32) -> impl Iterator<Item = u32> {
    system_fixture::allocations(base, list, group).flat_map(|address| {
        if address == system_fixture::COLL {
            vec![LIGHT, LIGHT_ROWS, address]
        } else {
            vec![address]
        }
    })
}

// Preserve the full pre-queue heap assertion after the shared CShade has been
// constructed with the live queue. Queue construction and Shade own disjoint
// blocks in this fixture.
fn restore_queue_blocks(shaded: &Heap, initial: &Heap, queued: &Heap) -> Heap {
    assert_eq!(initial.views, queued.views);
    assert_eq!(initial.modules, queued.modules);
    let mut result = shaded.clone();
    let mut keys = initial
        .blocks
        .keys()
        .chain(queued.blocks.keys())
        .copied()
        .collect::<Vec<_>>();
    keys.sort_unstable();
    keys.dedup();
    for address in keys {
        if initial.blocks.get(&address) != queued.blocks.get(&address) {
            assert_eq!(shaded.blocks.get(&address), queued.blocks.get(&address));
            if let Some(words) = initial.blocks.get(&address) {
                result.blocks.insert(address, words.clone());
            } else {
                result.blocks.remove(&address);
            }
        }
    }
    result
}

fn assert_heap_equal(actual: &Heap, expected: &Heap) {
    assert_eq!(
        actual.blocks.keys().collect::<Vec<_>>(),
        expected.blocks.keys().collect::<Vec<_>>(),
        "heap block addresses"
    );
    for (&address, words) in &expected.blocks {
        let actual = &actual.blocks[&address];
        assert_eq!(actual.len(), words.len(), "block {address:08x} length");
        if let Some((index, (&a, &b))) = actual
            .iter()
            .zip(words)
            .enumerate()
            .find(|(_, (a, b))| a != b)
        {
            panic!(
                "block {address:08x} + {:x}: actual {a:08x}, expected {b:08x}",
                index * 4
            );
        }
    }
    assert_eq!(actual.views, expected.views);
    assert_eq!(actual.modules, expected.modules);
}

fn expect_light(heap: &mut Heap, scene: u32) {
    heap.blocks.insert(
        LIGHT,
        vec![0x1006_6184, scene, scene, LIGHT_ROWS, 0, 20, 0, 0],
    );
    let mut rows = vec![0xbaad_f00d; 20 * 0x5c / 4];
    for row in rows.chunks_exact_mut(0x5c / 4) {
        row[0] = 0x50;
        row[0x58 / 4] = 0xfff;
    }
    heap.blocks.insert(LIGHT_ROWS, rows);
}

// The focused constructor tests inspect the scene before the first notify.
// Register its light before destruction, retaining the vacated array words.
fn expect_light_residue(ngi: &super::Ngi, scene: u32, after: &mut Heap) {
    let shade = ngi.terrain_buffers.shade_71f78;
    for (header, value) in
        fparkan_terrain::shade_lights::HEADERS
            .into_iter()
            .zip([LIGHT, scene + 0x134, scene])
    {
        let data = ngi.heap.word(shade + header, 0);
        assert_eq!(ngi.heap.word(shade + header + 4, 0), 1);
        assert_eq!(ngi.heap.word(data, 0), value);
        after.set_word(data, value, 0);
    }
}

fn activate_light_for_release(
    ngi: &mut super::Ngi,
    dx7: &mut super::Dx7,
    scene: u32,
    after: &mut Heap,
) {
    assert_eq!(ngi.notify_landscape_light_13d65(dx7, scene, 0), Ok(1));
    expect_light_residue(ngi, scene, after);
}

fn landscape_releases(
    base: u32,
    list: u32,
    group: u32,
    name: u32,
    mut system: Vec<[u32; 4]>,
) -> Vec<[u32; 4]> {
    let delete = |addr| [2, addr, 0, 0];
    let mut entries = vec![delete(system_fixture::EFFECT)];
    entries.append(&mut system);
    entries.extend([
        delete(system_fixture::COLL),
        delete(0),
        delete(group),
        delete(LIGHT_ROWS),
        delete(LIGHT),
    ]);
    // s7m26-cells.log C 6 0 0 0, arrays A/C/B, each in reverse allocation order.
    for array in [CELLS[0], CELLS[2], CELLS[1]] {
        entries.extend(array.into_iter().rev().map(delete));
    }
    entries.extend([delete(GRID), [1, name, 0, 0], delete(LIBRARY)]);
    entries.extend(LISTS.into_iter().rev().map(|(_, addr, _, _)| delete(addr)));
    if list != 0 {
        entries.push(delete(list));
    }
    entries.push(delete(base));
    entries
}

fn expected_queue_groups() -> Vec<u32> {
    let mut groups = vec![0; 8 * GROUP_WORDS];
    for (player, group) in groups.chunks_exact_mut(GROUP_WORDS).enumerate() {
        group[(0x161be4 - 0x1554a8) / 4] = u32::from(player != 0);
        group[(0x161be8 - 0x1554a8) / 4] = u32::from(player == 0);
        group[(0x21d3ec - 0x1554a8) / 4] = u32::MAX;
    }
    groups
}

// World3D.dll 0x55f0, Terrain.dll 0x10680. Slot zero and path
// from s7m31-land.cpp, with the scene and owner at fixture addresses.
fn expect_registered_slot(groups: &mut [u32], base: u32) {
    groups[0] = base + 4;
    groups[(0x158388 - 0x1554a8) / 4] = LANDSCAPE_ID;
    groups[(0x15b268 - 0x1554a8) / 4] = 1;
    groups[(0x15e148 - 0x1554a8) / 4] = base + 0x138;
    groups[(0x161be0 - 0x1554a8) / 4] = 1;
    for (i, bytes) in b"DATA\\MAPS\\test\\land\0".chunks_exact(4).enumerate() {
        groups[(0x1bf7ec - 0x1554a8) / 4 + i] = u32::from_le_bytes(bytes.try_into().unwrap());
    }
}

fn expect_unregistered_slot(groups: &mut [u32]) {
    groups[0] = 0;
    groups[(0x158388 - 0x1554a8) / 4] = GAME_MS;
    groups[(0x15e148 - 0x1554a8) / 4] = 0;
    groups[(0x161be0 - 0x1554a8) / 4] = 0;
}

#[test]
fn landscape_diagnostics_report_the_registered_and_released_slot() {
    let mut groups = vec![0; 2 * GROUP_WORDS];
    let group = GROUP_WORDS;
    let slot = 3;
    let id = pack_object_id(1, 1, 1, slot as u32);
    let scene = 0x4200_0004;
    let auxiliary = 0x4200_0138;
    groups[0] = 0x4100_0004;
    groups[group] = 0x4300_0004;
    groups[group + slot] = scene;
    groups[group + STAMP_WORD + slot] = id;
    groups[group + FLAGS_WORD + slot] = 1;
    groups[group + AUX_WORD + slot] = auxiliary;
    groups[group + LIMIT_WORD] = 4;
    assert_eq!(
        registration_diagnostics(&groups, id),
        [scene, id, 1, auxiliary, 4]
    );

    groups[group + slot] = 0;
    groups[group + STAMP_WORD + slot] = GAME_MS;
    groups[group + AUX_WORD + slot] = 0;
    groups[group + LIMIT_WORD] = 1;
    assert_eq!(registration_diagnostics(&groups, id), [0, GAME_MS, 1, 0, 1]);
}

#[test]
fn startup_instruments_leave_the_first_landscape_slot_free() {
    let (mut dx7, mut ngi) = started_textures();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    let queue = ngi.world_queue_79516c;
    let window = dx7.window();
    assert!(ngi.open_sound_11900(&mut dx7, window));
    open_terrain_shade_for_test(&mut ngi, &mut dx7);
    ngi.terrain_view = TerrainView::new();
    ngi.terrain_buffers.settings_72c34[26] = 1;
    ngi.terrain_buffers.settings_72c34[30] = 0;
    let renderer = ngi.drivers.renderer;
    let renderer_refs = ngi.heap.word(renderer + 4, 0x7d83);
    let row = ngi.components.count_795284 as usize;
    ngi.components.rows_666b8[row..row + 2]
        .copy_from_slice(&[[2, 0x026e0000, 0, 0x0272ebe0], COMPONENT_ROW]);
    ngi.components.count_795284 += 2;

    ngi.load_camera_7a50(&mut dx7, 1, GAME_MS).unwrap();
    ngi.load_camera_7a50(&mut dx7, 2, GAME_MS).unwrap();
    assert!(ngi.heap.mapped(queue));
    assert_eq!(ngi.world_queue_79516c, queue);
    for instrument in &ngi.terrain_view.instruments {
        assert_ne!(instrument.wrapper[2], 0);
        let node = (&instrument.owner[1..0x134 / 4]).try_into().unwrap();
        assert_eq!(fparkan_x87::terrain::scene::object_id_55240(node), 0);
        assert_eq!(fparkan_x87::terrain::scene::parent_54a50(node), 0);
    }
    assert_eq!(ngi.heap.word(queue + 4, 0x5a14), 0);

    let base = 0x3d601000;
    let reflection_list = 0x3d60d000;
    let reflection_listener = 0x3d60d100;
    system_fixture::install(&mut dx7, 0xbf800000);
    dx7.queue_news(
        landscape_allocations(base, 0x3d600800, 0x3d600400)
            .chain([reflection_list, reflection_listener]),
    );
    use super::live_registration::{take_count_observations, CountObservation, UnregisterStage};
    let _ = take_count_observations();
    let mut scene = ngi
        .register_and_notify_landscape(&mut dx7, STEM, GAME_MS, CLOCK_MS)
        .unwrap();
    assert_eq!(
        take_count_observations(),
        [
            CountObservation::Query {
                queue,
                scene,
                count: 0
            },
            CountObservation::Read { queue, count: 0 },
            CountObservation::Write { queue, count: 1 },
        ]
    );
    system_fixture::assert_system(&ngi.heap, scene);
    let system_releases = system_fixture::releases(&ngi.heap);
    let id = ngi.heap.word(scene + 0x120, 0x55240);
    assert_eq!(id, LANDSCAPE_ID);
    assert_eq!(scene, base + 4);
    assert_eq!(ngi.world_object_7860(id), scene);
    assert_eq!(
        registration_diagnostics(&ngi.groups_1554a8, id),
        [scene, id, 1, base + 0x138, 1]
    );
    assert_eq!(ngi.heap.word(queue + 4, 0x5a19), 1);
    assert_eq!(ngi.heap.word(scene + 0x7ccc, 0x13d70), base + 0x138);
    let reflection = ngi.terrain_view.reflection;
    assert_ne!(reflection.owner_address, 0);
    assert_ne!(reflection.component_address, 0);
    assert_eq!(reflection.owner[5], reflection_list);
    assert_eq!(reflection.owner[0x194 / 4], reflection_listener);

    ngi.release_cameras_888e(&mut dx7);
    assert_eq!(ngi.heap.word(queue + 4, 0x5a14), 1);
    let releases = dx7.release_log.len();
    let _ = take_count_observations();
    let released_scene = scene;
    let result = fparkan_x87::iron3d::release_landscape_a1956(&mut scene, |_, scene, flag| {
        ngi.delete_landscape_87e0(&mut dx7, scene, flag)
    });
    assert_eq!(result, 0);
    assert_eq!(scene, 0);
    assert_eq!(
        take_count_observations(),
        [
            CountObservation::Unregister {
                stage: UnregisterStage::Clock,
                queue,
                scene: released_scene,
                slot: 0,
                auxiliary: 0,
                stamp: LANDSCAPE_ID,
                class_count: 1,
                count: 1,
            },
            CountObservation::Unregister {
                stage: UnregisterStage::Count,
                queue,
                scene: released_scene,
                slot: 0,
                auxiliary: 0,
                stamp: GAME_MS,
                class_count: 0,
                count: 1,
            },
            CountObservation::Write { queue, count: 0 },
        ]
    );
    assert!(dx7.release_log[releases..]
        .windows(system_releases.len())
        .any(|events| events == system_releases));
    assert_eq!(ngi.terrain_view.reflection.owner_address, 0);
    assert_eq!(ngi.terrain_view.reflection.component_address, 0);
    assert!(!ngi.heap.mapped(reflection_list));
    assert!(!ngi.heap.mapped(reflection_listener));
    assert_eq!(ngi.heap.word(renderer + 4, 0x7d83), renderer_refs);
    ngi.close_world_queue_136b1(&mut dx7);
    assert_eq!(ngi.world_queue_79516c, 0);
    assert!(!ngi.heap.mapped(queue));
}

fn assert_groups(actual: &[u32], expected: &[u32]) {
    assert_eq!(actual.len(), expected.len());
    if actual != expected {
        let (i, (&actual, &expected)) = actual
            .iter()
            .zip(expected)
            .enumerate()
            .find(|(_, (actual, expected))| actual != expected)
            .unwrap();
        panic!("group word {i:#x}: actual {actual:08x}, expected {expected:08x}");
    }
}

// Terrain.dll 0xe8a0 with the node at +4, compared with s7m14-scene.log.
fn expected_landscape(
    base: u32,
    height: u32,
    list: u32,
    group: u32,
    sound: u32,
    renderer: u32,
    shade: u32,
) -> Vec<u32> {
    let mut block = vec![0xbaadf00d; 0x7d40 / 4];
    block[..8].copy_from_slice(&[0x100644d0, 0x10064474, 0, 0, u32::MAX, list, 0, 10]);
    let mut matrix = [0; 16];
    for i in [0, 5, 10, 15] {
        matrix[i] = 0x3f800000;
    }
    for destination in block[0x20 / 4..0x120 / 4].chunks_exact_mut(16) {
        destination.copy_from_slice(&matrix);
    }
    block[0x120 / 4] = 0;
    block[0x124 / 4] = LANDSCAPE_ID;
    block[0x12c / 4] = 0;
    block[0x134 / 4..=0x144 / 4]
        .copy_from_slice(&[0x10064444, 0x10064404, 0x100643d0, 0x1006437c, 0x1006436c]);
    block[0x274 / 4] = 0;
    // Terrain.dll 0xe8a0 @0xe8e7..0xeacd, s7m26-before.log L 0.
    block[0x1e8 / 4..][..2].copy_from_slice(&[0, 0xfffffffe]);
    for words in block[0x214 / 4..][..15].chunks_exact_mut(5) {
        words.copy_from_slice(&[0, 0xfffffffe, u32::MAX, u32::MAX, u32::MAX]);
    }
    for (field, address, _, cap) in LISTS {
        block[field / 4..][..3].copy_from_slice(&[address, 0, cap]);
    }
    block[0x170 / 4] = base + 0x7c48;
    block[0x27c / 4] = 2;
    block[0x7c98 / 4..][..17].copy_from_slice(&[
        1, 0, 0, 0xbaadf00d, 0, 0, 0, 0, 0, 0, 0, 0, 0xbf800000, 0, 0, 0, 0,
    ]);
    block[0x7b64 / 4] = CELLS[0][0] + 4;
    block[0x7b70 / 4] = CELLS[1][0] + 4;
    block[0x7b68 / 4] = CELLS[2][0] + 4;
    // Terrain.dll 0xee54, synthetic mesh from s7m25-mesh.log, row M 7 0.
    for (offset, value) in [
        (0x148, VIEW + 0x10),
        (0x14c, VIEW + 0xf4),
        (0x150, VIEW + 0x22c),
        (0x284, 1),
        (0x288, 2),
        (0x28c, 2),
        (0x294, VIEW + 0x1c4),
        (0x298, 0xc),
        (0x29c, VIEW + 0x1dc),
        (0x2a0, 4),
        (0x2a4, 0),
        (0x2ac, 0),
        (0x2b4, VIEW + 0x1e4),
        (0x2b8, 4),
        (0x2bc, VIEW + 0x1ec),
        (0x2c0, 4),
        (0x2ec, VIEW + 0x1f0),
        (0x2f0, 4),
        (0x2f4, VIEW + 0x1f4),
        (0x7b60, GRID),
        (0x7c28, LIBRARY),
    ] {
        block[offset / 4] = value;
    }
    block[0x7b80 / 4..][..24].copy_from_slice(&[
        0x40400000, 0xc0800000, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ]);
    block[0x7bf4 / 4] = group;
    block[0x7bfc / 4] = LIGHT;
    block[0x7bec / 4] = 0x4100_0000;
    block[0x7be8 / 4] = system_fixture::EFFECT;
    block[0x7bf0 / 4] = system_fixture::COLL;
    block[0x7bf8 / 4] = sound;
    block[0x7c18 / 4] = shade;
    block[0x7c1c / 4] = renderer;
    block[0x7c20 / 4] = 0;
    block[0x7c24 / 4] = 0x10;
    block[0x7c90 / 4] = 0;
    block[0x7c94 / 4] = 2;
    block[0x7cdc / 4] = height;
    block
}

fn expected_mesh_objects(expected: &mut Heap, mesh: Arc<[u8]>, name: u32) {
    expected.map_view(VIEW, mesh);
    expected.blocks.insert(
        GRID,
        vec![
            0xbaadf00d, 0x40400000, 0xc0800000, 0x40800000, 0x41000000, 0x3e800000, 0x3e000000, 3,
            2, 6,
        ],
    );
    let mut library = vec![0xbaadf00d; 0x68 / 4];
    library[..6].copy_from_slice(&[0x100318bc, 9, VIEW, VIEW + 0x230, name, 1]);
    library[0x5c / 4] = 0x41c3_0000;
    library[0x64 / 4] = 0xbaad0000;
    expected.blocks.insert(LIBRARY, library);

    const NAME: &[u8] = b"DATA\\MAPS\\test\\land.msh\0";
    let mut bytes = 0xbaadf00du32.to_le_bytes().repeat(NAME.len().div_ceil(4));
    bytes[..NAME.len()].copy_from_slice(NAME);
    assert_ne!(name, 0);
    assert!(expected
        .blocks
        .insert(
            name,
            bytes
                .chunks_exact(4)
                .map(|word| { u32::from_le_bytes(word.try_into().unwrap()) })
                .collect()
        )
        .is_none());
}

fn expected_cell_objects(expected: &mut Heap) {
    for (_, address, bytes, _) in LISTS {
        assert!(expected
            .blocks
            .insert(address, vec![0xbaadf00d; bytes / 4])
            .is_none());
    }
    // The fixture's two 28-byte faces start at the type-21 payload. The
    // group-byte stores leave their padding from the original allocation.
    expected.blocks.get_mut(&LISTS[0].1).unwrap()[..4].copy_from_slice(&[
        VIEW + 0x1f4,
        0xbaad_f000,
        VIEW + 0x210,
        0xbaad_f000,
    ]);
    // s7m26-cells.log C 6 0 0 0, with fixture addresses based at 0x39100000.
    for (addresses, bytes, cap) in [
        (CELLS[0], 0x28, 5),
        (CELLS[1], 0x190, 100),
        (CELLS[2], 0x14, 5),
    ] {
        let mut array = vec![6];
        for &list in &addresses[1..] {
            array.extend([list, 0, cap]);
            assert!(expected
                .blocks
                .insert(list, vec![0xbaadf00d; bytes / 4])
                .is_none());
        }
        assert!(expected.blocks.insert(addresses[0], array).is_none());
    }
}

#[test]
fn world_queue_and_landscape_lifetime() {
    for height in [0xbf800000, 0x7f812345] {
        let (mut dx7, mut ngi) = started_textures();
        let window = dx7.window();
        assert!(ngi.open_sound_11900(&mut dx7, window));
        let sound = ngi.sound.singleton_3a580;
        assert_eq!(ngi.heap.word(sound + 0x50, 0xc914), 1);
        assert_eq!(ngi.heap.word(sound + 0x70, 0xc890), 0);
        ngi.attach_net_48f0(&mut dx7);
        system_fixture::initialize(&mut ngi.heap);
        let initial = ngi.heap.clone();
        assert_eq!(ngi.world_queue_79516c, 0);
        assert_eq!(ngi.queue_count_7951d0, 0);
        assert_eq!(ngi.queue_7951f0, 0);
        assert!(ngi.classes_3a758.is_empty());
        assert!(ngi.groups_1554a8.is_empty());
        ngi.components.count_795284 = 3;
        ngi.components.rows_666b8[0] = [6, 0x026e0000, 0, 0x0270d130];
        ngi.components.rows_666b8[1] = COMPONENT_ROW;
        ngi.components.rows_666b8[2] = [0, 0x026e0000, 0, 0x02707720];

        ngi.init_world_queue_13ec8(&mut dx7).unwrap();
        let queue = ngi.world_queue_79516c;
        assert_ne!(queue, 0);
        assert_eq!(ngi.queue_7951f0, queue);
        assert_eq!(ngi.queue_count_7951d0, 1);
        let expected = expected_offline_queue(&initial, &ngi.heap, queue);
        let net_releases = offline_queue_releases(&ngi.heap, queue);
        assert_eq!(ngi.queue_player.mode_2a470, u32::MAX);
        assert_eq!(ngi.queue_player.local_id_13b2fc, 0);
        assert_eq!(
            super::super::world_queue_mode_33e8(
                &ngi.heap,
                ngi.queue_count_7951d0,
                ngi.queue_7951f0
            ),
            Ok(u32::MAX)
        );
        assert_eq!(ngi.heap, expected);
        let queued = expected;
        construct_terrain_shade_for_test(&mut ngi, &mut dx7);
        let mut initial = restore_queue_blocks(&ngi.heap, &initial, &queued);
        let objects = dx7.live_objects();
        let mut expected = ngi.heap.clone();
        let queue_only = expected.clone();
        let mut classes = vec![0; 15 * 3001];
        assert_eq!(ngi.classes_3a758, classes);
        let mut groups = expected_queue_groups();
        assert_groups(&ngi.groups_1554a8, &groups);
        assert_eq!(
            get_queue_5230(ngi.queue_count_7951d0, ngi.queue_7951f0),
            queue
        );

        let base = 0x3d601000;
        let list = 0x3d600800;
        let group = 0x3d600400;
        let renderer = ngi.drivers.renderer;
        let refs = ngi.heap.word(renderer + 4, 0x10180);
        let mesh = system_fixture::install(&mut dx7, height);
        dx7.queue_news(landscape_allocations(base, list, group));
        let loads = dx7.release_log.len();
        let scene = ngi
            .register_landscape_7a50(&mut dx7, STEM, CLOCK_MS)
            .unwrap();
        let system_releases = system_fixture::releases(&ngi.heap);
        assert_eq!(
            dx7.release_log[loads..],
            system_fixture::construction_releases()
        );
        assert_eq!(ngi.res_files.head, LIBRARY);
        let name = ngi.heap.word(LIBRARY + 0x10, 0x11de9);
        assert_eq!(ngi.components.last_795288, base);
        assert_ne!(base, queue);
        // s7m10-land.cpp/.log, M 32000000 32000004 00000000.
        // The external scene is the next four bytes of the allocated base.
        assert_eq!(scene, base + 4);
        classes[3001] = 1;
        classes[3002] = scene;
        assert_eq!(ngi.classes_3a758, classes);
        expect_registered_slot(&mut groups, base);
        assert_groups(&ngi.groups_1554a8, &groups);
        assert_eq!(ngi.heap.word(base + 0x14, 0), list);
        assert_ne!(list, queue);
        assert_ne!(list, base);
        expected.blocks.insert(
            base,
            expected_landscape(
                base,
                height,
                list,
                group,
                sound,
                renderer,
                ngi.terrain_buffers.shade_71f78,
            ),
        );
        expected.blocks.insert(list, vec![0xbaadf00d; 10]);
        expect_light(&mut expected, scene);
        expected
            .blocks
            .insert(group, vec![0x100316f0, 1, scene, 0, 0, 0, 0x032912a8, 0]);
        expected.set_word(sound + 0x50, 2, 0xc918);
        expected.set_word(sound + 0x70, group, 0xc896);
        expected.set_word(renderer + 4, refs + 1, 0x10180);
        expected.set_word(queue + 4, 1, 0x5a19);
        expected_mesh_objects(&mut expected, mesh, name);
        expected_cell_objects(&mut expected);
        system_fixture::expect_globals(&mut expected, true);
        system_fixture::assert_active_heap(&ngi.heap, &expected, scene);

        let selected = first_landscape_79d0(
            queue,
            |owner, kind, count| {
                assert_eq!(owner, queue);
                assert_eq!(kind, 1);
                assert_eq!(*count, queue);
                let result = class_objects_7a00(&ngi.classes_3a758, kind, count);
                assert_eq!(*count, 1);
                assert_eq!(result, 0x1003d640);
                result
            },
            |pointer| {
                assert_eq!(pointer, 0x1003d640);
                ngi.classes_3a758[((pointer - 0x1003a758) / 4) as usize]
            },
        );
        assert_eq!(selected, scene);
        let mut handle = 0x11223344;
        assert_eq!(
            query_scene_10680(
                &ngi.heap,
                selected,
                5,
                &mut handle,
                |_, _, _| unreachable!()
            ),
            1
        );
        assert_eq!(handle, base + 0x134);
        assert_eq!(ngi.heap.word(handle + 0x7ba8, 0xfe80), height);

        ngi.init_world_queue_13ec8(&mut dx7).unwrap();
        assert_eq!(ngi.world_queue_79516c, queue);
        assert_eq!(ngi.queue_count_7951d0, 1);
        assert_eq!(ngi.queue_7951f0, queue);
        assert_eq!(ngi.classes_3a758, classes);
        assert_groups(&ngi.groups_1554a8, &groups);
        system_fixture::assert_active_heap(&ngi.heap, &expected, scene);
        assert_eq!(ngi.components.last_795288, base);

        let releases = dx7.release_log.len();
        assert!(ngi
            .register_landscape_7a50(&mut dx7, STEM, CLOCK_MS)
            .unwrap_err()
            .contains("0x55f0"));
        assert_eq!(ngi.components.last_795288, base);
        assert_eq!(ngi.classes_3a758, classes);
        assert_groups(&ngi.groups_1554a8, &groups);
        system_fixture::assert_active_heap(&ngi.heap, &expected, scene);
        assert_eq!(dx7.release_log.len(), releases);

        ngi.game_ms_32a38 = GAME_MS;
        ngi.classes_3a758[3001] = 2;
        let error = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ngi.delete_landscape_87e0(&mut dx7, scene, 1);
        }))
        .unwrap_err();
        assert!(error.downcast_ref::<String>().unwrap().contains("0x6020"));
        assert_eq!(ngi.classes_3a758[3001], 2);
        assert_eq!(ngi.classes_3a758[3002], scene);
        assert_groups(&ngi.groups_1554a8, &groups);
        system_fixture::assert_active_heap(&ngi.heap, &expected, scene);
        assert_eq!(dx7.release_log.len(), releases);
        ngi.classes_3a758[3001] = 1;

        let mut queue_only = queue_only;
        activate_light_for_release(&mut ngi, &mut dx7, scene, &mut queue_only);
        expect_light_residue(&ngi, scene, &mut initial);
        assert_eq!(ngi.delete_landscape_87e0(&mut dx7, scene, 1), 0);
        system_fixture::expect_globals(&mut queue_only, false);
        classes[3001] = 0;
        assert_eq!(ngi.classes_3a758, classes);
        expect_unregistered_slot(&mut groups);
        assert_groups(&ngi.groups_1554a8, &groups);
        assert_heap_equal(&ngi.heap, &queue_only);
        assert_eq!(ngi.res_files.head, 0);
        assert_eq!(ngi.heap.word(renderer + 4, 0x7d83), refs);
        assert_eq!(ngi.world_queue_79516c, queue);
        let mut expected_releases = landscape_releases(base, list, group, name, system_releases);
        assert_eq!(dx7.release_log[releases..], expected_releases);
        ngi.close_world_queue_136b1(&mut dx7);
        assert_eq!(ngi.world_queue_79516c, 0);
        assert_eq!(ngi.queue_count_7951d0, 0);
        assert_eq!(ngi.queue_7951f0, queue);
        assert_eq!(get_queue_5230(ngi.queue_count_7951d0, ngi.queue_7951f0), 0);
        assert_eq!(ngi.classes_3a758, classes);
        assert_groups(&ngi.groups_1554a8, &groups);
        assert_eq!(ngi.components.last_795288, base);
        let mut initial = initial;
        system_fixture::expect_globals(&mut initial, false);
        assert_heap_equal(&ngi.heap, &initial);
        assert_eq!(dx7.live_objects(), objects);
        assert_eq!(ngi.heap.word(sound + 0x50, 0xc923), 1);
        assert_eq!(ngi.heap.word(sound + 0x70, 0xd9cd), 0);
        expected_releases.extend(net_releases);
        assert_eq!(dx7.release_log[releases..], expected_releases);
        ngi.close_world_queue_136b1(&mut dx7);
        assert_eq!(ngi.heap, initial);
        assert_eq!(ngi.classes_3a758, classes);
        assert_eq!(dx7.release_log.len(), releases + expected_releases.len());
        ngi.close_sound_11950(&mut dx7);
        assert_eq!(ngi.sound.singleton_3a580, 0);
    }
}

#[test]
fn world_queue_and_landscape_failed_initialization() {
    let (mut dx7, mut ngi) = started_textures();
    ngi.attach_net_48f0(&mut dx7);
    let initial = ngi.heap.clone();
    let releases = dx7.release_log.len();
    ngi.queue_player.number_a5940 = 6;
    dx7.queue_news([0]);
    for _ in 0..2 {
        assert!(ngi
            .init_world_queue_13ec8(&mut dx7)
            .unwrap_err()
            .contains("0x13ec8"));
        assert_eq!(ngi.queue_count_7951d0, 1);
        assert_eq!(ngi.queue_7951f0, 0);
        assert_eq!(ngi.world_queue_79516c, 0);
        assert_eq!(ngi.queue_player.get_net_player_num_9110(), 6);
        assert!(ngi.classes_3a758.is_empty());
        assert!(ngi.groups_1554a8.is_empty());
        assert_eq!(ngi.heap, initial);
    }
    ngi.close_world_queue_136b1(&mut dx7);
    assert_eq!(ngi.heap, initial);
    assert_eq!(dx7.release_log.len(), releases);

    let (mut dx7, mut ngi) = started_textures();
    ngi.attach_net_48f0(&mut dx7);
    let initial = ngi.heap.clone();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    let queue = ngi.world_queue_79516c;
    let net_releases = offline_queue_releases(&ngi.heap, queue);
    let queue_only = ngi.heap.clone();
    let groups = expected_queue_groups();
    ngi.components.last_795288 = 0x11223344;
    assert!(ngi
        .register_landscape_7a50(&mut dx7, STEM, CLOCK_MS)
        .unwrap_err()
        .contains("0x7a9e"));
    assert_eq!(ngi.components.last_795288, 0x11223344);
    assert_heap_equal(&ngi.heap, &queue_only);
    assert_eq!(ngi.classes_3a758, vec![0; 15 * 3001]);
    assert_groups(&ngi.groups_1554a8, &groups);

    ngi.components.count_795284 = 1;
    ngi.components.rows_666b8[0] = [0, 0x026e0000, 0, 0x02707720];
    assert!(ngi
        .register_landscape_7a50(&mut dx7, STEM, CLOCK_MS)
        .unwrap_err()
        .contains("0x7bdc"));
    assert_eq!(ngi.components.last_795288, 0x11223344);
    assert_eq!(ngi.heap, queue_only);
    ngi.components.rows_666b8[0] = COMPONENT_ROW;
    dx7.queue_news([0]);
    assert_eq!(
        ngi.register_and_notify_landscape(&mut dx7, STEM, GAME_MS, CLOCK_MS)
            .unwrap(),
        0
    );
    assert_eq!(ngi.components.last_795288, 0);
    assert_eq!(ngi.heap, queue_only);
    assert_eq!(ngi.classes_3a758, vec![0; 15 * 3001]);
    assert_groups(&ngi.groups_1554a8, &groups);
    let releases = dx7.release_log.len();
    ngi.close_world_queue_136b1(&mut dx7);
    assert_eq!(ngi.heap, initial);
    assert_eq!(ngi.queue_7951f0, queue);
    assert_eq!(ngi.queue_count_7951d0, 0);
    assert_eq!(ngi.world_queue_79516c, 0);
    assert_eq!(dx7.release_log[releases..], net_releases);
    assert!(ngi
        .register_landscape_7a50(&mut dx7, STEM, CLOCK_MS)
        .unwrap_err()
        .contains("0x55f0"));
    assert_eq!(ngi.heap, initial);
    assert_groups(&ngi.groups_1554a8, &groups);
}

#[test]
fn landscape_registration_survives_scene_list_allocation_failure() {
    let (mut dx7, mut ngi) = started_textures();
    let window = dx7.window();
    assert!(ngi.open_sound_11900(&mut dx7, window));
    let sound = ngi.sound.singleton_3a580;
    assert_eq!(ngi.heap.word(sound + 0x50, 0xc914), 1);
    assert_eq!(ngi.heap.word(sound + 0x70, 0xc890), 0);
    ngi.attach_net_48f0(&mut dx7);
    system_fixture::initialize(&mut ngi.heap);
    let initial = ngi.heap.clone();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    let queue = ngi.world_queue_79516c;
    let net_releases = offline_queue_releases(&ngi.heap, queue);
    let queued = expected_offline_queue(&initial, &ngi.heap, queue);
    assert_eq!(ngi.heap, queued);
    construct_terrain_shade_for_test(&mut ngi, &mut dx7);
    let mut initial = restore_queue_blocks(&ngi.heap, &initial, &queued);
    let objects = dx7.live_objects();
    let mut queue_only = ngi.heap.clone();
    let mut groups = expected_queue_groups();
    let mut classes = vec![0; 15 * 3001];
    assert_groups(&ngi.groups_1554a8, &groups);
    assert_eq!(ngi.classes_3a758, classes);
    ngi.components.count_795284 = 1;
    ngi.components.rows_666b8[0] = COMPONENT_ROW;
    let base = 0x32000000;
    let height = 0xbf800000;
    let group = 0x3d600400;
    let renderer = ngi.drivers.renderer;
    let refs = ngi.heap.word(renderer + 4, 0x10180);
    let mesh = system_fixture::install(&mut dx7, height);
    dx7.queue_news(landscape_allocations(base, 0, group));
    let mut expected = ngi.heap.clone();
    expected.blocks.insert(
        base,
        expected_landscape(
            base,
            height,
            0,
            group,
            sound,
            renderer,
            ngi.terrain_buffers.shade_71f78,
        ),
    );
    expect_light(&mut expected, base + 4);
    expected
        .blocks
        .insert(group, vec![0x100316f0, 1, base + 4, 0, 0, 0, 0x032912a8, 0]);
    expected.set_word(sound + 0x50, 2, 0xc918);
    expected.set_word(sound + 0x70, group, 0xc896);
    expected.set_word(renderer + 4, refs + 1, 0x10180);
    expected.set_word(queue + 4, 1, 0x5a19);
    let loads = dx7.release_log.len();
    let scene = ngi
        .register_landscape_7a50(&mut dx7, STEM, CLOCK_MS)
        .unwrap();
    let system_releases = system_fixture::releases(&ngi.heap);
    assert_eq!(
        dx7.release_log[loads..],
        system_fixture::construction_releases()
    );
    assert_eq!(ngi.res_files.head, LIBRARY);
    let name = ngi.heap.word(LIBRARY + 0x10, 0x11de9);
    expected_mesh_objects(&mut expected, mesh, name);
    expected_cell_objects(&mut expected);
    assert_eq!(scene, base + 4);
    assert_eq!(ngi.components.last_795288, base);
    classes[3001..3003].copy_from_slice(&[1, scene]);
    assert_eq!(ngi.classes_3a758, classes);
    expect_registered_slot(&mut groups, base);
    assert_groups(&ngi.groups_1554a8, &groups);
    system_fixture::expect_globals(&mut expected, true);
    system_fixture::assert_active_heap(&ngi.heap, &expected, scene);
    let releases = dx7.release_log.len();
    ngi.game_ms_32a38 = GAME_MS;
    activate_light_for_release(&mut ngi, &mut dx7, scene, &mut queue_only);
    expect_light_residue(&ngi, scene, &mut initial);
    assert_eq!(ngi.delete_landscape_87e0(&mut dx7, scene, 1), 0);
    system_fixture::expect_globals(&mut queue_only, false);
    classes[3001] = 0;
    assert_eq!(ngi.classes_3a758, classes);
    expect_unregistered_slot(&mut groups);
    assert_groups(&ngi.groups_1554a8, &groups);
    assert_eq!(ngi.heap, queue_only);
    assert_eq!(ngi.res_files.head, 0);
    assert_eq!(ngi.heap.word(renderer + 4, 0x7d83), refs);
    assert_eq!(ngi.world_queue_79516c, queue);
    let mut expected_releases = landscape_releases(base, 0, group, name, system_releases);
    assert_eq!(dx7.release_log[releases..], expected_releases);
    ngi.close_world_queue_136b1(&mut dx7);
    expected_releases.extend(net_releases);
    assert_eq!(dx7.release_log[releases..], expected_releases);
    assert_eq!(ngi.classes_3a758[3001..3003], [0, scene]);
    system_fixture::expect_globals(&mut initial, false);
    assert_heap_equal(&ngi.heap, &initial);
    assert_eq!(dx7.live_objects(), objects);
    assert_eq!(ngi.heap.word(sound + 0x50, 0xc923), 1);
    assert_eq!(ngi.heap.word(sound + 0x70, 0xd9cd), 0);
    ngi.close_sound_11950(&mut dx7);
    assert_eq!(ngi.sound.singleton_3a580, 0);
}
