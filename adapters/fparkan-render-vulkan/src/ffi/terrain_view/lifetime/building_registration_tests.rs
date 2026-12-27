//! World3D registration through the building's Terrain and AniMesh slots.

use fparkan_msh::animesh_scene::SceneStateWord;
use fparkan_terrain::building_identity::{identity_33540, set_identity_33550};
use fparkan_terrain::building_kind;
use fparkan_terrain::building_query::{query_33ab0, BUILDING_TABLE, SCENE_TABLE};
use fparkan_world::registry::registration::register_object_55f0;
use fparkan_world::registry::{FLAGS_WORD, GROUP_WORDS, LIMIT_WORD};
use fparkan_x87::ngi32::driver::Heap;
use fparkan_x87::X87Stack;

const BUILDING: u32 = 0x1000;
const MESH: u32 = 0x2000;
const MESH_TABLE: u32 = 0x3000;
const ID_WORD: usize = (0x158388 - 0x1554a8) / 4;
const INTERFACE_WORD: usize = (0x15e148 - 0x1554a8) / 4;
const NAME1_WORD: usize = (0x161bec - 0x1554a8) / 4;
const NAME2_WORD: usize = (0x1bf7ec - 0x1554a8) / 4;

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
        heap.blocks.insert(MESH, vec![0; 0x130 / 4]);
        heap.blocks.insert(MESH_TABLE, vec![0; 0x2c / 4]);
        // The building constructor installs these tables at +0 and +8.
        heap.set_word(BUILDING, BUILDING_TABLE, 0);
        heap.set_word(BUILDING + 8, SCENE_TABLE, 0);
        heap.set_word(BUILDING + 0x30, MESH, 0);
        heap.set_word(BUILDING_TABLE, 0x1003_3ab0, 0);
        heap.set_word(BUILDING_TABLE + 0x24, 0x1003_3540, 0);
        heap.set_word(BUILDING_TABLE + 0x28, 0x1003_3550, 0);
        heap.set_word(BUILDING_TABLE + 0x2c, 0x1003_3ae0, 0);
        heap.set_word(SCENE_TABLE, 0x1003_39f0, 0);
        heap.set_word(MESH_TABLE + 0x24, 0x1001_7d60, 0);
        heap.set_word(MESH_TABLE + 0x28, 0x1001_7d70, 0);
        heap.set_word(MESH, MESH_TABLE, 0);
        heap.set_word(MESH + 0x120, id, 0);
        heap.set_word(MESH + 0x124, 0xa5a5_a5a5, 0);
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
                assert_eq!((mesh, table, method), (MESH, MESH_TABLE, 0x1001_7d60));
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
                assert_eq!((mesh, table, method), (MESH, MESH_TABLE, 0x1001_7d70));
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
        expected_heap.set_word(MESH + 0x120, id, 0);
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
