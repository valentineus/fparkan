//! Control.dll tag 9 effect attachment.

pub mod pair;

/// The cached manager, two resource names and three effect instance IDs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag9EffectAttachment<M> {
    pub manager: Option<M>,
    pub names: [[u8; 32]; 2],
    pub instance_ids: [u32; 3],
}

/// The two words passed by address to the effect manager's create slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tag9EffectContext<S> {
    pub scene_handler: S,
    pub reserved: u32,
}

/// Effect manager and scene virtual calls, in their native order.
pub trait Tag9EffectsHost {
    type Manager: Copy;
    type Resource;
    type SceneHandler;
    type Error;

    fn delete_effect(
        &mut self,
        manager: Self::Manager,
        instance_id: u32,
    ) -> Result<(), Self::Error>;
    fn find_effect(
        &mut self,
        manager: Self::Manager,
        first: &[u8; 32],
        second: &[u8; 32],
    ) -> Result<Self::Resource, Self::Error>;
    fn scene_handler(&mut self) -> Result<Self::SceneHandler, Self::Error>;
    fn create_effect(
        &mut self,
        manager: Self::Manager,
        resource: Self::Resource,
        context: Tag9EffectContext<Self::SceneHandler>,
        instance_id: u32,
    ) -> Result<(), Self::Error>;
}

/// Control.dll RVA 0x254e0. An absent owner leaves the cached manager alone.
/// An existing owner replaces it even when the new manager is null.
///
/// # Errors
/// A failed host call preserves all preceding writes and calls. In particular,
/// the incremented instance ID is stored before the scene query and creation.
pub fn bind_tag9_effects_254e0<H: Tag9EffectsHost>(
    device: &mut Tag9EffectAttachment<H::Manager>,
    owner_manager: Option<Option<H::Manager>>,
    host: &mut H,
) -> Result<(), H::Error> {
    let Some(manager) = owner_manager else {
        return Ok(());
    };
    device.manager = manager;
    let Some(manager) = manager else {
        return Ok(());
    };
    if device.names[0][0] == 0 || device.names[1][0] == 0 {
        return Ok(());
    }

    for index in 0..3 {
        let previous = device.instance_ids[index];
        if previous != u32::MAX {
            host.delete_effect(manager, previous)?;
        }
        let resource = host.find_effect(manager, &device.names[0], &device.names[1])?;
        if device.instance_ids[index] == u32::MAX {
            device.instance_ids[index] = 0x2000_0000 + index as u32;
        }
        device.instance_ids[index] = device.instance_ids[index].wrapping_add(1);
        let scene_handler = host.scene_handler()?;
        let instance_id = device.instance_ids[index];
        host.create_effect(
            manager,
            resource,
            Tag9EffectContext {
                scene_handler,
                reserved: 0,
            },
            instance_id,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
