//! Loaded Control table access for the weapon branches of World3D+0xed20.

use super::super::device_mode::loaded::set_table_turret_phase;
use super::{search_devices, set_table_device_mode, table_device_rows};
use crate::{ControlResourceAccessError, EffectiveControlDevice, MissionControlDeviceTableState};
use fparkan_world::manual_flags::{ManualFlagHost, ManualFlagState};
use fparkan_x87::X87Stack;

#[derive(Debug, Eq, PartialEq)]
pub enum ManualWeaponFlagError {
    Control(ControlResourceAccessError),
    /// World3D+0xed20 global branch requires the live actor pose interface.
    ActorPose {
        slot: u32,
    },
}

impl From<ControlResourceAccessError> for ManualWeaponFlagError {
    fn from(error: ControlResourceAccessError) -> Self {
        Self::Control(error)
    }
}

/// Borrow the same Control table used by the class-2 FB40 dispatcher.
pub struct LoadedManualFlagHost<'a> {
    table: &'a mut MissionControlDeviceTableState,
    stack: &'a mut X87Stack,
    owner_kind: Option<u32>,
    owner_phase_accumulator: &'a mut u32,
    errno: &'a mut u32,
}

impl<'a> LoadedManualFlagHost<'a> {
    /// `owner_kind` is the outcome of MAN IID 0x10 and Behavior slot +0x38.
    pub fn from_table(
        table: &'a mut MissionControlDeviceTableState,
        stack: &'a mut X87Stack,
        owner_kind: Option<u32>,
        owner_phase_accumulator: &'a mut u32,
        errno: &'a mut u32,
    ) -> Result<Self, ControlResourceAccessError> {
        table_device_rows(table)?;
        Ok(Self {
            table,
            stack,
            owner_kind,
            owner_phase_accumulator,
            errno,
        })
    }

    pub(super) fn devices(&self) -> Result<&[EffectiveControlDevice], ControlResourceAccessError> {
        table_device_rows(self.table)
    }
}

/// Control.dll RVA 0x2e580, selector 0x64. Read the word that ED20 gets from
/// offset +0x60 of the returned `device+0x9c` pointer.
fn weapon_profile_flags(
    devices: &[EffectiveControlDevice],
    row: u32,
) -> Result<Option<u32>, ControlResourceAccessError> {
    let Some(device) = devices.get(row as usize) else {
        return Ok(None);
    };
    if !matches!(device.descriptor.tag, 2 | 30) {
        return Ok(None);
    }
    if !matches!(device.factory_tag, 2 | 30) {
        return Err(ControlResourceAccessError::UnsupportedFactoryTag {
            factory_tag: device.factory_tag,
        });
    }
    device
        .weapon_profile_fc
        .map(Some)
        .ok_or(ControlResourceAccessError::UnsupportedField {
            factory_tag: device.factory_tag,
            field: "weapon profile word +0xfc (Control+0x2e580/0x64)",
        })
}

impl ManualFlagHost for LoadedManualFlagHost<'_> {
    type Error = ManualWeaponFlagError;

    fn read_owner_pose(
        &mut self,
        _state: &ManualFlagState,
        slot: u32,
        _value: &mut [u32; 3],
    ) -> Result<(), Self::Error> {
        Err(ManualWeaponFlagError::ActorPose { slot })
    }

    fn device_tag(&mut self, _state: &ManualFlagState, row: u32) -> Result<u32, Self::Error> {
        let devices = self.devices()?;
        let index = row as usize;
        devices
            .get(index)
            .map(|device| device.descriptor.tag)
            .ok_or_else(|| {
                ControlResourceAccessError::DeviceIndexOutOfRange {
                    device_index: index,
                    device_count: devices.len(),
                }
                .into()
            })
    }

    fn device_metadata_flags(
        &mut self,
        _state: &ManualFlagState,
        row: u32,
    ) -> Result<Option<u32>, Self::Error> {
        Ok(weapon_profile_flags(self.devices()?, row)?)
    }

    fn find_device(
        &mut self,
        _state: &ManualFlagState,
        start: u32,
        tag: u32,
    ) -> Result<Option<u32>, Self::Error> {
        let row = search_devices(self.devices()?, start, tag);
        Ok((row != u32::MAX).then_some(row))
    }

    fn owner_kind(&mut self, _state: &ManualFlagState) -> Result<Option<u32>, Self::Error> {
        Ok(self.owner_kind)
    }

    fn set_device_mode(
        &mut self,
        _state: &ManualFlagState,
        row: u32,
        mode: u32,
    ) -> Result<(), Self::Error> {
        set_table_device_mode(self.table, row as usize, mode, self.stack)?;
        Ok(())
    }

    fn write_device_pose(
        &mut self,
        _state: &ManualFlagState,
        row: u32,
        value: [u32; 3],
    ) -> Result<(), Self::Error> {
        set_table_turret_phase(
            self.table,
            row as usize,
            value,
            self.owner_phase_accumulator,
            self.errno,
            self.stack,
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::synthetic_effective_control_device;

    #[test]
    fn weapon_profile_flags_distinguishes_native_miss_and_unknown_projection() {
        let devices: Vec<_> = [
            (2, 30, Some(0x8000_0004)),
            (30, 30, Some(0)),
            (2, 24, Some(4)),
            (2, 2, None),
            (24, 2, None),
        ]
        .into_iter()
        .map(|(factory, current, flags)| {
            let mut device = synthetic_effective_control_device(factory, current, 0, None, None);
            device.weapon_profile_fc = flags;
            device
        })
        .collect();
        assert_eq!(weapon_profile_flags(&devices, 0), Ok(Some(0x8000_0004)));
        assert_eq!(weapon_profile_flags(&devices, 1), Ok(Some(0)));
        assert_eq!(weapon_profile_flags(&devices, 2), Ok(None));
        assert_eq!(
            weapon_profile_flags(&devices, 3),
            Err(ControlResourceAccessError::UnsupportedField {
                factory_tag: 2,
                field: "weapon profile word +0xfc (Control+0x2e580/0x64)",
            })
        );
        assert_eq!(
            weapon_profile_flags(&devices, 4),
            Err(ControlResourceAccessError::UnsupportedFactoryTag { factory_tag: 24 })
        );
        assert_eq!(weapon_profile_flags(&devices, u32::MAX), Ok(None));
    }
}
