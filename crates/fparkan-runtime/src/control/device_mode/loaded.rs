use super::DeviceModeFields;
use crate::{
    transform_state, ControlResourceAccessError, EffectiveControlDevice, Engine,
    MissionControlDeviceTableState, MissionControlDeviceTableStatus, ObjectHandle,
};
use fparkan_x87::{
    control::manual_phase::{write_phase_2eb70, ManualPhaseTarget},
    X87Stack,
};

/// Send the raw mode DWORD to one physical row of a loaded Control table.
///
/// Control.dll RVA 0x2ed30 forwards selector 0x600 to 0x2c2b0. The result is
/// the native EAX word, including the upper bits left by the device setter.
///
/// # Errors
/// Returns an error for an invalid handle, an unavailable mission or table,
/// a missing physical row, or a factory or device field outside this path.
pub fn set_loaded_device_mode(
    engine: &mut Engine,
    handle: ObjectHandle,
    device_index: usize,
    request: u32,
    stack: &mut X87Stack,
) -> Result<u32, ControlResourceAccessError> {
    let table = loaded_device_table_mut(engine, handle)?;
    set_table_device_mode(table, device_index, request, stack)
}

pub(in crate::control) fn loaded_device_table_mut(
    engine: &mut Engine,
    handle: ObjectHandle,
) -> Result<&mut MissionControlDeviceTableState, ControlResourceAccessError> {
    transform_state(&engine.world, handle).map_err(ControlResourceAccessError::World)?;
    let mission = engine
        .loaded
        .as_mut()
        .ok_or(ControlResourceAccessError::MissionUnavailable)?;
    mission
        .control_device_tables
        .iter_mut()
        .find(|table| table.handle == handle)
        .ok_or(ControlResourceAccessError::ObjectUnavailable { handle })
}

pub(in crate::control) fn set_table_device_mode(
    table: &mut MissionControlDeviceTableState,
    device_index: usize,
    request: u32,
    stack: &mut X87Stack,
) -> Result<u32, ControlResourceAccessError> {
    let device = table_device_mut(table, device_index)?;
    let factory_tag = device.factory_tag;
    let fields = device.device_mode_fields.as_mut().ok_or_else(|| {
        if matches!(factory_tag, 1 | 2 | 24) {
            ControlResourceAccessError::UnsupportedField {
                factory_tag,
                field: "device mode state",
            }
        } else {
            ControlResourceAccessError::UnsupportedFactoryTag { factory_tag }
        }
    })?;
    fields.set_mode_600(
        factory_tag,
        device.key,
        device.coefficient_bits.as_ref(),
        &mut device.native_word_50_bits,
        request,
        stack,
    )
}

/// Control.dll RVA 0x2eb70, current tag 1. The physical turret supplies the
/// phase words and the scheduler's ready byte; the Control owner supplies +0x1ec.
pub(in crate::control) fn set_table_turret_phase(
    table: &mut MissionControlDeviceTableState,
    device_index: usize,
    requested: [u32; 3],
    accumulator: &mut u32,
    errno: &mut u32,
    stack: &mut X87Stack,
) -> Result<(), ControlResourceAccessError> {
    let device = table_device_mut(table, device_index)?;
    if device.descriptor.tag != 1 {
        return Err(ControlResourceAccessError::UnsupportedCurrentTag {
            tag: device.descriptor.tag,
        });
    }
    if device.factory_tag != 1 {
        return Err(ControlResourceAccessError::UnsupportedFactoryTag {
            factory_tag: device.factory_tag,
        });
    }
    let Some(DeviceModeFields::Turret(fields)) = &mut device.device_mode_fields else {
        return Err(ControlResourceAccessError::UnsupportedField {
            factory_tag: device.factory_tag,
            field: "turret phase (Control+0x2eb70)",
        });
    };
    write_phase_2eb70(
        ManualPhaseTarget::Turret {
            phase: &mut fields.raw,
            ready: &mut device.timeline_schedule.ready,
            accumulator,
            aim: &mut fields.aim,
        },
        requested,
        stack,
        errno,
    );
    Ok(())
}

fn table_device_mut(
    table: &mut MissionControlDeviceTableState,
    device_index: usize,
) -> Result<&mut EffectiveControlDevice, ControlResourceAccessError> {
    let rows = match &mut table.status {
        MissionControlDeviceTableStatus::Available(rows) => rows,
        MissionControlDeviceTableStatus::Unavailable(reason) => {
            return Err(ControlResourceAccessError::TableUnavailable(reason.clone()));
        }
    };
    let device_count = rows.len();
    rows.get_mut(device_index)
        .ok_or(ControlResourceAccessError::DeviceIndexOutOfRange {
            device_index,
            device_count,
        })
}

#[cfg(test)]
mod tests;
