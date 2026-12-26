use super::{host::LoadedTargetError, TargetDeviceState};
use crate::control::device_mode::{turret::children::TurretChildrenHost, DeviceModeFields};
use crate::{
    ControlResourceAccessError, EffectiveControlDevice, MissionControlDeviceTableState,
    MissionControlDeviceTableStatus,
};
use fparkan_x87::X87Stack;
use std::convert::Infallible;
use std::sync::Arc;

struct PhysicalChildren<'a>(&'a [EffectiveControlDevice]);

impl TurretChildrenHost for PhysicalChildren<'_> {
    type Error = Infallible;

    fn find(&mut self, tag: u32, cursor: u32) -> Result<u32, Self::Error> {
        Ok(crate::control::find_device_tag(self.0, tag, cursor))
    }

    fn device_at(&mut self, physical: u32) -> Result<Option<u32>, Self::Error> {
        Ok(self.0.get(physical as usize).map(|_| physical))
    }
}

/// Control.dll RVA 0x27170 after physical binding, selected by the factory-1
/// method table's +0x04 slot. A target setter does not call this method.
pub fn bind_table_turret_27170(
    table: &mut MissionControlDeviceTableState,
    physical: u32,
    axes: [u32; 3],
    stack: &mut X87Stack,
) -> Result<(), LoadedTargetError> {
    let devices = match &mut table.status {
        MissionControlDeviceTableStatus::Available(devices) => devices,
        MissionControlDeviceTableStatus::Unavailable(reason) => {
            return Err(LoadedTargetError::Access(
                ControlResourceAccessError::TableUnavailable(reason.clone()),
            ));
        }
    };
    let device = devices
        .get_mut(physical as usize)
        .ok_or(LoadedTargetError::MissingDevice { physical })?;
    let (Some(TargetDeviceState::Turret(target)), Some(DeviceModeFields::Turret(mut mode))) =
        (&mut device.target, device.device_mode_fields)
    else {
        return Err(LoadedTargetError::MissingTurret);
    };
    let mut children = target.children.take().unwrap_or_default();
    let device = &devices[physical as usize];
    let result = Arc::make_mut(&mut children).rebuild_27170(
        &mut mode,
        &table.timeline,
        &device.timeline_tracks,
        device.descriptor.fixed_words[2],
        axes,
        &mut PhysicalChildren(devices),
        stack,
    );

    let device = &mut devices[physical as usize];
    device.device_mode_fields = Some(DeviceModeFields::Turret(mode));
    let Some(TargetDeviceState::Turret(target)) = &mut device.target else {
        unreachable!("a read-only binding provider preserves the factory instance");
    };
    target.children = result.is_ok().then_some(children);
    result.map_err(LoadedTargetError::Children)
}
