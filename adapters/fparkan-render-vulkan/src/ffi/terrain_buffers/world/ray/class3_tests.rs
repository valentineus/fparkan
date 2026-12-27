use super::*;
use crate::ffi::dx7_tests::started_textures;

const BUILDING: u32 = 0x3300_0000;
const SCENE: u32 = 0x3301_0000;
const PROVIDER: u32 = 0x3302_0000;
const FRAME_WORDS: u32 = 0x3303_0000;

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
        Err(SceneChildrenError::Host(dispatch(
            0x17e65,
            BUILDING + 0x10,
            BUILDING_RAY
        )))
    );
    assert_eq!(heap, with_owner);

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
