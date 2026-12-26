//! Physical camera receiver, owner binding and both indexed CPT records.

use super::search_devices;
use crate::{
    EffectiveControlDevice, Engine, LoadedMissionState, MissionControlDeviceTableState,
    MissionControlDeviceTableStatus, StartingCockpit,
};
use fparkan_assets::{PreparedComponentControl, PreparedControlPoint, PreparedControlTypedRecord};
use fparkan_world::ObjectHandle;
use fparkan_x87::control::camera::points::CameraPoint;

/// Current camera binding on the assembled mesh. Each CPT entry keeps
/// its local record as well as its global point and node ordinals.
#[derive(Clone, Copy)]
pub struct CameraBinding<'a> {
    pub device: &'a EffectiveControlDevice,
    pub binding_index: u32,
    pub point_indices: [u32; 2],
    pub nodes: [u32; 2],
    pub points: [&'a PreparedControlPoint; 2],
    pub component_indices: [usize; 2],
}

impl CameraBinding<'_> {
    /// Inputs to the two Control.dll RVA 0x1b4f0 calls in 0x234c0.
    pub fn mesh_points(&self) -> [CameraPoint; 2] {
        std::array::from_fn(|i| CameraPoint {
            node: self.nodes[i],
            position: self.points[i].position.map(f32::to_bits),
            direction: self.points[i].direction.map(f32::to_bits),
        })
    }
}

// iron3d.dll RVA 0x7eac0. Search the current device descriptors in physical
// order. Spawned units can have a different table index and scene index.
fn first_camera(
    mission: &LoadedMissionState,
    object: usize,
    handle: ObjectHandle,
) -> Option<CameraBinding<'_>> {
    let tables = &mission.control_device_tables;
    let table = tables
        .get(object)
        .filter(|table| table.handle == handle)
        .or_else(|| tables.iter().find(|table| table.handle == handle))?;
    let components = mission
        .mission_assets
        .object_component_controls
        .get(object)?;
    resolve_camera(table, components)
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

// Control.dll RVA 0x234c0. The current descriptor determines the search
// match. The device's first physical track supplies the binding.
fn resolve_camera<'a>(
    table: &'a MissionControlDeviceTableState,
    components: &'a [Option<PreparedComponentControl>],
) -> Option<CameraBinding<'a>> {
    let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
        return None;
    };
    let device = devices.get(search_devices(devices, 0, 4) as usize)?;
    let binding_index = device.timeline_tracks.first()?.binding;
    let timeline = &table.timeline;
    timeline.bindings().ok()?.get(binding_index as usize)?;
    let point_indices = timeline.source(binding_index)?.points;
    let load = |index: u32| {
        let link = *timeline.points().get(index as usize)?;
        let component = link.source?.0 as usize;
        let point = link.resolve(components)?;
        let node = usize::try_from(point.raw_signed_field_04).ok()?;
        (node < components.get(component)?.as_ref()?.model_node_count)
            .then_some((link.node, point, component))
    };
    let (a, origin, first) = load(point_indices[0])?;
    let (b, axis, second) = load(point_indices[1])?;
    Some(CameraBinding {
        device,
        binding_index,
        point_indices,
        nodes: [a, b],
        points: [origin, axis],
        component_indices: [first, second],
    })
}

pub(crate) fn component_cockpit(
    mission: &LoadedMissionState,
    object_index: usize,
    handle: ObjectHandle,
) -> Option<StartingCockpit> {
    let binding = first_camera(mission, object_index, handle)?;
    let [origin, _] = binding.points;
    Some(StartingCockpit {
        handle,
        object_index,
        component_index: binding.component_indices[0],
        node_index: origin.raw_signed_field_04 as usize,
        node_point: origin.position,
    })
}

impl StartingCockpit {
    #[must_use]
    pub fn camera_binding(self, engine: &Engine) -> Option<CameraBinding<'_>> {
        let binding = first_camera(engine.loaded.as_ref()?, self.object_index, self.handle)?;
        (binding.component_indices[0] == self.component_index).then_some(binding)
    }

    /// The first live tag-4 row selected by iron3d.dll RVA 0x7eac0.
    /// Replacing a descriptor does not move the physical receiver.
    #[must_use]
    pub fn camera_device(self, engine: &Engine) -> Option<&EffectiveControlDevice> {
        Some(self.camera_binding(engine)?.device)
    }

    /// The camera's position and sight axis can belong to different nodes.
    #[must_use]
    pub fn camera_points(self, engine: &Engine) -> Option<[&PreparedControlPoint; 2]> {
        Some(self.camera_binding(engine)?.points)
    }
}

#[cfg(test)]
mod tests;
