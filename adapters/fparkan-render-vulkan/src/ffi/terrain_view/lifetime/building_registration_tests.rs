//! World3D registration through the building's Terrain and AniMesh slots.

use fparkan_msh::animesh_scene::query::query_secondary_12d0;
use fparkan_msh::animesh_scene::SceneStateWord;
use fparkan_terrain::building_identity::{identity_33540, set_identity_33550};
use fparkan_terrain::building_kind;
use fparkan_terrain::building_query::{query_33ab0, BUILDING_TABLE, SCENE_TABLE};
use fparkan_world::registry::registration::register_object_55f0;
use fparkan_world::registry::{FLAGS_WORD, GROUP_WORDS, LIMIT_WORD};
use fparkan_x87::behavior::identity::{identity_8720, OWNER_TABLE};
use fparkan_x87::ngi32::driver::Heap;
use fparkan_x87::X87Stack;

const BUILDING: u32 = 0x1000;
const MESH_TABLE: u32 = 0x1002_01d4;
const ID_WORD: usize = (0x158388 - 0x1554a8) / 4;
const INTERFACE_WORD: usize = (0x15e148 - 0x1554a8) / 4;
const NAME1_WORD: usize = (0x161bec - 0x1554a8) / 4;
const NAME2_WORD: usize = (0x1bf7ec - 0x1554a8) / 4;

const AGENT: u32 = 0x4000;
const OUTER: u32 = 0x6000;
const OUTER_TABLE: u32 = 0x6100;
const BEHAVIOR: u32 = 0x7000;

fn attach_removal_interfaces(heap: &mut Heap, behavior: u32) {
    heap.blocks.insert(AGENT, vec![0; 0x7bc / 4]);
    heap.blocks.insert(OUTER, vec![0; 1]);
    heap.blocks.insert(OUTER_TABLE, vec![0x1234_5678]);
    heap.blocks.insert(BEHAVIOR, vec![0; 0xb00 / 4]);
    heap.blocks.insert(0x1002_01cc, vec![0x1000_12d0]);
    heap.blocks.insert(OWNER_TABLE, vec![0; 0x34 / 4]);
    // LoadAgent +16a00 returns its owner +0x130 to Terrain.
    heap.set_word(BUILDING + 0x34, AGENT + 0x130, 0);
    heap.set_word(AGENT + 0x130, 0x1002_01cc, 0);
    heap.set_word(OUTER, OUTER_TABLE, 0);
    // AniMesh +2ff0 copies the Behavior QI 0x10 result from +17c to +1d8.
    heap.set_word(AGENT + 0x17c, behavior, 0);
    heap.set_word(AGENT + 0x1d8, heap.word(AGENT + 0x17c, 0), 0);
    heap.set_word(BEHAVIOR, OWNER_TABLE, 0);
    heap.set_word(OWNER_TABLE + 0x2c, 0x1000_8580, 0);
    heap.set_word(OWNER_TABLE + 0x30, 0x1000_8720, 0);
}

#[test]
fn loaded_building_query_10_reaches_the_behavior_owner() {
    let mut fixture = Fixture::new(0x1300_0003);
    fixture.heap.set_word(BEHAVIOR + 0xaf8, 0x8765_4321, 0);
    let before = fixture.heap.clone();
    let mut out = 0x5555_aaaa;
    let eax = query_loaded_building_10(&mut fixture.heap, &mut out, |_, _, _| {
        panic!("unexpected outer query")
    });
    assert_eq!((eax, out), (1, BEHAVIOR));
    let table = fixture.heap.word(out, 0x1fac6);
    assert_eq!(table, OWNER_TABLE);
    assert_eq!(fixture.heap.word(table + 0x30, 0x1fac8), 0x1000_8720);
    assert_eq!(identity_8720(&fixture.heap, out), 0x8765_4321);
    let update_table = fixture.heap.word(out, 0x1fad2);
    assert_eq!(fixture.heap.word(update_table + 0x2c, 0x1fad4), 0x1000_8580);
    assert_eq!(fixture.heap, before);

    fixture.heap.set_word(AGENT + 0x1d8, 0, 0);
    assert_eq!(
        query_loaded_building_10(&mut fixture.heap, &mut out, |_, _, _| {
            panic!("unexpected outer query")
        }),
        0
    );
    assert_eq!(out, 0);

    fixture.heap.set_word(BUILDING + 0x14, OUTER, 0);
    let eax = query_loaded_building_10(&mut fixture.heap, &mut out, |receiver, iid, out| {
        assert_eq!((receiver, iid, *out), (OUTER, 0x10, 0));
        *out = BEHAVIOR;
        0x8000_0001
    });
    assert_eq!((eax, out), (0x8000_0001, BEHAVIOR));
}

