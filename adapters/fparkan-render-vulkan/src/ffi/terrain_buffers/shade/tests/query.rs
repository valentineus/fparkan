use super::*;
use crate::ffi::dx7_tests::{
    construct_terrain_shade_for_test, prepare_shade_fixture, release_terrain_shade_for_test,
};
use crate::ffi::terrain_view::TerrainView;

const BASE: u32 = 0x035e4c20;
const OUTER: u32 = 0x12340100;
const MANAGER: u32 = 0x03d6c930;
const GUARD: [u32; 3] = [0x10203040, 0xdeadbeef, 0x44556677];

#[test]
fn terrain_shade_query_matches_native_vectors() {
    // GOG Terrain.dll af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
    // s7k3-query.txt, Q (all 570 rows).
    let mut count = 0;
    for offset in [0, 4, 8] {
        for mode in 0..5 {
            for id in (0..=0x22).chain([0x100, 0x80000000, 0xffffffff]) {
                let mut heap = Heap::default();
                let mut words = vec![BACKGROUND; 0x1950 / 4];
                words[..3].copy_from_slice(&[0x10065108, 0x100650e8, 0x100650d8]);
                words[0xc10 / 4] = if mode >= 2 { OUTER } else { 0 };
                words[0xc14 / 4] = if mode == 1 { 0 } else { MANAGER };
                heap.blocks.insert(BASE, words);
                let before = heap.blocks.clone();
                let mut guard = GUARD;
                let out_address = std::ptr::from_ref(&guard[1]);
                let mut calls = 0;
                let interface = BASE + offset;
                // Offsets +4 and +8 enter 28790 after SUB ECX in 2d0d0/2d100.
                let eax = query_28790(
                    &heap,
                    interface - offset,
                    id,
                    &mut guard[1],
                    |this, delegated_id, out| {
                        assert_eq!((this, delegated_id), (OUTER, id));
                        assert_eq!(std::ptr::from_ref(out), out_address);
                        assert_eq!(*out, GUARD[1]);
                        calls += 1;
                        match mode {
                            2 => 0x88881234,
                            3 | 4 => {
                                *out = 0xa5ab0000 | id;
                                if mode == 3 {
                                    0
                                } else {
                                    0xfffffffe
                                }
                            }
                            _ => unreachable!("unexpected outer delegation"),
                        }
                    },
                );
                let (expected_eax, expected_out) = match mode {
                    0 | 1 => match id {
                        0 | 0xf => (1, BASE),
                        0xc => (1, BASE + 8),
                        0xd => (1, if mode == 0 { MANAGER } else { 0 }),
                        0x21 => (1, BASE + 4),
                        _ => (0, GUARD[1]),
                    },
                    2 => (0x88881234, GUARD[1]),
                    3 => (0, 0xa5ab0000 | id),
                    4 => (0xfffffffe, 0xa5ab0000 | id),
                    _ => unreachable!(),
                };
                assert_eq!(
                    (eax, guard),
                    (expected_eax, [GUARD[0], expected_out, GUARD[2]]),
                    "Q {offset:x} {mode:x} {id:x}"
                );
                assert_eq!(
                    calls,
                    usize::from(mode >= 2),
                    "Q {offset:x} {mode:x} {id:x}"
                );
                assert_eq!(heap.blocks, before, "Q {offset:x} {mode:x} {id:x}");
                count += 1;
            }
        }
    }
    assert_eq!(count, 570);
}

#[test]
fn terrain_shade_query_reads_manager_only_for_local_id_d() {
    let mut heap = Heap::default();
    // No +0xc14 word is mapped. The other local cases and all delegated
    // requests must complete without reading the manager.
    heap.blocks.insert(BASE, vec![0; 0xc14 / 4]);
    for (id, expected) in [
        (0, (1, BASE)),
        (0xc, (1, BASE + 8)),
        (0xf, (1, BASE)),
        (0x21, (1, BASE + 4)),
        (0xffffffff, (0, GUARD[1])),
    ] {
        let mut out = GUARD[1];
        let eax = query_28790(&heap, BASE, id, &mut out, |_, _, _| unreachable!());
        assert_eq!((eax, out), expected);
    }
    heap.set_word(BASE + 0xc10, OUTER, 0);
    for id in [0xd, 0xffffffff] {
        let mut out = GUARD[1];
        let eax = query_28790(&heap, BASE, id, &mut out, |outer, delegated_id, out| {
            assert_eq!((outer, delegated_id), (OUTER, id));
            *out = MANAGER;
            1
        });
        assert_eq!((eax, out), (1, MANAGER));
    }
    // Synthetic null-this mapping to cover the two null adjustment branches.
    // Not an executable invocation in the native GOG vectors.
    heap.blocks.insert(0xc10, vec![0]);
    for id in [0xc, 0x21] {
        let mut out = GUARD[1];
        let eax = query_28790(&heap, 0, id, &mut out, |_, _, _| unreachable!());
        assert_eq!((eax, out), (1, 0));
    }
}

