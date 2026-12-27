use super::mesh_children::ANIMESH;
use super::*;
use crate::ffi::dx7_tests::started_textures;

const BUILDING: u32 = 0x3300_0000;
const SCENE: u32 = 0x3301_0000;
const PROVIDER: u32 = 0x3302_0000;
const FRAME_WORDS: u32 = 0x3303_0000;
const MESH: u32 = 0x3304_0000;

struct TestSceneCalls<'a> {
    inner: SceneCalls<'a>,
    runtime: mesh_children::Runtime,
}

impl SceneChildrenHost for TestSceneCalls<'_> {
    type Error = WorldRayError;

    fn dispatch(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        call: SceneChildrenDispatch<'_>,
    ) -> Result<u32, Self::Error> {
        if let SceneChildrenDispatch::Forward { query } = call {
            let table = heap.word(query.scene, 0x33065);
            if table != ANIMESH_SCENE {
                return Err(dispatch(0x33065, query.scene, table));
            }
            return scene_children_17e00(heap, stack, query, self).map_err(|error| match error {
                SceneChildrenError::Host(error) => error,
                SceneChildrenError::InvalidRead { rva, address } => {
                    WorldRayError::Read { rva, address }
                }
            });
        }
        if let SceneChildrenDispatch::Search {
            receiver,
            query,
            output_slot,
        } = call
        {
            let table = heap.word(receiver, 0x55345);
            if table != BUILDING_RAY && table != ANIMESH_RAY {
                return self.inner.dispatch(
                    heap,
                    stack,
                    SceneChildrenDispatch::Search {
                        receiver,
                        query,
                        output_slot,
                    },
                );
            }
            let dx7 = &mut *self.inner.dx7;
            let runtime = &mut self.runtime;
            return mesh_children::with_packet(heap, query, |heap, point| {
                if table == BUILDING_RAY {
                    children_33080(
                        heap,
                        receiver,
                        point,
                        output_slot,
                        |heap, mesh, slot| {
                            let method = if heap.mapped(slot) {
                                heap.word(slot, 0x33094)
                            } else if slot == ANIMESH_RAY + 0x20 {
                                0x1001_42d0
                            } else {
                                return Err(dispatch(0x33094, mesh, slot - 0x20));
                            };
                            if method != 0x1001_42d0 {
                                return Err(dispatch(0x33094, mesh, slot - 0x20));
                            }
                            Ok(method)
                        },
                        |heap, mesh, _, point, output| {
                            mesh_children::search(heap, stack, dx7, runtime, mesh, point, output)
                        },
                    )
                } else {
                    let slot = table + 0x20;
                    let method = if heap.mapped(slot) {
                        heap.word(slot, 0x17e65)
                    } else {
                        0x1001_42d0
                    };
                    if method != 0x1001_42d0 {
                        return Err(dispatch(0x17e65, receiver, table));
                    }
                    mesh_children::search(heap, stack, dx7, runtime, receiver, point, output_slot)
                }
            });
        }
        self.inner.dispatch(heap, stack, call)
    }
}

fn fixture() -> Heap {
    let mut heap = Heap::default();
    for (base, words) in [
        (BUILDING, 0x34 / 4),
        (SCENE, 0x1fc / 4),
        (PROVIDER - 4, 0x2e0 / 4),
        (FRAME_WORDS, 8),
    ] {
        heap.blocks.insert(base, vec![0; words]);
    }
    for (address, value) in [
        (BUILDING, BUILDING_TABLE),
        (BUILDING + 8, SCENE_TABLE),
        (BUILDING + 0x10, BUILDING_RAY),
        (BUILDING + 0x2c, PROVIDER),
        (BUILDING + 0x30, SCENE),
        (SCENE, ANIMESH_SCENE),
        (SCENE + 0x1f8, PROVIDER),
        (PROVIDER, ANIMESH_RAY),
    ] {
        heap.set_word(address, value, 0);
    }
    heap
}

