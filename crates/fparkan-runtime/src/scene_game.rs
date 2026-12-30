//! Ownership of the IGame/System pair used by full mission loading.
//!
//! The native System is stored in IGame +0x1c before World3D initialization.
//! Its +0x718 block links back to IGame and System. In Rust the owning game
//! provides that relationship directly, without storing an address into itself.

use super::system_rows::SystemRows;

mod landscape_area;
use landscape_area::LandscapeArea;

/// The game owns one separately allocated System for the duration of a load.
pub(super) struct SceneGame {
    system: Box<SceneSystem>,
}

/// State owned by System. The player rows are populated in place.
pub(super) struct SceneSystem {
    players: SystemRows,
    // Embedded System +0x700 is destroyed after the player rows.
    #[allow(
        dead_code,
        reason = "Owned until System destruction; binding uses this area"
    )]
    landscape_area: LandscapeArea,
    // System +0xae0 holds the returned landscape interface.
    landscape_scene: u32,
}

impl SceneGame {
    /// iron3d.dll +0x5cca0..+0x5ccc1 constructs and attaches System.
    pub(super) fn new() -> Self {
        // +0xa115e/+0xa11a6 constructs +0x700 before the rows at +0x724.
        let landscape_area = LandscapeArea::construct_81a90();
        Self {
            system: Box::new(SceneSystem {
                players: SystemRows::new(),
                landscape_area,
                landscape_scene: 0,
            }),
        }
    }

    pub(super) fn system(&self) -> &SceneSystem {
        &self.system
    }

    pub(super) fn system_mut(&mut self) -> &mut SceneSystem {
        &mut self.system
    }
}

impl SceneSystem {
    pub(super) fn landscape_scene_mut(&mut self) -> &mut u32 {
        &mut self.landscape_scene
    }

    pub(super) fn landscape_released(&self) -> bool {
        self.landscape_scene == 0
    }

    pub(super) fn release_failed_landscape(
        &mut self,
        release: impl FnOnce(&mut u32) -> Result<(), String>,
    ) -> Result<(), String> {
        if self.landscape_scene == 0 {
            return Ok(());
        }
        let result = release(&mut self.landscape_scene);
        // The renderer owning the interface is about to be dropped, even if
        // its cleanup reported an error.
        self.landscape_scene = 0;
        result
    }

    pub(super) fn players(&self) -> &SystemRows {
        &self.players
    }

    pub(super) fn players_mut(&mut self) -> &mut SystemRows {
        &mut self.players
    }
}

#[cfg(test)]
mod tests {
    use super::SceneGame;

    #[test]
    fn failed_start_releases_and_invalidates_the_owned_scene() {
        let mut game = SceneGame::new();
        *game.system_mut().landscape_scene_mut() = 0x1234;
        let result = game.system_mut().release_failed_landscape(|scene| {
            assert_eq!(*scene, 0x1234);
            Err("release failed".into())
        });
        assert_eq!(result, Err("release failed".into()));
        assert_eq!(*game.system_mut().landscape_scene_mut(), 0);
        game.system_mut()
            .release_failed_landscape(|_| panic!("no scene to release"))
            .unwrap();

        *game.system_mut().landscape_scene_mut() = 0x5678;
        game.system_mut()
            .release_failed_landscape(|scene| {
                assert_eq!(*scene, 0x5678);
                *scene = 0;
                Ok(())
            })
            .unwrap();
        assert_eq!(*game.system_mut().landscape_scene_mut(), 0);
    }
}
