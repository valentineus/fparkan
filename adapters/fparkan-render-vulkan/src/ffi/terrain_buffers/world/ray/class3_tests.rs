use super::*;
use crate::ffi::dx7_tests::started_textures;

const BUILDING: u32 = 0x3300_0000;
const SCENE: u32 = 0x3301_0000;
const PROVIDER: u32 = 0x3302_0000;
const FRAME_WORDS: u32 = 0x3303_0000;
const MESH: u32 = 0x3304_0000;

fn fixture() -> Heap {
    let mut heap = Heap::default();
    for (base, words) in [
        (BUILDING, 0x34 / 4),
        (SCENE, 0x1fc / 4),
        (PROVIDER, 1),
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
    // The mesh's search slot is a separate, still unconnected dependency.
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
            table: ANIMESH_RAY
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
