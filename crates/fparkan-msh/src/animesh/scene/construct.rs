//! The transform fields initialized by the AniMesh scene constructors.

use super::SceneTransform;
use crate::animesh::agent::loader::AgentLoadImage;
use fparkan_x87::X87Stack;

// The four FST/FSTP stores follow each FLD in this order.
fn scene_matrices_173d0(stack: &mut X87Stack, mut write: impl FnMut(u32, u32)) {
    for row in 0..4 {
        for column in 0..4 {
            stack.fld_m32(if row == column { 0x3f80_0000 } else { 0 });
            let offset = (row * 4 + column) * 4;
            write(0x9c + offset, stack.fst_m32());
            write(0xdc + offset, stack.fst_m32());
            write(0x1c + offset, stack.fst_m32());
            write(0x5c + offset, stack.fstp_m32());
        }
    }
}

/// AniMesh.dll RVA 0x173d0. Construct the scene base in the same Agent image.
///
/// The temporary table is visible to the allocation callback. A null allocation
/// is stored unchanged and the constructor continues. The result is the original
/// scene address in EAX. The second stack argument is unused by this entry.
///
/// # Errors
/// Propagates an allocation boundary failure after publishing the temporary table.
pub fn initialize_scene_image_173d0<E>(
    scene: &mut AgentLoadImage,
    stack: &mut X87Stack,
    scene_address: u32,
    image_base: u32,
    outer: u32,
    _argument: u32,
    allocate_children: impl FnOnce(&mut AgentLoadImage, &mut X87Stack, u32) -> Result<u32, E>,
) -> Result<u32, E> {
    scene.words[0] = image_base.wrapping_add(0x20d84);
    let children = allocate_children(scene, stack, 0x28)?;
    scene.words[0x10 / 4] = children;
    scene.words[0x18 / 4] = 10;
    scene.words[0x14 / 4] = 0;
    scene.words[0x04 / 4] = outer;
    scene.words[0] = image_base.wrapping_add(0x20d28);
    scene.words[0x08 / 4] = 0;
    scene.words[0x0c / 4] = u32::MAX;
    scene.words[0x128 / 4] = 0;
    scene.words[0x11c / 4] = 0;
    scene_matrices_173d0(stack, |offset, value| {
        scene.words[offset as usize / 4] = value
    });
    Ok(scene_address)
}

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

    scene_matrices_173d0(stack, |_, _| {});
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
