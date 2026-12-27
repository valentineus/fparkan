//! Controlled component loading through the live Building and Agent interfaces.

use super::*;
use crate::ffi::dx7_tests::started_textures;
use fparkan_msh::animesh_scene::SceneStateWord;
use fparkan_terrain::{
    building_identity::{identity_33540, set_identity_33550},
    building_kind,
    building_load::load_building_32490,
    building_query::{query_339f0, query_33ab0, BUILDING_TABLE, SCENE_TABLE},
};
use fparkan_world::registry::registration::register_object_55f0;
use fparkan_x87::{ngi32::driver::Heap, X87Stack};

const BUILDING: u32 = 0x3510_0000;
const AGENT: u32 = 0x3511_0000;
const AGENT_TABLE: u32 = 0x1002_01d4;
const IMAGE: u32 = 0x1000_0000;

#[derive(Debug, PartialEq, Eq)]
struct UnportedConstructor {
    entry: u32,
    caller: u32,
}

// The resource loader and the rest of the constructor remain controlled here.
// Both interfaces and the Agent identity live in the same Ngi heap.
fn install_building(heap: &mut Heap) {
    for (address, words) in [
        (BUILDING, 0x118 / 4),
        (AGENT, 0x7bc / 4),
        (BUILDING_TABLE, 0x30 / 4),
        (SCENE_TABLE, 1),
        (AGENT_TABLE, 0x2c / 4),
    ] {
        assert!(heap.blocks.insert(address, vec![0; words]).is_none());
    }
    for (address, value) in [
        (BUILDING, BUILDING_TABLE),
        (BUILDING + 8, SCENE_TABLE),
        (BUILDING + 0x30, AGENT),
        (BUILDING + 0x34, AGENT + 0x130),
        (BUILDING_TABLE, IMAGE + 0x33ab0),
        (BUILDING_TABLE + 0x24, IMAGE + 0x33540),
        (BUILDING_TABLE + 0x28, IMAGE + 0x33550),
        (BUILDING_TABLE + 0x2c, IMAGE + 0x33ae0),
        (SCENE_TABLE, IMAGE + 0x339f0),
        (AGENT, AGENT_TABLE),
        (AGENT_TABLE + 0x24, IMAGE + 0x17d60),
        (AGENT_TABLE + 0x28, IMAGE + 0x17d70),
    ] {
        heap.set_word(address, value, 0);
    }
}

fn agent_id(ctx: &mut (&mut Heap, &mut X87Stack), building: u32) -> u32 {
    let table = ctx.0.word(building, 0x560c);
    assert_eq!(table, BUILDING_TABLE);
    assert_eq!(ctx.0.word(table + 0x24, 0x560c), IMAGE + 0x33540);
    identity_33540(ctx.0, ctx.1, building, 0, |heap, _, agent, _, method, _| {
        assert_eq!((agent, method), (AGENT, IMAGE + 0x17d60));
        SceneStateWord::from_scene_17d60(&heap.blocks[&agent]).unwrap()
    })
}