#[test]
fn terrain_camera_shade_binds_all_three_existing_owners() {
    let (mut dx7, mut ngi) = started_textures();
    ngi.terrain_get_world_166a0(&mut dx7);
    let renderer = ngi.world_renderer;
    let before_fixture = ngi.heap.blocks.clone();
    prepare_shade_fixture(&mut ngi, &mut dx7);
    let initial = ngi.heap.blocks.clone();
    let initial_refs = ngi.heap.word(renderer + 4, 0);
    let initial_live = dx7.live_objects();
    let initial_answers = dx7.answers_left();
    let initial_calls = dx7.release_log.len();
    let before = [
        ngi.terrain_view.main,
        ngi.terrain_view.instruments[0],
        ngi.terrain_view.instruments[1],
    ];
    let error = ngi.bind_camera_shade_4edf0(&mut dx7, 1).unwrap_err();
    assert!(error.contains("Terrain.dll RVA 0x4edf0"), "{error}");
    assert_eq!(globals(&ngi), [0, 0]);
    assert_eq!(ngi.heap.blocks, initial);
    assert_eq!(dx7.answers_left(), initial_answers);
    assert_eq!(dx7.release_log.len(), initial_calls);

    let shade = construct_terrain_shade_for_test(&mut ngi, &mut dx7);
    let bound_before = [
        ngi.terrain_view.main,
        ngi.terrain_view.instruments[0],
        ngi.terrain_view.instruments[1],
    ];
    // GetShade's constructor prepared the renderer and primitive buffers,
    // but the renderer and three interface slots in each owner have yet to be populated.
    for (initial, pair) in before.into_iter().zip(bound_before) {
        assert_eq!(
            &pair.owner[0x184 / 4..0x194 / 4],
            &initial.owner[0x184 / 4..0x194 / 4]
        );
        assert_eq!(&pair.owner[0x184 / 4..0x194 / 4], &[0; 4]);
        assert_eq!(
            [pair.component[0x21c / 4], pair.component[0x220 / 4]],
            [0; 2]
        );
    }
    let heap_before = ngi.heap.blocks.clone();
    let state = globals(&ngi);
    let refs = ngi.heap.word(renderer + 4, 0);
    let answers = dx7.answers_left();
    let calls = dx7.release_log.len();
    let buffers = ngi.terrain_buffers.primitive_buffers;
    let object = ngi.terrain_buffers.shader.object_72068;
    assert_ne!(object, 0);
    assert_eq!(ngi.terrain_buffers.shader.created_7206c, 1);
    // The camera path performs LoadComponent for the existing singleton.
    ngi.components.last_795288 = 0x12345678;
    for index in [1, 2, 0] {
        ngi.bind_camera_shade_4edf0(&mut dx7, index).unwrap();
        let pair = if index == 0 {
            &mut ngi.terrain_view.main
        } else {
            &mut ngi.terrain_view.instruments[index - 1]
        };
        pair.owner[0x184 / 4] = renderer;
        ngi.notify_camera_pair_4fb60(index, 1);
        ngi.activate_camera_pair(index);
    }

    let after = [
        ngi.terrain_view.main,
        ngi.terrain_view.instruments[0],
        ngi.terrain_view.instruments[1],
    ];
    let width = ngi.heap.word(renderer + 0x28, 0);
    let height = ngi.heap.word(renderer + 0x2c, 0);
    for (index, (mut expected, actual)) in bound_before.into_iter().zip(after).enumerate() {
        let (scratch1, scratch2) = if index == 0 {
            (0x10054b53, 0x100084c1)
        } else {
            (0, 0x10007db6)
        };
        expected.owner[0x13c / 4..=0x15c / 4].copy_from_slice(&[
            0,
            scratch1,
            0x80000000,
            0x3e4ccccd,
            0x461c4000,
            0x3fd9999a,
            scratch2,
            expected.owner_address + 4,
            0x3e9b27ce,
        ]);
        expected.owner[0x184 / 4] = renderer;
        expected.owner[0x188 / 4] = shade;
        expected.owner[0x18c / 4] = shade + 4;
        expected.owner[0x190 / 4] = object + 4;
        expected.owner[0x160 / 4] = 0x10060de0;
        expected.owner[0x164 / 4] = 1;
        expected.owner[0x168 / 4] = 3;
        expected.owner[0x16c / 4] = 0;
        expected.owner[0x180 / 4] = 0x3fd9999a;
        expected.component[0x228 / 4] = 0;
        expected.component[0x21c / 4] = renderer;
        expected.component[0x220 / 4] = buffers[0];
        expected.component[0x10 / 4..0x20 / 4].copy_from_slice(&[0, 0, width, height]);
        expected.component[0x234 / 4] = 0x3fd9999a;
        expected.component[0x280 / 4] = expected.owner[0x1a0 / 4];
        assert_eq!(actual.owner, expected.owner);
        assert_eq!(actual.component, expected.component);
        assert_eq!(actual.wrapper, expected.wrapper);
        assert_eq!(actual.owner_address, expected.owner_address);
        assert_eq!(actual.component_address, expected.component_address);
    }
    assert_eq!(ngi.heap.blocks, heap_before);
    assert_eq!(globals(&ngi), state);
    assert_eq!(ngi.terrain_buffers.primitive_buffers, buffers);
    assert_eq!(ngi.terrain_buffers.shader.object_72068, object);
    assert_eq!(ngi.terrain_buffers.shader.created_7206c, 1);
    assert_eq!(ngi.components.last_795288, object);
    assert_eq!(ngi.heap.word(renderer + 4, 0), refs);
    assert_eq!(dx7.answers_left(), answers);
    assert_eq!(dx7.release_log.len(), calls);

    release_terrain_shade_for_test(&mut ngi, &mut dx7, shade);
    assert_eq!(globals(&ngi), [0, shade]);
    assert_eq!(ngi.terrain_buffers.primitive_buffers, [0; 2]);
    assert_eq!(ngi.heap.word(renderer + 4, 0), initial_refs);
    assert_eq!(ngi.heap.blocks, initial);
    assert_eq!(dx7.live_objects(), initial_live);

    ngi.detach_terrain_e820(&mut dx7);
    assert_eq!(ngi.heap.blocks, before_fixture);
}

