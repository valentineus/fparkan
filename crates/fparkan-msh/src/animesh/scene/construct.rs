//! The transform fields initialized by the AniMesh scene constructors.

use super::SceneTransform;
use fparkan_x87::X87Stack;

/// AniMesh.dll RVA 0x173d0, projected onto the existing scene transform.
/// The child allocation is delivered at the native call site. The caller owns
/// its backing and the remaining scene fields.
pub fn initialize_scene_base_173d0(
    scene: &mut SceneTransform,
    stack: &mut X87Stack,
    allocate_children: impl FnOnce(u32),
) {
    allocate_children(0x28);
    scene.parent = None;
    scene.joint = -1;

    // The base constructor stores each identity element four times through
    // x87. These four matrices precede the three transform matrices.
    for row in 0..4 {
        for column in 0..4 {
            stack.fld_m32(if row == column { 0x3f80_0000 } else { 0 });
            let _ = stack.fst_m32();
            let _ = stack.fst_m32();
            let _ = stack.fst_m32();
            let _ = stack.fstp_m32();
        }
    }
}

/// AniMesh.dll RVA 0x1000, projected onto the transform owned by the scene.
/// The provider at +0x12c is untouched by both constructors.
pub fn initialize_scene_transform_1000(
    scene: &mut SceneTransform,
    stack: &mut X87Stack,
    allocate_children: impl FnOnce(u32),
) {
    initialize_scene_base_173d0(scene, stack, allocate_children);
    const IDENTITY: [u32; 16] = [
        0x3f80_0000,
        0,
        0,
        0,
        0,
        0x3f80_0000,
        0,
        0,
        0,
        0,
        0x3f80_0000,
        0,
        0,
        0,
        0,
        0x3f80_0000,
    ];
    scene.local = IDENTITY;
    scene.relative = IDENTITY;
    scene.world = IDENTITY;
    scene.local_ready = 1;
    scene.relative_ready = 1;
    scene.world_ready = 1;
}

#[cfg(test)]
mod tests;
