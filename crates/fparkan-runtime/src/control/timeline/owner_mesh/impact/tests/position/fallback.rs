//! Control +0x28d2f reads the matrix written by the object's +0x20 slot.
//! The loaded Agent's slot is AniMesh +0x2470. Its IID 0x20 succeeds, so the
//! getter is checked independently on this scene.

use super::whole::WholeEvents;
use super::*;
use fparkan_msh::animesh_scene::{scene_matrix_2470, SceneMatrixSlot, SceneTransform};

fn world_translation_2470(
    scene: &mut SceneTransform,
    selector: u32,
    stack: &mut X87Stack,
    mxcsr: &mut u32,
) -> Result<[u32; 3], MshError> {
    assert_eq!(selector, 2);
    let mut output = None;
    scene_matrix_2470(
        scene,
        selector,
        &mut output,
        mxcsr,
        stack,
        |_, _, _, _, _| {
            Err(MshError::InvalidGeometry(
                "AniMesh.dll RVA 0x2470: loaded scene requires its parent".into(),
            ))
        },
    )?;
    let slot = output.ok_or_else(|| {
        MshError::InvalidGeometry("AniMesh.dll RVA 0x2470: no matrix output".into())
    })?;
    assert_eq!(slot, SceneMatrixSlot::World);
    let matrix = scene.matrix(slot);
    assert!(std::ptr::eq(matrix, &scene.world));
    Ok([matrix[3], matrix[7], matrix[11]])
}

#[test]
#[ignore = "requires AutoDemo and the recorded first-owner scene and attachment replays"]
fn agent_world_slot_reads_the_loaded_scene_translation() {
    use crate::control::timeline::owner_mesh::startup::replay::load_first_owner;
    use fparkan_world::{handle_by_original_id, OriginalObjectId};

    let (child, _) = RecordedCameraChild::from_pose_replay();
    // This is the replay's SceneTransform. The OwnerMesh retains the published
    // root matrix, which is checked against the replay before the getter call.
    let mut events = WholeEvents::from_replay(child);
    let mut engine = load_first_owner();
    let handle = handle_by_original_id(&engine.world, OriginalObjectId(0)).unwrap();
    let owner = &mut engine
        .loaded
        .as_mut()
        .unwrap()
        .control_meshes
        .get_mut(&handle)
        .unwrap()
        .as_mut()
        .unwrap()
        .mesh;
    let root = *owner.pose.view().root_world;
    assert_eq!(events.scene.world, root);
    assert_eq!(events.scene.world_ready, 1);

    let before = events.scene.clone();
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let translation = world_translation_2470(&mut events.scene, 2, &mut stack, &mut mxcsr).unwrap();
    assert_eq!(translation, [root[3], root[7], root[11]]);
    assert_eq!(events.scene, before);
    assert_eq!(stack, X87Stack::EMPTY);
    assert_eq!(mxcsr, 0x1f80);

    // The native caller reads the out pointer at +0x28d32. On the cached
    // +0x2470 path EAX holds the out-argument address with AL=world_ready.
    // Control's +0x28d3c..+0x28d57 x87 copies are covered by its oracle.
}