// Terrain +33ab0/+339f0 dispatches to the loaded AniMesh secondary +12d0.
// The building's outer query remains a callback, as in the original.
fn query_loaded_building_10(
    heap: &mut Heap,
    out: &mut u32,
    mut outer_query: impl FnMut(u32, u32, &mut u32) -> u32,
) -> u32 {
    query_33ab0(
        heap,
        BUILDING,
        0x10,
        out,
        |heap, receiver, method, iid, out| {
            if receiver == OUTER {
                assert_eq!(method, 0x1234_5678);
                return outer_query(receiver, iid, out);
            }
            assert_eq!((receiver, method, iid), (AGENT + 0x130, 0x1000_12d0, 0x10));
            query_secondary_12d0(iid, out, |offset| {
                Ok::<_, ()>(heap.word(receiver + offset, 0x12e5))
            })
            .unwrap()
        },
    )
}

struct Fixture {
    heap: Heap,
    stack: X87Stack,
    calls: Vec<u32>,
}

impl Fixture {
    fn new(id: u32) -> Self {
        let mut heap = Heap::default();
        heap.blocks.insert(BUILDING, vec![0; 0x40 / 4]);
        heap.blocks.insert(BUILDING_TABLE, vec![0; 0x30 / 4]);
        heap.blocks.insert(SCENE_TABLE, vec![0; 1]);
        heap.blocks.insert(MESH_TABLE, vec![0; 0x2c / 4]);
        attach_removal_interfaces(&mut heap, BEHAVIOR);
        // The building constructor installs these tables at +0 and +8.
        heap.set_word(BUILDING, BUILDING_TABLE, 0);
        heap.set_word(BUILDING + 8, SCENE_TABLE, 0);
        heap.set_word(BUILDING + 0x30, AGENT, 0);
        heap.set_word(BUILDING_TABLE, 0x1003_3ab0, 0);
        heap.set_word(BUILDING_TABLE + 0x24, 0x1003_3540, 0);
        heap.set_word(BUILDING_TABLE + 0x28, 0x1003_3550, 0);
        heap.set_word(BUILDING_TABLE + 0x2c, 0x1003_3ae0, 0);
        heap.set_word(SCENE_TABLE, 0x1003_39f0, 0);
        heap.set_word(MESH_TABLE + 0x24, 0x1001_7d60, 0);
        heap.set_word(MESH_TABLE + 0x28, 0x1001_7d70, 0);
        heap.set_word(AGENT, MESH_TABLE, 0);
        heap.set_word(AGENT + 0x120, id, 0);
        heap.set_word(AGENT + 0x124, 0xa5a5_a5a5, 0);
        let mut stack = X87Stack::EMPTY;
        stack.fld_m32(0x3fc0_0000);
        Self {
            heap,
            stack,
            calls: Vec::new(),
        }
    }

    fn slot(&self, scene: u32, offset: u32) -> u32 {
        assert_eq!(scene, BUILDING);
        let table = self.heap.word(scene, 0x55f0);
        assert_eq!(table, BUILDING_TABLE);
        self.heap.word(table + offset, 0x55f0)
    }