#[test]
fn building_query_and_child_forward_reach_the_mesh_slot() {
    let mut heap = fixture();
    let before = heap.clone();
    let mut output = 0xdead_beef;
    assert_eq!(query_scene(&mut heap, BUILDING, 0x18, &mut output), Ok(1));
    assert_eq!(output, BUILDING + 0x10);
    assert_eq!(heap, before);

    let (mut dx7, _) = started_textures();
    let mut errno = 17;
    let mut calls = SceneCalls {
        dx7: &mut dx7,
        errno: &mut errno,
    };
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x8000_0000);
    let initial_stack = stack;
    let query = SceneChildrenQuery {
        scene: BUILDING,
        endpoints: [FRAME_WORDS, FRAME_WORDS],
        radius: 0,
        output_slot: FRAME_WORDS + 0x1c,
    };
    // The native search slot remains a separate production boundary.
    assert_eq!(
        building_children_33050(&mut heap, &mut stack, query, &mut calls),
        Err(SceneChildrenError::Host(dispatch(
            0x17e65,
            PROVIDER,
            ANIMESH_RAY
        )))
    );
    assert_eq!(heap, before);
    assert_eq!(stack, initial_stack);
    assert_eq!(*calls.errno, 17);

    // The live scene delegates QI18 to its owning Terrain building.
    heap.set_word(SCENE + 4, BUILDING, 0);
    let with_owner = heap.clone();
    assert_eq!(
        building_children_33050(&mut heap, &mut stack, query, &mut calls),
        Err(SceneChildrenError::Host(WorldRayError::AniMeshDispatch {
            rva: 0x142d0,
            receiver: PROVIDER,
            table: ANIMESH_RAY,
        }))
    );
    assert_eq!(heap, with_owner);

    // A mapped but unknown virtual slot stays a Terrain dispatch error.
    heap.blocks.insert(ANIMESH_RAY + 0x20, vec![0xdead_beef]);
    let with_unknown_slot = heap.clone();
    assert_eq!(
        building_children_33050(&mut heap, &mut stack, query, &mut calls),
        Err(SceneChildrenError::Host(dispatch(
            0x33094,
            PROVIDER,
            ANIMESH_RAY
        )))
    );
    assert_eq!(heap, with_unknown_slot);
    heap.blocks.remove(&(ANIMESH_RAY + 0x20));

    // A null IID18 takes the original scene's +0x18 fallback slot.
    heap.set_word(SCENE + 4, 0, 0);
    heap.set_word(SCENE + 0x1f8, 0, 0);
    heap.set_word(SCENE + 0x10, 0x4000_0000, 0);
    heap.set_word(SCENE + 0x14, 0x8000_0001, 0);
    assert_eq!(
        building_children_33050(&mut heap, &mut stack, query, &mut calls),
        Ok(0x8000_0001)
    );
    assert_eq!(heap.word(query.output_slot, 0), 0x4000_0000);
    assert_eq!(stack, initial_stack);
    assert_eq!(errno, 17);
}

#[test]
fn building_sphere_uses_the_live_mesh_and_only_reads_twelve_root_words() {
    let mut heap = fixture();
    heap.blocks.insert(MESH, vec![0; 0x190 / 4]);
    heap.set_word(BUILDING + 0x2c, MESH, 0);
    heap.set_word(MESH, ANIMESH_RAY, 0);
    let sphere = [0x3f80_0000, 0x4000_0000, 0x4040_0000, 0x4080_0000];
    for (i, word) in sphere.into_iter().enumerate() {
        heap.set_word(MESH + 0x110 + 4 * i as u32, word, 0);
    }
    let mut root = [0; 16];
    for i in [0, 5, 10] {
        root[i] = 0x3f80_0000;
    }
    for (i, word) in root[..12].iter().copied().enumerate() {
        heap.set_word(MESH + 0x160 + 4 * i as u32, word, 0);
    }
    let original = heap.clone();
    let (mut dx7, _) = started_textures();
    let mut calls = ChildrenCalls { dx7: &mut dx7 };
    let mut errno = 19;
    for mode in [0, 1, 2, u32::MAX] {
        let mut stack = X87Stack::EMPTY;
        stack.fld_m32(0x8000_0000);
        let mut expected_stack = stack;
        let mut expected = [0xdead_beef; 4];
        let eax = mesh_sphere_14580(&sphere, &root, mode, &mut expected, &mut expected_stack);
        let mut actual = [0xdead_beef; 4];
        assert_eq!(
            calls.sphere(
                &mut heap,
                &mut stack,
                &mut errno,
                BUILDING + 0x10,
                mode,
                &mut actual
            ),
            Ok(eax)
        );
        assert_eq!(actual, expected);
        assert_eq!(stack, expected_stack);
        assert_eq!(heap, original);
        assert_eq!(errno, 19);
    }
}

