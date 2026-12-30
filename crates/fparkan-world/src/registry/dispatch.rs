//! Live World3D registry dispatch. The host owns the tables and scene interfaces.
//!
//! Table borrows end before each virtual call. A callback may synchronously
//! register or delete a scene through the same owner, so callers must not keep
//! a borrowed table, count or slot across such a call.

use super::deletion::{
    delete_game_object_87e0, drain::drain_pending_13a6c, drain::DrainContext, drain::SweepDelta,
};
use super::registration::{register_object_live_55f0, unregister_object_live_5ea0};

/// Storage shared by registration, unregistration and the host's callbacks.
pub trait RegistryStorage {
    fn groups(&self) -> &[u32];
    fn groups_mut(&mut self) -> &mut [u32];
    fn classes(&self) -> &[u32];
    fn classes_mut(&mut self) -> &mut [u32];
    fn object_count(&mut self) -> u32;
    fn set_object_count(&mut self, count: u32);
}

/// Calls shared by the two queue operations. Resolve each current target on use.
pub trait RegistryCalls: RegistryStorage {
    fn object_id(&mut self, scene: u32) -> u32;
    fn query(&mut self, scene: u32, iid: u32, output: &mut u32) -> u32;
    fn format(&mut self, destination: u32, format: u32, args: &[u32]) -> u32;
    fn error(&mut self, message: u32, argument: u32) -> u32;
}

/// Additional operations used by World3D.dll +0x55f0.
pub trait RegistrationHost: RegistryCalls {
    fn clock_ms(&mut self) -> u64;
    fn camera_flag(&mut self) -> u8;
    fn reserved_byte(&mut self, index: u32) -> u8;
    fn kind(&mut self, scene: u32) -> u32;
    fn set_id(&mut self, scene: u32, id: u32) -> u32;
    fn property(&mut self, scene: u32, key: u32, output: &mut u32) -> u32;
    fn read_word(&mut self, address: u32) -> u32;
    /// Synchronous deletion of the previous occupant, using this same owner.
    fn delete(&mut self, scene: u32, flag: u32) -> u32;
}

/// Additional operations used by World3D.dll +0x5ea0.
pub trait UnregistrationHost: RegistryCalls {
    fn game_ms(&mut self) -> u32;
    fn landscape(&mut self, queue: u32) -> u32;
    fn remove(&mut self, interface: u32, scene: u32) -> u32;
}

/// Arguments to the registration call, excluding the queue's live storage.
#[derive(Clone, Copy, Debug)]
pub struct Registration<'a> {
    pub scene: u32,
    pub player: u32,
    pub name1: Option<&'a [u8]>,
    pub name2: Option<&'a [u8]>,
    pub flags: u32,
}

/// A single owner can expose registration and deferred deletion together.
/// The methods release their table borrows before invoking external calls.
pub trait SceneDispatch: RegistrationHost + UnregistrationHost + DrainContext + Sized {
    fn register_scene(&mut self, args: Registration<'_>) -> u32 {
        register_object_live_55f0(self, args)
    }

    fn unregister_scene(&mut self, queue: u32, scene: u32) -> u32 {
        unregister_object_live_5ea0(self, queue, scene)
    }

    fn delete_scene(&mut self, scene: u32, flag: u32) -> u32 {
        delete_game_object_87e0(self, scene, flag)
    }

    fn drain_scenes(&mut self) -> SweepDelta {
        drain_pending_13a6c(self)
    }
}

impl<T: RegistrationHost + UnregistrationHost + DrainContext> SceneDispatch for T {}

#[cfg(test)]
mod tests;
