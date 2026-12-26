//! Loaded vehicle owner inputs for iron3d.dll's Control target publication.

use super::{publish_aim_target, AimTargetHost};
use crate::control::device_mode::target::{send_loaded_target, LoadedTargetError};
use crate::{
    loaded_mission_control_device_tables, ControlResourceAccessError, EffectiveControlDevice,
    Engine, MissionControlDeviceTableStatus, ObjectHandle,
};
use fparkan_world::manual_flags::{manual_row_flags_f000, ManualFlagState};
use fparkan_world::transform_state;
use fparkan_x87::X87Stack;
use std::num::NonZeroU32;

/// The two physical indices in an iron3d.dll cockpit record of size 0x24.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VehicleAimRow {
    pub weapon_row: u32, // +0x04
    pub turret_row: u32, // +0x08
}

/// The logical rows belong to one active vehicle generation. Build these at
/// the vehicle setup boundary where native 0x75ad0 appends its records.
#[derive(Debug, Eq, PartialEq)]
pub struct LoadedAimRows {
    owner: ObjectHandle,
    rows: Vec<VehicleAimRow>,
}

impl LoadedAimRows {
    /// The physical associations computed by iron3d.dll RVA 0x75ad0.
    /// This is the vehicle/hero setup path. Building setup uses 0x331e0.
    pub fn for_vehicle(
        engine: &Engine,
        owner: ObjectHandle,
    ) -> Result<Self, ControlResourceAccessError> {
        let devices = vehicle_devices(engine, owner)?;
        Ok(Self {
            owner,
            rows: vehicle_rows_75ad0(devices),
        })
    }

    pub fn rows(&self) -> &[VehicleAimRow] {
        &self.rows
    }
}

/// Live MAN state and the owner generation from which it was resolved.
pub struct ActiveAimManual<'a> {
    pub owner: ObjectHandle,
    pub flags: &'a ManualFlagState,
}

#[derive(Debug, Eq, PartialEq)]
pub enum LoadedAimTargetError {
    Access(ControlResourceAccessError),
    Target(LoadedTargetError),
    WrongManualOwner {
        rows: ObjectHandle,
        manual: ObjectHandle,
    },
    MissingLogicalRow {
        logical: u32,
    },
    MissingManualRow {
        physical: u32,
    },
}

/// iron3d.dll RVA 0x91cd0 forwards the resolved Scene +0x24 ID or zero to
/// the active Control owner, using the live MAN permissions for the turret.
pub fn publish_loaded_aim_target(
    engine: &mut Engine,
    rows: &LoadedAimRows,
    manual: ActiveAimManual<'_>,
    scene_id: Option<NonZeroU32>,
    stack: &mut X87Stack,
) -> Result<u32, LoadedAimTargetError> {
    if manual.owner != rows.owner {
        return Err(LoadedAimTargetError::WrongManualOwner {
            rows: rows.owner,
            manual: manual.owner,
        });
    }
    transform_state(&engine.world, rows.owner)
        .map_err(|error| LoadedAimTargetError::Access(ControlResourceAccessError::World(error)))?;
    let mut host = LoadedAimTargetHost {
        engine,
        rows,
        manual: manual.flags,
        stack,
    };
    publish_aim_target(scene_id, &mut host)
}

fn vehicle_devices(
    engine: &Engine,
    owner: ObjectHandle,
) -> Result<&[EffectiveControlDevice], ControlResourceAccessError> {
    transform_state(&engine.world, owner).map_err(ControlResourceAccessError::World)?;
    let table = loaded_mission_control_device_tables(engine)
        .ok_or(ControlResourceAccessError::MissionUnavailable)?
        .iter()
        .find(|table| table.handle == owner)
        .ok_or(ControlResourceAccessError::ObjectUnavailable { handle: owner })?;
    match &table.status {
        MissionControlDeviceTableStatus::Available(devices) => Ok(devices),
        MissionControlDeviceTableStatus::Unavailable(reason) => {
            Err(ControlResourceAccessError::TableUnavailable(reason.clone()))
        }
    }
}

fn vehicle_rows_75ad0(devices: &[EffectiveControlDevice]) -> Vec<VehicleAimRow> {
    let mut turret = 0;
    let mut rows = Vec::new();
    for (physical, device) in devices.iter().enumerate() {
        let physical = physical as u32;
        match device.descriptor.tag {
            1 => turret = physical,
            2 => rows.push(VehicleAimRow {
                weapon_row: physical,
                turret_row: turret,
            }),
            _ => {}
        }
    }
    rows
}

struct LoadedAimTargetHost<'a> {
    engine: &'a mut Engine,
    rows: &'a LoadedAimRows,
    manual: &'a ManualFlagState,
    stack: &'a mut X87Stack,
}

impl AimTargetHost for LoadedAimTargetHost<'_> {
    type Scene = NonZeroU32;
    type Error = LoadedAimTargetError;

    fn scene_id(&mut self, scene: Self::Scene) -> Result<u32, Self::Error> {
        Ok(scene.get())
    }

    fn row_span(&mut self) -> Result<u32, Self::Error> {
        Ok((self.rows.rows.len() as u32).wrapping_mul(0x24))
    }

    fn physical_count(&mut self) -> Result<u32, Self::Error> {
        vehicle_devices(self.engine, self.rows.owner)
            .map(|devices| devices.len() as u32)
            .map_err(LoadedAimTargetError::Access)
    }

    fn physical_row(&mut self, logical: u32) -> Result<u32, Self::Error> {
        self.rows
            .rows
            .get(logical as usize)
            .map(|record| record.turret_row)
            .ok_or(LoadedAimTargetError::MissingLogicalRow { logical })
    }

    fn manual_flags(&mut self, physical: u32) -> Result<u32, Self::Error> {
        manual_row_flags_f000(&self.manual.rows, physical)
            .ok_or(LoadedAimTargetError::MissingManualRow { physical })
    }

    fn publish(&mut self, physical: u32, id: u32, node: u32) -> Result<(), Self::Error> {
        send_loaded_target(
            self.engine,
            self.rows.owner,
            physical,
            [id, node],
            self.stack,
        )
        .map(|_| ())
        .map_err(LoadedAimTargetError::Target)
    }
}

#[cfg(test)]
mod tests;