#[test]
fn building_sphere_rejects_a_mapped_unknown_slot_without_changing_state() {
    let mut heap = fixture();
    heap.blocks.insert(MESH, vec![ANIMESH_RAY]);
    heap.blocks.insert(ANIMESH_RAY + 0x24, vec![0xdead_beef]);
    heap.set_word(BUILDING + 0x2c, MESH, 0);
    let before = heap.clone();
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x8000_0000);
    let initial_stack = stack;
    let mut output = [0xaabb_ccdd; 4];
    assert_eq!(
        building_sphere(&mut heap, &mut stack, BUILDING + 0x10, 2, &mut output),
        Err(dispatch(0x330b4, MESH, ANIMESH_RAY))
    );
    assert_eq!(heap, before);
    assert_eq!(stack, initial_stack);
    assert_eq!(output, [0xaabb_ccdd; 4]);
}

#[test]
fn raw_mesh_owner_shares_the_array_across_building_and_scene_calls() {
    const CHILD_A: u32 = 0x3305_0000;
    const CHILD_B: u32 = 0x3306_0000;
    const PROVIDERS: u32 = 0x3307_0000;
    const SCENES: u32 = 0x3308_0000;
    let mut heap = fixture();
    for (base, words) in [
        (CHILD_A, 0x190 / 4),
        (CHILD_B, 0x190 / 4),
        (PROVIDERS, 3),
        (SCENES, 3),
    ] {
        heap.blocks.insert(base, vec![0; words]);
    }
    for (address, value) in [
        (SCENE + 4, BUILDING),
        (PROVIDER + 0x2c0, SCENES),
        (PROVIDER + 0x2d0, PROVIDERS),
        (PROVIDER + 0x2d4, 3),
        (PROVIDERS, CHILD_A),
        (PROVIDERS + 8, CHILD_B),
        (SCENES, 0x1234),
        (SCENES + 4, 0xaaaa),
        (SCENES + 8, 0x5678),
        (CHILD_A, ANIMESH_RAY),
        (CHILD_B, ANIMESH_RAY),
        (CHILD_A + 0x11c, 0x3f80_0000),
        (CHILD_B + 0x110, 0x4120_0000),
        (CHILD_B + 0x11c, 0x3f80_0000),
    ] {
        heap.set_word(address, value, 0);
    }
    for child in [CHILD_A, CHILD_B] {
        for index in [0, 5, 10] {
            heap.set_word(child + 0x160 + index * 4, 0x3f80_0000, 0);
        }
    }
    let (mut dx7, _) = started_textures();
    let mut errno = 17;
    let mut calls = TestSceneCalls {
        inner: SceneCalls {
            dx7: &mut dx7,
            errno: &mut errno,
        },
        runtime: mesh_children::Runtime::default(),
    };
    let mut stack = X87Stack::EMPTY;
    let query = SceneChildrenQuery {
        scene: BUILDING,
        endpoints: [FRAME_WORDS, FRAME_WORDS],
        radius: 0,
        output_slot: FRAME_WORDS + 0x1c,
    };
    assert_eq!(
        building_children_33050(&mut heap, &mut stack, query, &mut calls),
        Ok(1)
    );
    let first = heap.word(query.output_slot, 0);
    assert_eq!(heap.word(first, 0), 0x1234);
    assert_eq!(heap.word(ANIMESH + 0x27184, 0), 2);
    assert_eq!(heap.word(ANIMESH + 0x27180, 0), 1);

    // The direct scene interface and the building use the same module array.
    heap.set_word(SCENE + 4, 0, 0);
    heap.set_word(CHILD_B + 0x110, 0, 0);
    let direct = SceneChildrenQuery {
        scene: SCENE,
        ..query
    };
    assert_eq!(
        scene_children_17e00(&mut heap, &mut stack, direct, &mut calls),
        Ok(2)
    );
    let second = heap.word(direct.output_slot, 0);
    assert_ne!(first, second);
    assert!(!heap.mapped(first));
    assert_eq!(
        (heap.word(second, 0), heap.word(second + 4, 0)),
        (0x1234, 0x5678)
    );
    assert_eq!(heap.word(ANIMESH + 0x27184, 0), 3);
    assert_eq!(heap.word(ANIMESH + 0x27180, 0), 2);
    let mut expected_stack = X87Stack::EMPTY;
    expected_stack.status = 0x100;
    assert_eq!(stack, expected_stack);
    assert_eq!(*calls.inner.errno, 17);

    let descriptor = ANIMESH + 0x27178;
    let flags = heap.word(ANIMESH + 0x27078, 0);
    heap.set_word(descriptor, 0xfeed_face, 0);
    let before_cleanup = [
        heap.word(descriptor, 0),
        heap.word(descriptor + 4, 0),
        heap.word(descriptor + 8, 0),
        heap.word(descriptor + 12, 0),
    ];
    calls.runtime.run_callbacks(&mut heap, calls.inner.dx7);
    assert!(!heap.mapped(second));
    assert_eq!(
        [
            heap.word(descriptor, 0),
            heap.word(descriptor + 4, 0),
            heap.word(descriptor + 8, 0),
            heap.word(descriptor + 12, 0)
        ],
        [
            ANIMESH + 0x2061c,
            before_cleanup[1],
            before_cleanup[2],
            before_cleanup[3]
        ]
    );
    assert_eq!(before_cleanup[0], 0xfeed_face);
    assert_eq!(heap.word(ANIMESH + 0x27078, 0), flags);
    assert_eq!(calls.inner.dx7.release_log.last(), Some(&[2, second, 0, 0]));
    let releases = calls.inner.dx7.release_log.len();
    calls.runtime.run_callbacks(&mut heap, calls.inner.dx7);
    assert_eq!(calls.inner.dx7.release_log.len(), releases);
    calls.runtime.unload(&mut heap);
    assert!(!heap.mapped(ANIMESH + 0x27078));
    assert!(!heap.mapped(ANIMESH + 0x27178));
}

