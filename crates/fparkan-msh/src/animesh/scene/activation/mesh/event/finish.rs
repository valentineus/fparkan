//! The mesh binding and light operations used by the event-4 final slots.

use super::missing;
use crate::{animesh_scene::setter::SceneArithmetic, MshError};

/// Live receivers for the non-fallback branch of the mesh binding.
pub trait MeshBindingHost {
    type World: Copy;
    type WorldObject: Copy;
    type Queue: Copy;
    type QueuedObject: Copy;

    fn mesh_identity(&self) -> u32;
    fn source_24(&self) -> u32;
    fn store_204(&mut self, value: u32);
    fn store_208(&mut self, value: u32);
    fn get_world(
        &mut self,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<Option<Self::World>, MshError>;
    /// World slot +0x18. The key is the live caller's five-word record.
    fn world_lookup_18(
        &mut self,
        world: Self::World,
        key: &mut [u32; 5],
        selector: u32,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<Option<Self::WorldObject>, MshError>;
    fn world_word_74(&self, object: Self::WorldObject) -> Result<u32, MshError>;
    fn get_queue(
        &mut self,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<Option<Self::Queue>, MshError>;
    fn queue_lookup_2c(
        &mut self,
        queue: Self::Queue,
        key: u32,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<Option<Self::QueuedObject>, MshError>;
    /// Query IID 0x0d into the live mesh +0x204 field and return the raw EAX.
    fn query_0d(
        &mut self,
        object: Self::QueuedObject,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError>;
}

/// AniMesh.dll RVA 0x5970. The world lookup may change the key before the
/// queue lookup reads its first word.
///
/// # Errors
/// Propagates receiver failures and reports a missing native receiver at its
/// first dereference. Earlier writes remain visible.
pub fn bind_mesh_5970(
    host: &mut impl MeshBindingHost,
    key: &mut [u32; 5],
    arithmetic: &mut SceneArithmetic<'_>,
) -> Result<u32, MshError> {
    if key[0] == 0
        || key[1] == 0xffff_fffe
        || key[2] == u32::MAX
        || key[3] == u32::MAX
        || key[4] == u32::MAX
    {
        let identity = host.mesh_identity();
        let source = host.source_24();
        host.store_208(u32::MAX);
        host.store_204(source);
        return Ok(identity);
    }
    let world = host
        .get_world(arithmetic)?
        .ok_or_else(|| missing(0x59b0, "world"))?;
    let object = host
        .world_lookup_18(world, key, 8, arithmetic)?
        .ok_or_else(|| missing(0x59bb, "world object"))?;
    let value = host.world_word_74(object)?;
    host.store_208(value);
    let queue_key = key[0];
    let queue = host
        .get_queue(arithmetic)?
        .ok_or_else(|| missing(0x59cf, "queue"))?;
    let Some(object) = host.queue_lookup_2c(queue, queue_key, arithmetic)? else {
        return Ok(0);
    };
    host.query_0d(object, arithmetic)
}

/// Live mesh, light manager and source words for the light helper. Source
/// identities can alias owner fields and are resolved again at each read.
pub trait MeshLightHost {
    type Manager: Copy;
    type Direction: Copy;
    type Color: Copy;

    fn first_handle(&self) -> u32;
    fn second_handle(&self) -> u32;
    fn light_manager(&self) -> Option<Self::Manager>;
    fn direction_word(&self, source: Self::Direction, index: usize) -> Option<u32>;
    fn color_word(&self, source: Self::Color, index: usize) -> Option<u32>;
    /// Light manager slot +0x24. Its return value is unused.
    fn direction_24(
        &mut self,
        manager: Self::Manager,
        handle: u32,
        mode: u32,
        direction: [u32; 3],
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError>;
    /// Light manager slot +0x0c, returning the raw EAX.
    fn color_0c(
        &mut self,
        manager: Self::Manager,
        handle: u32,
        color: [u32; 4],
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError>;
}

/// AniMesh.dll RVA 0x5a00. The first light receives raw source words. The
/// second receives x87-negated direction and factor-scaled color words.
///
/// # Errors
/// Propagates receiver failures and reports missing source words or managers
/// at their native access boundary. The x87 state remains live on failure.
pub fn light_mesh_5a00<H: MeshLightHost>(
    host: &mut H,
    mode: u32,
    direction: H::Direction,
    color: H::Color,
    factor: u32,
    arithmetic: &mut SceneArithmetic<'_>,
) -> Result<u32, MshError> {
    let mut eax = host.first_handle();
    if eax != u32::MAX {
        let manager = host
            .light_manager()
            .ok_or_else(|| missing(0x5a26, "light manager"))?;
        let mut words = [0; 3];
        for (i, rva) in [0x5a2a, 0x5a2e, 0x5a34].into_iter().enumerate() {
            words[i] = host
                .direction_word(direction, i)
                .ok_or_else(|| missing(rva, "direction word"))?;
        }
        let handle = host.first_handle();
        host.direction_24(manager, handle, mode, words, arithmetic)?;
        let manager = host
            .light_manager()
            .ok_or_else(|| missing(0x5a55, "light manager"))?;
        let mut words = [0; 4];
        for (i, rva) in [0x5a59, 0x5a5d, 0x5a62, 0x5a69].into_iter().enumerate() {
            words[i] = host
                .color_word(color, i)
                .ok_or_else(|| missing(rva, "color word"))?;
        }
        let handle = host.first_handle();
        eax = host.color_0c(manager, handle, words, arithmetic)?;
    }
    let handle = host.second_handle();
    if handle != u32::MAX {
        let mut words = [0; 3];
        for (i, rva) in [0x5a8c, 0x5a94, 0x5aa4].into_iter().enumerate() {
            let word = host
                .direction_word(direction, i)
                .ok_or_else(|| missing(rva, "direction word"))?;
            arithmetic.stack.fld_m32(word);
            if i == 2 {
                // The native code loads the manager before the third FCHS.
                let manager = host.light_manager();
                arithmetic.stack.fchs();
                words[i] = arithmetic.stack.fstp_m32();
                let manager = manager.ok_or_else(|| missing(0x5ab8, "light manager"))?;
                host.direction_24(manager, handle, mode, words, arithmetic)?;
            } else {
                arithmetic.stack.fchs();
                words[i] = arithmetic.stack.fstp_m32();
            }
        }
        let manager = host.light_manager();
        let mut words = [0; 4];
        for (i, rva) in [0x5ad8, 0x5ae6, 0x5af1, 0x5afc].into_iter().enumerate() {
            arithmetic.stack.fld_m32(factor);
            let word = host
                .color_word(color, i)
                .ok_or_else(|| missing(rva, "color word"))?;
            arithmetic.stack.fmul_m32(word);
            // The first manager dereference occurs after the multiplication.
            if i == 0 && manager.is_none() {
                return Err(missing(0x5adc, "light manager"));
            }
            words[i] = arithmetic.stack.fstp_m32();
        }
        let manager = manager.unwrap();
        let handle = host.second_handle();
        eax = host.color_0c(manager, handle, words, arithmetic)?;
    }
    Ok(eax)
}

#[cfg(test)]
mod tests;
