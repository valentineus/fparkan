//! The transform fields initialized by the AniMesh scene constructors.

use super::SceneTransform;
use crate::animesh::agent::loader::AgentLoadImage;
use fparkan_x87::X87Stack;

const SCENE_IDENTITY: [u32; 16] = [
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

fn write_byte(scene: &mut AgentLoadImage, offset: usize, value: u8) {
    let shift = (offset & 3) * 8;
    let word = &mut scene.words[offset / 4];
    *word = (*word & !(0xff << shift)) | (u32::from(value) << shift);
}

/// AniMesh.dll RVA 0x1000. Construct the Agent in the same image as its scene base.
///
/// The base constructor's allocation and x87 effects precede the Agent stores.
/// The embedded lists publish addresses within this owner.
/// The owner must be freshly allocated with no name backing. Native construction
/// clears the name pointer without releasing any previous backing.
///
/// # Errors
/// Propagates the allocation boundary failure from the base constructor.
///
/// # Panics
/// Panics if the owner or allocation callback supplies live name backing.
pub fn initialize_scene_image_1000<E>(
    scene: &mut AgentLoadImage,
    stack: &mut X87Stack,
    scene_address: u32,
    image_base: u32,
    outer: u32,
    argument: u32,
    allocate_children: impl FnOnce(&mut AgentLoadImage, &mut X87Stack, u32) -> Result<u32, E>,
) -> Result<u32, E> {
    assert!(
        scene.names.storage.is_none(),
        "AniMesh +1000 requires a fresh owner"
    );
    initialize_scene_image_173d0(
        scene,
        stack,
        scene_address,
        image_base,
        outer,
        argument,
        allocate_children,
    )?;
    scene.words[0x130 / 4] = image_base.wrapping_add(0x20240);
    scene.words[0x134 / 4] = image_base.wrapping_add(0x20234);
    scene.words[0x138 / 4..0x198 / 4].fill(0);
    scene.words[0x6d8 / 4] = 0;
    scene.words[0x6dc / 4] = argument;
    assert!(
        scene.names.storage.is_none(),
        "AniMesh +1000 requires a fresh owner"
    );
    scene.words[0x6e4 / 4] = 0;
    scene.words[0x6e8 / 4] = 0;
    scene.names.length = 0;
    scene.words[0x6ec / 4] = 0;
    scene.names.capacity = 0;
    scene.words[0x6e0 / 4] = image_base.wrapping_add(0x20230);
    write_byte(scene, 0x6f0, 0);
    scene.words[0x6f4 / 4] = 0;
    for offset in [0x6f8, 0x738, 0x778] {
        scene.words[offset / 4..offset / 4 + 16].copy_from_slice(&SCENE_IDENTITY);
    }
    for offset in [0x7b8, 0x7b9, 0x7ba] {
        write_byte(scene, offset, 1);
    }
    scene.words[0] = image_base.wrapping_add(0x201d4);
    scene.words[0x130 / 4] = image_base.wrapping_add(0x201cc);
    scene.words[0x134 / 4] = image_base.wrapping_add(0x201c0);
    scene.words[0x198 / 4..0x498 / 4].fill(0);
    scene.words[0x198 / 4] = scene_address;
    scene.words[0x1ec / 4] = if scene_address == 0 {
        0
    } else {
        scene_address.wrapping_add(0x130)
    };
    scene.words[0x1b0 / 4] = scene_address;
    scene.words[0x228 / 4] = if scene_address == 0 {
        0
    } else {
        scene_address.wrapping_add(0x134)
    };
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
    scene.local = SCENE_IDENTITY;
    scene.relative = SCENE_IDENTITY;
    scene.world = SCENE_IDENTITY;
    scene.local_ready = 1;
    scene.relative_ready = 1;
    scene.world_ready = 1;
}

#[cfg(test)]
mod tests;
