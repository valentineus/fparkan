//! Ownership of the IGame/System pair used by full mission loading.
//!
//! The native System is stored in IGame +0x1c before World3D initialization.
//! Its +0x718 block links back to IGame and System. In Rust the owning game
//! provides that relationship directly, without storing an address into itself.

use super::system_rows::SystemRows;

/// The game owns one separately allocated System for the duration of a load.
pub(super) struct SceneGame {
    system: Box<SceneSystem>,
}

/// State owned by System. The player rows are populated in place.
pub(super) struct SceneSystem {
    players: SystemRows,
}

impl SceneGame {
    /// iron3d.dll +0x5cca0..+0x5ccc1 constructs and attaches System.
    pub(super) fn new() -> Self {
        Self {
            system: Box::new(SceneSystem {
                players: SystemRows::new(),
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
    pub(super) fn players(&self) -> &SystemRows {
        &self.players
    }

    pub(super) fn players_mut(&mut self) -> &mut SystemRows {
        &mut self.players
    }
}