fn listener_words(scene: u32, next: u32) -> Vec<u32> {
    // Ngi32.dll RVA 0xc8c0 and 0xd0e0, first C vector in s7m19-list.log.
    vec![
        0x10031728, 1, 0, scene, 0, 0x40, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x3f800000,
        0x3f800000, 0x3f800000, 0, 0, 0x3f000000, 0x3fbf1aa0, 0x3f000000, 0, 0, 0, next,
    ]
}

#[test]
fn terrain_scene_bases_follow_camera_lifetime() {
    // Terrain.dll 0x4ebe0/0x4ec60 and 0x4fe50/0x4eeb0, with the two
    // results of the list allocation from s7m15-life.log.
    for fail_first in [false, true] {
        let (mut dx7, mut ngi) = started_textures();
        ngi.terrain_view = TerrainView::new();
        for pair in std::iter::once(&ngi.terrain_view.main).chain(&ngi.terrain_view.instruments) {
            assert_eq!(pair.owner, [0; 0x1a4 / 4]);
            assert_eq!(pair.component, [0; 0x2ac / 4]);
            assert_eq!(pair.wrapper, [0; 3]);
            assert_eq!((pair.owner_address, pair.component_address), (0, 0));
        }
        assert_eq!(ngi.terrain_view.stack, fparkan_x87::X87Stack::EMPTY);
        let window = dx7.window();
        assert!(ngi.open_sound_11900(&mut dx7, window));
        let sound = ngi.sound.singleton_3a580;
        assert_eq!(ngi.heap.word(sound + 0x50, 0xc914), 1);
        assert_eq!(ngi.heap.word(sound + 0x6c, 0xc8e3), 0);
        prepare_shade_fixture(&mut ngi, &mut dx7);
        let shade = construct_terrain_shade_for_test(&mut ngi, &mut dx7);
        let before = ngi.heap.clone();
        let calls = dx7.release_log.len();
        let initial_last = ngi.components.last_795288;
        let row = ngi.components.count_795284 as usize;
        assert!(ngi
            .load_camera_7a50(&mut dx7, 1, 1)
            .unwrap_err()
            .contains("0x7c22"));
        ngi.components.rows_666b8[row] = [2, 0x026e0000, 0, 0x0272ebe4];
        ngi.components.count_795284 += 1;
        assert!(ngi
            .load_camera_7a50(&mut dx7, 1, 1)
            .unwrap_err()
            .contains("0x7bdc"));
        assert_eq!(ngi.components.last_795288, initial_last);
        assert_eq!(ngi.heap, before);
        assert_eq!(dx7.release_log.len(), calls);
        assert_eq!(ngi.terrain_view.instruments[0].owner_address, 0);
        assert_eq!(ngi.terrain_view.instruments[0].component_address, 0);
        ngi.components.rows_666b8[row][3] = 0x0272ebe0;
        let renderer = ngi.world_renderer;
        let refs = ngi.heap.word(renderer + 4, 0x4edcd);
        if fail_first {
            dx7.queue_news([0]);
        }
        for (loaded, index) in [1, 2, 0].into_iter().enumerate() {
            ngi.load_camera_7a50(&mut dx7, index, 1).unwrap();
            let pair = if index == 0 {
                &ngi.terrain_view.main
            } else {
                &ngi.terrain_view.instruments[index - 1]
            };
            let offset = (index as u32) * 0x2000;
            assert_eq!(pair.owner_address, 0x5ffeffa0 - offset);
            assert_eq!(pair.component_address, 0x5ffef000 - offset);
            assert_eq!(ngi.components.last_795288, pair.owner_address + 0x134);
            assert_eq!(
                pair.wrapper[1..],
                [pair.owner_address, pair.owner_address + 4]
            );
            assert_eq!(pair.owner[0x184 / 4], renderer);
            assert_eq!(
                ngi.heap.word(renderer + 4, 0x4edcd),
                refs + loaded as u32 + 1
            );
            let listener = pair.owner[0x194 / 4];
            assert_ne!(listener, 0);
            assert_eq!(ngi.heap.word(sound + 0x50, 0xc914), 1);
            assert_eq!(ngi.heap.word(sound + 0x6c, 0xc8e3), listener);
        }
        let pairs = [
            ngi.terrain_view.instruments[0],
            ngi.terrain_view.instruments[1],
            ngi.terrain_view.main,
        ];
        let lists = pairs.map(|pair| pair.owner[5]);
        let listeners = pairs.map(|pair| pair.owner[0x194 / 4]);
        let mut expected_heap = before.clone();
        expected_heap.set_word(renderer + 4, refs + 3, 0x4edcd);
        let mut head = 0;
        for (index, (pair, list)) in pairs.into_iter().zip(lists).enumerate() {
            assert_eq!(list == 0, fail_first && index == 0);
            if list != 0 {
                assert!(expected_heap
                    .blocks
                    .insert(list, vec![BACKGROUND; 10])
                    .is_none());
            }
            let mut node = [0; 76];
            node[..7].copy_from_slice(&[0x10066558, 0, 0, u32::MAX, list, 0, 10]);
            for matrix in node[7..71].chunks_exact_mut(16) {
                for index in [0, 5, 10, 15] {
                    matrix[index] = 0x3f800000;
                }
            }
            assert_eq!(&pair.owner[1..0x134 / 4], &node);
            let listener = listeners[index];
            assert!(expected_heap
                .blocks
                .insert(listener, listener_words(pair.owner_address + 4, head))
                .is_none());
            head = listener;
        }
        expected_heap.set_word(sound + 0x6c, head, 0xc8e9);
        assert_eq!(ngi.heap, expected_heap);
        assert_eq!(dx7.release_log.len(), calls);
        let last = ngi.components.last_795288;
        assert!(ngi
            .load_camera_7a50(&mut dx7, 1, 1)
            .unwrap_err()
            .contains("already exists"));
        assert_eq!(ngi.components.last_795288, last);
        assert_eq!(ngi.heap, expected_heap);

        ngi.release_cameras_888e(&mut dx7);
        let after = [
            ngi.terrain_view.instruments[0],
            ngi.terrain_view.instruments[1],
            ngi.terrain_view.main,
        ];
        for (mut expected, actual) in pairs.into_iter().zip(after) {
            expected.owner[1] = 0x10066834;
            expected.wrapper[2] = 0;
            expected.wrapper[1] = 0;
            assert_eq!(actual.owner, expected.owner);
            assert_eq!(actual.component, expected.component);
            assert_eq!(actual.wrapper, expected.wrapper);
            assert_eq!((actual.owner_address, actual.component_address), (0, 0));
        }
        let releases: Vec<_> = listeners
            .into_iter()
            .zip(lists)
            .flat_map(|(listener, list)| {
                [listener, list]
                    .into_iter()
                    .filter(|&pointer| pointer != 0)
                    .map(|pointer| [2, pointer, 0, 0])
            })
            .collect();
        assert_eq!(&dx7.release_log[calls..], releases);
        assert_eq!(ngi.heap, before);
        ngi.release_cameras_888e(&mut dx7);
        assert_eq!(&dx7.release_log[calls..], releases);
        assert_eq!(ngi.heap, before);
        assert_eq!(ngi.components.last_795288, last);

        let calls = dx7.release_log.len();
        ngi.load_camera_7a50(&mut dx7, 1, 1).unwrap();
        let pair = ngi.terrain_view.instruments[0];
        assert_eq!(
            (pair.owner_address, pair.component_address),
            (pairs[0].owner_address, pairs[0].component_address)
        );
        assert_eq!(ngi.components.last_795288, pair.owner_address + 0x134);
        assert_eq!(ngi.heap.word(renderer + 4, 0x4edcd), refs + 1);
        let list = pair.owner[5];
        assert_ne!(list, 0);
        let listener = pair.owner[0x194 / 4];
        assert_ne!(listener, 0);
        assert_eq!(ngi.heap.word(sound + 0x50, 0xc914), 1);
        assert_eq!(ngi.heap.word(sound + 0x6c, 0xc8e3), listener);
        let mut expected_heap = before.clone();
        expected_heap.set_word(renderer + 4, refs + 1, 0x4edcd);
        expected_heap.set_word(sound + 0x6c, listener, 0xc8e9);
        assert!(expected_heap
            .blocks
            .insert(list, vec![BACKGROUND; 10])
            .is_none());
        assert!(expected_heap
            .blocks
            .insert(listener, listener_words(pair.owner_address + 4, 0))
            .is_none());
        assert_eq!(ngi.heap, expected_heap);

        // Ngi32.dll RVA 0xd231/0xd245, active listener with no sound buffers.
        assert_eq!(ngi.heap.word(sound + 0x70, 0xccf6), 0);
        ngi.heap.set_word(listener + 8, 1, 0xd231);
        ngi.heap.set_word(sound + 0x58, listener, 0xcceb);
        ngi.release_cameras_888e(&mut dx7);
        assert_eq!(
            &dx7.release_log[calls..],
            [[2, listener, 0, 0], [2, list, 0, 0]]
        );
        assert_eq!(ngi.terrain_view.instruments[0].owner[0x194 / 4], listener);
        assert_eq!(ngi.heap.word(sound + 0x58, 0xccda), 0);
        assert_eq!(ngi.heap.word(sound + 0x6c, 0xd24f), 0);
        assert_eq!(ngi.heap, before);

        // s7m15-life.cpp:82, has_listener=0: release the inactive listener
        // before the Terrain.dll 0x4eeb0 destructor sees the cleared slot.
        ngi.load_camera_7a50(&mut dx7, 1, 1).unwrap();
        let pair = &mut ngi.terrain_view.instruments[0];
        let listener = pair.owner[0x194 / 4];
        let list = pair.owner[5];
        assert_ne!(listener, 0);
        assert_ne!(list, 0);
        let calls = dx7.release_log.len();
        assert_eq!(
            fparkan_x87::ngi32::sound::listener::release_d220(
                &mut ngi.heap,
                &mut ngi.sound,
                listener,
                |_, _, _, _| unreachable!("Ngi32.dll RVA 0xd245: inactive listener"),
                |heap, pointer, rva| {
                    fparkan_x87::ngi32::driver::delete_block(heap, &mut dx7, pointer, rva)
                },
            ),
            0
        );
        pair.owner[0x194 / 4] = 0;
        assert_eq!(&dx7.release_log[calls..], [[2, listener, 0, 0]]);
        let calls = dx7.release_log.len();
        ngi.release_cameras_888e(&mut dx7);
        assert_eq!(&dx7.release_log[calls..], [[2, list, 0, 0]]);
        assert_eq!(ngi.terrain_view.instruments[0].owner[0x194 / 4], 0);
        assert_eq!(ngi.heap, before);

        release_terrain_shade_for_test(&mut ngi, &mut dx7, shade);
        let calls = dx7.release_log.len();
        ngi.close_sound_11950(&mut dx7);
        assert_eq!(&dx7.release_log[calls..], [[2, sound, 0, 0]]);
        assert_eq!(ngi.sound.singleton_3a580, 0);
        assert!(!ngi.heap.mapped(sound));
    }
}

#[test]
fn terrain_listener_unbind_preserves_eax() {
    // Ngi32.dll RVA 0xd290, all U vectors in s7m19-list.log. RET 4
    // ignores the four EDX ids (0, 1, 4, 0xffffffff) and the argument.
    for eax in [0, 0x10031728, 0x7fffffff, 0xffffffff] {
        for arg in [0, 1, 0x12345678, 0xffffffff] {
            assert_eq!(fparkan_platform::ngi32::vrt_unbind(eax, [arg]), eax);
        }
    }
}
