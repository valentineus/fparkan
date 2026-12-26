//! Control device access for World3D's manual weapon consumer.

use super::device_mode::loaded::{loaded_device_table_mut, set_table_device_mode};
use super::search_devices;
use crate::{
    ControlResourceAccessError, EffectiveControlDevice, Engine, MissionControlDeviceTableState,
    MissionControlDeviceTableStatus, ObjectHandle,
};
use fparkan_world::manual_weapon::{ManualWeaponHost, ManualWeaponRowState};
use fparkan_x87::X87Stack;

pub mod flags;
pub mod profile;

fn table_device_rows(
    table: &MissionControlDeviceTableState,
) -> Result<&[EffectiveControlDevice], ControlResourceAccessError> {
    match &table.status {
        MissionControlDeviceTableStatus::Available(devices) => Ok(devices),
        MissionControlDeviceTableStatus::Unavailable(reason) => {
            Err(ControlResourceAccessError::TableUnavailable(reason.clone()))
        }
    }
}

/// Access to a loaded owner and the caller's physical MAN rows for class 2.
pub struct LoadedManualWeaponHost<'a> {
    table: &'a mut MissionControlDeviceTableState,
    rows: &'a mut [[u8; 4]],
    owner_permitted: bool,
    stack: &'a mut X87Stack,
}

impl<'a> LoadedManualWeaponHost<'a> {
    /// Borrow the existing device table and MAN state for this owner.
    ///
    /// Each MAN row supplies the bytes beginning at `+0x58+4*ordinal`.
    ///
    /// # Errors
    /// Returns an error when the handle or its device table is unavailable.
    pub fn new(
        engine: &'a mut Engine,
        handle: ObjectHandle,
        rows: &'a mut [[u8; 4]],
        owner_permitted: u8,
        stack: &'a mut X87Stack,
    ) -> Result<Self, ControlResourceAccessError> {
        let table = loaded_device_table_mut(engine, handle)?;
        Self::from_table(table, rows, owner_permitted, stack)
    }

    fn from_table(
        table: &'a mut MissionControlDeviceTableState,
        rows: &'a mut [[u8; 4]],
        owner_permitted: u8,
        stack: &'a mut X87Stack,
    ) -> Result<Self, ControlResourceAccessError> {
        table_device_rows(table)?;
        Ok(Self {
            table,
            rows,
            owner_permitted: owner_permitted != 0,
            stack,
        })
    }

    fn devices(&self) -> Result<&[EffectiveControlDevice], ControlResourceAccessError> {
        table_device_rows(self.table)
    }
}

impl ManualWeaponHost for LoadedManualWeaponHost<'_> {
    type Error = ControlResourceAccessError;

    fn find(&mut self, start: u32, tag: u32) -> Result<Option<u32>, Self::Error> {
        let row = search_devices(self.devices()?, start, tag);
        Ok((row != u32::MAX).then_some(row))
    }

    fn read_property_one(&mut self, row: u32) -> Result<Option<[u32; 3]>, Self::Error> {
        // Control.dll RVA 0x2e580 rejects indices beyond the physical table.
        // RVA 0x2ddb0 supplies selector 1 only for current tags 1 and 4.
        let Some(device) = self.devices()?.get(row as usize) else {
            return Ok(None);
        };
        match device.descriptor.tag {
            tag @ (1 | 4) => Err(ControlResourceAccessError::UnsupportedCurrentTag { tag }),
            _ => Ok(None),
        }
    }

    fn row_state(&self, row: u32) -> Option<ManualWeaponRowState> {
        self.rows
            .get(row as usize)
            .map(|bytes| ManualWeaponRowState {
                permitted: bytes[1],
                selected: bytes[2],
            })
    }

    fn owner_permitted(&self) -> bool {
        self.owner_permitted
    }

    fn set_selected(&mut self, row: u32, selected: u8) -> Result<(), Self::Error> {
        let index = row as usize;
        let row_count = self.rows.len();
        let bytes =
            self.rows
                .get_mut(index)
                .ok_or(ControlResourceAccessError::DeviceIndexOutOfRange {
                    device_index: index,
                    device_count: row_count,
                })?;
        bytes[2] = selected;
        Ok(())
    }

    fn set_mode(&mut self, row: u32, mode: u32) -> Result<(), Self::Error> {
        set_table_device_mode(self.table, row as usize, mode, self.stack).map(|_| ())
    }
}

#[cfg(test)]
mod tests;
