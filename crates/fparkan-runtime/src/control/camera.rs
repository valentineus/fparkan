//! The camera device and its two component-local CPT records.

use super::search_devices;
use crate::{
    EffectiveControlDevice, Engine, LoadedMissionState, MissionControlDeviceTableStatus,
    StartingCockpit,
};
use fparkan_assets::{PreparedComponentControl, PreparedControlPoint, PreparedControlTypedRecord};
use fparkan_world::ObjectHandle;

// iron3d.dll RVA 0x7eac0. Search the current device descriptors in physical
// order. Spawned units can have a different table index and scene index.
fn first_camera(
    mission: &LoadedMissionState,
    object: usize,
    handle: ObjectHandle,
) -> Option<&EffectiveControlDevice> {
    let tables = &mission.control_device_tables;
    let table = tables
        .get(object)
        .filter(|table| table.handle == handle)
        .or_else(|| tables.iter().find(|table| table.handle == handle))?;
    let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
        return None;
    };
    devices.get(search_devices(devices, 0, 4) as usize)
}

// Control.dll RVA 0x234c0 consumes the origin and direction in this order.
// The first value of the camera record selects a row, not a point or node.
fn points<'a>(
    control: &'a PreparedComponentControl,
    record: &PreparedControlTypedRecord,
) -> Option<[&'a PreparedControlPoint; 2]> {
    let row = control
        .timeline_rows
        .get(*record.values.first()? as usize)?;
    let list = &control.point_list.as_ref()?.points;
    let point = |slot: u32| {
        let p = list.get(slot as usize)?;
        let node = usize::try_from(p.raw_signed_field_04).ok()?;
        (node < control.model_node_count).then_some(p)
    };
    Some([point(row.raw_parameters[0])?, point(row.raw_parameters[1])?])
}

/// Resolve camera records for geometry prepared before a live object exists.
pub fn authored_camera_binding(
    control: &PreparedComponentControl,
) -> Option<(&PreparedControlTypedRecord, [&PreparedControlPoint; 2])> {
    let record = control
        .typed_records
        .iter()
        .find(|record| record.tag == 4)?;
    Some((record, points(control, record)?))
}

fn live_points<'a>(
    mission: &'a LoadedMissionState,
    object: usize,
    device: &EffectiveControlDevice,
) -> Option<[&'a PreparedControlPoint; 2]> {
    let component = device.factory_provenance.unit_component_index;
    let control = mission
        .mission_assets
        .object_component_controls
        .get(object)?
        .get(component)?
        .as_ref()?;
    points(control, &device.descriptor)
}

pub(crate) fn component_cockpit(
    mission: &LoadedMissionState,
    object_index: usize,
    handle: ObjectHandle,
) -> Option<StartingCockpit> {
    let device = first_camera(mission, object_index, handle)?;
    let [origin, _] = live_points(mission, object_index, device)?;
    Some(StartingCockpit {
        handle,
        object_index,
        component_index: device.factory_provenance.unit_component_index,
        node_index: origin.raw_signed_field_04 as usize,
        node_point: origin.position,
    })
}

impl StartingCockpit {
    /// The first live tag-4 row selected by iron3d.dll RVA 0x7eac0.
    /// Replacing a descriptor does not move the physical receiver.
    #[must_use]
    pub fn camera_device(self, engine: &Engine) -> Option<&EffectiveControlDevice> {
        let device = first_camera(engine.loaded.as_ref()?, self.object_index, self.handle)?;
        (device.factory_provenance.unit_component_index == self.component_index).then_some(device)
    }

    /// The camera's position and sight axis can belong to different nodes.
    #[must_use]
    pub fn camera_points(self, engine: &Engine) -> Option<[&PreparedControlPoint; 2]> {
        live_points(
            engine.loaded.as_ref()?,
            self.object_index,
            self.camera_device(engine)?,
        )
    }
}

#[cfg(test)]
mod tests;
