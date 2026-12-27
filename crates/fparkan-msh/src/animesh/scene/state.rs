//! The word exposed by the AniMesh scene's state methods.

use crate::MshError;

/// The word at scene +0x120, when its value has been established.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SceneStateWord(Option<u32>);

impl SceneStateWord {
    /// AniMesh.dll RVA 0x17d60.
    ///
    /// # Errors
    /// Returns an error if the scene word has not been established.
    pub fn get_17d60(&self) -> Result<u32, MshError> {
        self.0.ok_or_else(|| {
            MshError::InvalidGeometry("AniMesh.dll RVA 0x17d60: unknown scene word".into())
        })
    }

    /// Read the word directly from the native scene's DWORD storage.
    ///
    /// # Errors
    /// Returns an error if the scene storage does not contain +0x120.
    pub fn from_scene_17d60(scene: &[u32]) -> Result<u32, MshError> {
        Self(scene.get(0x120 / 4).copied()).get_17d60()
    }

    /// Write +0x120 in the live scene and return its native address in EAX.
    ///
    /// # Errors
    /// Returns an error if the scene storage does not contain +0x120.
    pub fn set_scene_17d70(
        scene: &mut [u32],
        scene_address: u32,
        value: u32,
    ) -> Result<u32, MshError> {
        let word = scene.get_mut(0x120 / 4).ok_or_else(|| {
            MshError::InvalidGeometry("AniMesh.dll RVA 0x17d70: missing scene word".into())
        })?;
        *word = value;
        Ok(scene_address)
    }

    /// AniMesh.dll RVA 0x17d70.
    pub fn set_17d70(&mut self, value: u32) {
        self.0 = Some(value);
    }
}
