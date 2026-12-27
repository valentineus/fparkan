//! Physical device callbacks made during a Control attachment.

use crate::EffectiveControlDevice;
use fparkan_msh::MshError;
use fparkan_x87::control::pose::activation_devices::{
    latch_scene_kind_22b00,
    tag9::{bind_tag9_effects_254e0, Tag9EffectAttachment, Tag9EffectsHost},
};

/// The physical tag-9 fields used by the effect attachment and its setter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Tag9AttachmentState {
    pub(crate) effects: Tag9EffectAttachment<u32>,
    pub(crate) flags: u32, // +0x34
}

/// The effect fields written by construction at Control.dll RVA 0x25460.
pub(crate) fn new_tag9_attachment_25460() -> Box<Tag9AttachmentState> {
    Box::new(Tag9AttachmentState {
        effects: Tag9EffectAttachment {
            manager: None,
            names: [[0; 32]; 2],
            instance_ids: [u32::MAX; 3],
        },
        flags: 0,
    })
}

/// Providers remain attached to the actual owner passed to 0x2dc20. Returned
/// effect handles refer to the host's physical management objects.
pub trait AttachmentDevicesHost: Tag9EffectsHost<Manager = u32, Error = MshError> {
    fn current_scene_kind(&mut self) -> Result<u32, MshError>;
    fn owner_effect_manager(&mut self) -> Result<Option<u32>, MshError>;

    /// A separate physical device callback using the same owner's table.
    fn refresh_device(
        &mut self,
        _devices: &mut Vec<EffectiveControlDevice>,
        _index: usize,
        rva: u32,
    ) -> Result<(), MshError> {
        Err(MshError::InvalidGeometry(format!(
            "Control.dll RVA {rva:#x}: attachment device callback unavailable"
        )))
    }
}

/// Physical receiver of Control +0x256dd. A device can change the effect
/// pair during INTO even when no other fields need a scene callback.
pub trait Tag9Receiver {
    /// Run the synchronous refresh before +0x256e0 publishes the dirty bit.
    /// A missing provider reports the first unavailable Control RVA.
    fn refresh_tag9(&mut self, effects: &mut Tag9EffectAttachment<u32>) -> Result<(), u32>;
}

impl<T: AttachmentDevicesHost> Tag9Receiver for T {
    fn refresh_tag9(&mut self, effects: &mut Tag9EffectAttachment<u32>) -> Result<(), u32> {
        let manager = self.owner_effect_manager().map_err(|_| 0x254f1_u32)?;
        bind_tag9_effects_254e0(effects, Some(manager), self).map_err(|_| 0x254e0)
    }
}

/// Control.dll RVA 0x2dc20. Dispatch slot +0x04 on the physical table in
/// order. Re-read its count after each callback, including those that can
/// change device storage. INTO replaces the descriptor, leaving dispatch on
/// the original physical factory type.
///
/// # Errors
/// A missing physical callback or receive-side data is reported at its RVA.
/// Earlier device calls and writes remain visible on error.
pub(crate) fn attach_devices_2dc20(
    devices: &mut Vec<EffectiveControlDevice>,
    host: &mut impl AttachmentDevicesHost,
) -> Result<(), MshError> {
    let mut index = 0;
    while index < devices.len() {
        let device = &mut devices[index];
        match device.factory_tag {
            1 => host.refresh_device(devices, index, 0x27170)?,
            2 | 30 => host.refresh_device(devices, index, 0x296f0)?,
            4 => host.refresh_device(devices, index, 0x238b0)?,
            9 => {
                let attachment =
                    device
                        .class9_effect_attachment
                        .as_deref_mut()
                        .ok_or_else(|| {
                            MshError::InvalidGeometry(
                                "Control.dll RVA 0x254e0: missing tag-9 effects state".into(),
                            )
                        })?;
                let manager = host.owner_effect_manager()?;
                bind_tag9_effects_254e0(&mut attachment.effects, Some(manager), host)?;
            }
            15 => attach_tag15_22b00(device, || host.current_scene_kind())?,
            17 => host.refresh_device(devices, index, 0x247a0)?,
            // All remaining vtables use the RET at 0x217e0. This includes
            // unlisted tags constructed by the fallback in 0x2d4b0.
            _ => {}
        }
        index += 1;
    }
    Ok(())
}

/// Control.dll RVA 0x22b00. The scene provider supplies the current complete
/// result of its slot +0x2c. For a directly owned AniMesh scene it is +0x6d8.
///
/// # Errors
/// Reports a missing physical tag-15 field or a failed scene query.
pub(crate) fn attach_tag15_22b00(
    device: &mut EffectiveControlDevice,
    current_scene_kind: impl FnOnce() -> Result<u32, MshError>,
) -> Result<(), MshError> {
    let latch = device.native_byte_94.as_mut().ok_or_else(|| {
        MshError::InvalidGeometry("Control.dll RVA 0x22b00: missing tag-15 byte +0x94".into())
    })?;
    latch_scene_kind_22b00(latch, current_scene_kind)
}

#[cfg(test)]
pub(in crate::control) mod tests;
