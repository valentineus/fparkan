//! References to the AniMesh scene used by the Control owner.

use fparkan_msh::animesh_scene::SceneTransform;

/// The actual scene fields borrowed from the owner for this stage update.
pub struct StageScene<'a> {
    /// The scene word at +0x120, published by AniMesh.dll 0x17d60.
    pub registered_id: &'a mut u32,
    /// The matrices returned by AniMesh.dll 0x2470.
    pub transform: &'a mut SceneTransform,
}
