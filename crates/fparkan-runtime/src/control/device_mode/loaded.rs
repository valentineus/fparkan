use crate::{
    transform_state, ControlResourceAccessError, Engine, MissionControlDeviceTableState,
    MissionControlDeviceTableStatus, ObjectHandle,
};
use fparkan_x87::X87Stack;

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
    let rows = match &mut table.status {
        MissionControlDeviceTableStatus::Available(rows) => rows,
        MissionControlDeviceTableStatus::Unavailable(reason) => {
            return Err(ControlResourceAccessError::TableUnavailable(reason.clone()));
        }
    };
    let device_count = rows.len();
    let device =
        rows.get_mut(device_index)
            .ok_or(ControlResourceAccessError::DeviceIndexOutOfRange {
                device_index,
                device_count,
            })?;
    let factory_tag = device.factory_tag;
    let fields = device.device_mode_fields.as_mut().ok_or_else(|| {
        if matches!(factory_tag, 2 | 24) {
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

#[cfg(test)]
mod tests;