#[test]
fn controlled_building_component_registers_its_live_agent() {
    let (mut dx7, mut ngi) = started_textures();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    ngi.acquire_terrain_world_14198(&mut dx7);
    assert_ne!(ngi.world_7951a4, 0);
    let queue = ngi.queue_7951f0;
    assert_eq!(queue, ngi.world_queue_79516c);
    let initial_count = ngi.heap.word(queue + 4, 0x55f0);
    ngi.components.count_795284 = 1;
    ngi.components.rows_666b8[0] = [1, 0, 0, TERRAIN + 0x32490];

    // An absent ID leaves the previous component unchanged.
    ngi.components.last_795288 = 0x1234;
    assert_eq!(
        ngi.components.load_component_14980(
            2,
            [0; 4],
            |_, _, _| panic!("unexpected load"),
            |_, _, _, _| 0
        ),
        0
    );
    assert_eq!(ngi.components.last_795288, 0x1234);

    // A failed allocation or construction clears last and never reaches QI.
    for allocate in [false, true] {
        let loaded = ngi.components.load_component_14980(
            1,
            [0; 4],
            |_, address, args| {
                assert_eq!(address, TERRAIN + 0x32490);
                load_building_32490(
                    args,
                    |size, site| {
                        assert_eq!((size, site), (0x118, 0x32495));
                        if allocate {
                            assert!(ngi
                                .heap
                                .blocks
                                .insert(BUILDING, vec![0xcccc_cccc; size as usize / 4])
                                .is_none());
                            BUILDING
                        } else {
                            0
                        }
                    },
                    |allocation, _, site| {
                        assert!(allocate);
                        assert_eq!((allocation, site), (BUILDING, 0x324b7));
                        0
                    },
                )
            },
            |_, _, _, _| 0,
        );
        assert_eq!((loaded, ngi.components.last_795288), (0, 0));
        if allocate {
            assert_eq!(
                ngi.heap.blocks.remove(&BUILDING).unwrap(),
                vec![0xcccc_cccc; 0x118 / 4]
            );
        } else {
            assert!(!ngi.heap.mapped(BUILDING));
        }
        assert_eq!(ngi.heap.word(queue + 4, 0x55f0), initial_count);
    }

    // The actual unfinished constructor stops before returning an EAX. Keep
    // this distinct from the two ordinary null-return paths above.
    let groups_before = ngi.groups_1554a8.clone();
    let classes_before = ngi.classes_3a758.clone();
    ngi.components.last_795288 = 0x1234;
    let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        ngi.components.load_component_14980(
            1,
            [0; 4],
            |_, address, args| {
                assert_eq!(address, TERRAIN + 0x32490);
                load_building_32490(
                    args,
                    |size, site| {
                        assert_eq!((size, site), (0x118, 0x32495));
                        assert!(ngi
                            .heap
                            .blocks
                            .insert(BUILDING, vec![0xcccc_cccc; size as usize / 4])
                            .is_none());
                        BUILDING
                    },
                    |allocation, _, caller| {
                        assert_eq!(allocation, BUILDING);
                        std::panic::panic_any(UnportedConstructor {
                            entry: 0x324d0,
                            caller,
                        })
                    },
                )
            },
            |_, _, _, _| panic!("unexpected component error"),
        )
    }))
    .unwrap_err();
    assert_eq!(
        stopped.downcast_ref::<UnportedConstructor>(),
        Some(&UnportedConstructor {
            entry: 0x324d0,
            caller: 0x324b7,
        })
    );
    assert_eq!(ngi.components.last_795288, 0x1234);
    assert_eq!(ngi.heap.blocks[&BUILDING], vec![0xcccc_cccc; 0x118 / 4]);
    assert_eq!(ngi.heap.word(queue + 4, 0x55f0), initial_count);
    assert_eq!(ngi.groups_1554a8, groups_before);
    assert_eq!(ngi.classes_3a758, classes_before);
    ngi.heap.blocks.remove(&BUILDING).unwrap();

    let (building, agent, id, registered_queue) = ngi.register_test_building();
    assert_eq!(
        (building, agent, id, registered_queue),
        (BUILDING, AGENT, 0x1300_0000, queue)
    );
}