    fn id(&mut self, scene: u32) -> u32 {
        assert_eq!(self.slot(scene, 0x24), 0x1003_3540);
        self.calls.push(0x24);
        identity_33540(
            &mut self.heap,
            &mut self.stack,
            scene,
            0,
            |heap, _, mesh, table, method, _| {
                assert_eq!((mesh, table, method), (AGENT, MESH_TABLE, 0x1001_7d60));
                SceneStateWord::from_scene_17d60(&heap.blocks[&mesh]).unwrap()
            },
        )
    }

    fn set_id(&mut self, scene: u32, id: u32) -> u32 {
        assert_eq!(self.slot(scene, 0x28), 0x1003_3550);
        self.calls.push(0x28);
        set_identity_33550(
            &mut self.heap,
            &mut self.stack,
            scene,
            id,
            |heap, _, mesh, table, method, id| {
                assert_eq!((mesh, table, method), (AGENT, MESH_TABLE, 0x1001_7d70));
                let eax =
                    SceneStateWord::set_scene_17d70(heap.blocks.get_mut(&mesh).unwrap(), mesh, id)
                        .unwrap();
                assert_eq!(eax, mesh);
                eax
            },
        )
    }
}

#[test]
fn world_registration_sets_the_live_building_mesh_word() {
    for (initial, index) in [(0, 0usize), (0x4400_0003, 3)] {
        let mut fixture = Fixture::new(initial);
        let original_stack = fixture.stack;
        let mut groups = vec![0; 8 * GROUP_WORDS];
        let mut classes = vec![0; 18 * 3001];
        groups[FLAGS_WORD + index] = 0x80;
        groups[NAME1_WORD + index * 32] = 0xa5a5_a5a5;
        groups[NAME2_WORD + index * 32] = 0x5a5a_5a5a;
        let mut expected_groups = groups.clone();
        let mut expected_classes = classes.clone();
        let id = 0x1300_0000 | index as u32;
        expected_groups[index] = BUILDING;
        expected_groups[ID_WORD + index] = id;
        expected_groups[FLAGS_WORD + index] = 0x81;
        expected_groups[LIMIT_WORD] = index as u32 + 1;
        expected_groups[NAME1_WORD + index * 32] &= !0xff;
        expected_groups[NAME2_WORD + index * 32] &= !0xff;
        expected_groups[INTERFACE_WORD + index] = BUILDING + 0x10;
        expected_classes[3 * 3001] = 1;
        expected_classes[3 * 3001 + 1] = BUILDING;
        let mut expected_heap = fixture.heap.clone();
        expected_heap.set_word(AGENT + 0x120, id, 0);
        let mut count = 0;

        let result = register_object_55f0(
            &mut groups,
            &mut classes,
            &mut count,
            30_001,
            0,
            &[],
            BUILDING,
            0,
            None,
            None,
            1,
            &mut fixture,
            |fixture, scene| fixture.id(scene),
            |fixture, scene| {
                assert_eq!(fixture.slot(scene, 0x2c), 0x1003_3ae0);
                fixture.calls.push(0x2c);
                building_kind()
            },
            |fixture, scene, id| fixture.set_id(scene, id),
            |fixture, scene, iid, out| {
                assert_eq!((scene, iid, *out), (BUILDING, 0x18, BUILDING));
                fixture.calls.push(0);
                query_33ab0(&mut fixture.heap, scene, iid, out, |_, _, _, _, _| {
                    panic!("unexpected external building query")
                })
            },
            |_, _, _, _| panic!("unexpected property"),
            |_, _| panic!("unexpected word read"),
            |_, _, _, _| panic!("unexpected format"),
            |_, _, _| panic!("unexpected error"),
            |_, _, _, _, _, _| panic!("unexpected deletion"),
        );
        assert_eq!((result, count), (1, 1));
        assert_eq!(
            fixture.calls,
            if initial == 0 {
                vec![0x24, 0x2c, 0x28, 0]
            } else {
                vec![0x24, 0x24, 0x2c, 0x28, 0]
            }
        );
        assert_eq!(fixture.heap, expected_heap);
        assert_eq!(fixture.stack, original_stack);
        assert_eq!(groups, expected_groups);
        assert_eq!(classes, expected_classes);
    }
}