#[test]
fn mesh_packet_is_removed_on_error_and_unwind() {
    let mut heap = fixture();
    let before = heap.clone();
    let result: Result<(), u32> = mesh_children::with_packet(&mut heap, &[1; 7], |heap, point| {
        assert_eq!(heap.word(point, 0), 1);
        Err(42)
    });
    assert_eq!(result, Err(42));
    assert_eq!(heap, before);
    let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        mesh_children::with_packet(&mut heap, &[2; 7], |_, _| panic!("packet test"));
    }));
    assert!(panic.is_err());
    assert_eq!(heap, before);
}

#[test]
fn failed_registration_keeps_guard_without_a_callback() {
    let mut heap = fixture();
    let (mut dx7, _) = started_textures();
    let mut runtime = mesh_children::Runtime::default();
    runtime.fail_registration = true;
    let mut stack = X87Stack::EMPTY;
    for _ in 0..2 {
        assert_eq!(
            mesh_children::with_packet(&mut heap, &[0; 7], |heap, point| {
                mesh_children::search(
                    heap,
                    &mut stack,
                    &mut dx7,
                    &mut runtime,
                    PROVIDER,
                    point,
                    FRAME_WORDS + 0x1c,
                )
            }),
            Ok(0)
        );
        runtime.fail_registration = false;
    }
    assert_eq!(heap.byte(ANIMESH + 0x27078, 0) & 1, 1);
    heap.set_word(ANIMESH + 0x27178, 0xdead_beef, 0);
    runtime.run_callbacks(&mut heap, &mut dx7);
    assert_eq!(heap.word(ANIMESH + 0x27178, 0), 0xdead_beef);
    runtime.unload(&mut heap);
}

#[test]
fn landscape_sphere_returns_the_radius_word() {
    let mut output = [u32::MAX; 4];
    assert_eq!(landscape_sphere(&mut output), 0x461c_4000);
    assert_eq!(output, [0, 0, 0, 0x461c_4000]);
}