impl Ngi {
    /// Prepare the controlled Building and register it in this Ngi's live queue.
    /// Returns the Building, Agent, assigned ID and queue.
    pub(in crate::ffi) fn register_test_building(&mut self) -> (u32, u32, u32, u32) {
        let ngi = self;
        let queue = ngi.queue_7951f0;
        assert_eq!(queue, ngi.world_queue_79516c);
        let initial_count = ngi.heap.word(queue + 4, 0x55f0);
        ngi.components.count_795284 = 1;
        ngi.components.rows_666b8[0] = [1, 0, 0, TERRAIN + 0x32490];

        // The complete Building is supplied by the fixture. The constructor callback
        // returns its address without executing the unfinished resource-loading tail.
        install_building(&mut ngi.heap);
        let loaded = ngi.components.load_component_14980(
            1,
            [0; 4],
            |_, address, args| {
                assert_eq!(address, TERRAIN + 0x32490);
                load_building_32490(
                    args,
                    |_, _| BUILDING,
                    |allocation, _, _| {
                        assert_eq!(allocation, BUILDING);
                        allocation
                    },
                )
            },
            |_, _, _, _| panic!("unexpected component error"),
        );
        assert_eq!(
            (loaded, ngi.components.last_795288),
            (BUILDING + 8, BUILDING + 8)
        );
        assert_eq!(ngi.heap.word(loaded, 0x33ab0), SCENE_TABLE);
        assert_eq!(ngi.heap.word(SCENE_TABLE, 0x33ad2), IMAGE + 0x339f0);
        let mut scene = 0;
        assert_eq!(
            query_339f0(
                &mut ngi.heap,
                loaded,
                6,
                &mut scene,
                |_, _, _, _, _| panic!("unexpected query")
            ),
            1
        );
        assert_eq!(scene, BUILDING);

        let mut count = initial_count;
        let result = register_object_55f0(
            &mut ngi.groups_1554a8,
            &mut ngi.classes_3a758,
            &mut count,
            60_000,
            0,
            &[],
            scene,
            0,
            None,
            None,
            0,
            &mut (&mut ngi.heap, &mut ngi.terrain_view.stack),
            agent_id,
            |ctx, scene| {
                let table = ctx.0.word(scene, 0x57d3);
                assert_eq!(table, BUILDING_TABLE);
                assert_eq!(ctx.0.word(table + 0x2c, 0x57d3), IMAGE + 0x33ae0);
                building_kind()
            },
            |ctx, scene, id| {
                let table = ctx.0.word(scene, 0x599f);
                assert_eq!(table, BUILDING_TABLE);
                assert_eq!(ctx.0.word(table + 0x28, 0x599f), IMAGE + 0x33550);
                set_identity_33550(
                    ctx.0,
                    ctx.1,
                    scene,
                    id,
                    |heap, _, agent, _, method, value| {
                        assert_eq!((agent, method), (AGENT, IMAGE + 0x17d70));
                        SceneStateWord::set_scene_17d70(
                            heap.blocks.get_mut(&agent).unwrap(),
                            agent,
                            value,
                        )
                        .unwrap()
                    },
                )
            },
            |ctx, scene, iid, out| {
                let table = ctx.0.word(scene, 0x33ab0);
                assert_eq!(table, BUILDING_TABLE);
                assert_eq!(ctx.0.word(table, 0x33ab0), IMAGE + 0x33ab0);
                query_33ab0(ctx.0, scene, iid, out, |_, _, _, _, _| {
                    panic!("unexpected query")
                })
            },
            |_, _, _, _| panic!("unexpected property"),
            |_, _| panic!("unexpected read"),
            |_, _, _, _| panic!("unexpected format"),
            |_, _, _| panic!("unexpected error"),
            |_, _, _, _, _, _| panic!("unexpected deletion"),
        );
        assert_eq!(result, 1);
        assert_eq!(count, initial_count + 1);
        ngi.heap.set_word(queue + 4, count, 0x5a19);
        assert_eq!(
            agent_id(&mut (&mut ngi.heap, &mut ngi.terrain_view.stack), scene),
            0x1300_0000
        );
        assert_eq!(ngi.groups_1554a8[0], scene);
        assert_eq!(ngi.classes_3a758[3 * 3001], 1);
        assert_eq!(ngi.classes_3a758[3 * 3001 + 1], scene);
        assert_eq!(ngi.heap.word(queue + 4, 0x5a19), count);
        (
            scene,
            AGENT,
            agent_id(&mut (&mut ngi.heap, &mut ngi.terrain_view.stack), scene),
            queue,
        )
    }
}
