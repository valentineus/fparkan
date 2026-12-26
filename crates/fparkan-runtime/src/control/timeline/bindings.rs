//! Control.dll owner-relative point and timeline indices during component load.

use super::new_track;
use crate::EffectiveControlDevice;
use fparkan_assets::{
    PreparedComponentControl, PreparedControlPoint, PreparedControlSupports,
    PreparedControlTimelineRow,
};
use fparkan_x87::control::pose::drive_selection::weights::initialize_transition_weights_1790;
use fparkan_x87::control::timeline::{initialize_tracks_219b0, TimelineBinding, TimelineError};
use fparkan_x87::X87Stack;
use std::sync::Arc;

/// A 0x0c-byte native CPT link. The source pointer is represented by its
/// component and CPT ordinal. The node ordinal belongs to the assembled mesh.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ControlPointLink {
    pub source: Option<(u32, u32)>,
    pub component_id: u32,
    pub node: u32,
}

impl ControlPointLink {
    /// Control.dll RVA 0xb210. A null source leaves the node at -1.
    fn new_b210(source: Option<(u32, u32, &PreparedControlPoint)>, component_id: u32) -> Self {
        Self {
            source: source.map(|(component, index, _)| (component, index)),
            component_id,
            node: source.map_or(u32::MAX, |(_, _, p)| p.raw_signed_field_04 as u32),
        }
    }

    pub fn resolve(
        self,
        components: &[Option<PreparedComponentControl>],
    ) -> Option<&PreparedControlPoint> {
        let (component, index) = self.source?;
        components
            .get(component as usize)?
            .as_ref()?
            .point_list
            .as_ref()?
            .points
            .get(index as usize)
    }
}

/// The owner binding's record pointer and two global CPT indices.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ControlBindingSource {
    pub component_index: u32,
    pub row_index: u32,
    pub points: [u32; 2],
}

impl ControlBindingSource {
    pub fn resolve(
        self,
        components: &[Option<PreparedComponentControl>],
    ) -> Option<&PreparedControlTimelineRow> {
        components
            .get(self.component_index as usize)?
            .as_ref()?
            .timeline_rows
            .get(self.row_index as usize)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeviceTimelineError {
    pub device_index: usize,
    pub source: TimelineError,
}

/// Control.dll owner +0x54, +0x5a0 and the physical device caches at +0x5c8
/// and +0x5d8.
/// Bindings and their sources share the same ordinal across all components.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OwnerTimeline {
    points: Vec<ControlPointLink>,
    pub(crate) bindings: Vec<TimelineBinding>,
    sources: Vec<ControlBindingSource>,
    turret: Option<usize>,
    secondary: Option<usize>,
    error: Option<DeviceTimelineError>,
    // The working matrix at +0x3a0 is read-only once the root is loaded.
    // Budget table snapshots share the allocation without copying its rows.
    drive_weights: Option<Arc<Vec<u32>>>,
}

impl OwnerTimeline {
    /// Incoming transition costs prepared on the Control owner at RVA 0x1790.
    pub fn prepared_drive_weights(&self) -> &[u32] {
        self.drive_weights
            .as_ref()
            .map_or(&[], |weights| weights.as_slice())
    }

    /// Control.dll RVA 0x8f57. Only the root CTLD supplies the owner matrix.
    pub(crate) fn prepare_drive_weights_8f57(
        &mut self,
        support: &PreparedControlSupports,
        stack: &mut X87Stack,
    ) -> Result<(), u32> {
        let count = u32::try_from(support.states().len()).map_err(|_| 0x1798u32)?;
        if count == 0 {
            return Ok(());
        }
        let authored = support.authored_transition_weights();
        let mut weights = Vec::new();
        weights
            .try_reserve_exact(authored.len())
            .map_err(|_| 0x16a6u32)?;
        weights.resize(authored.len(), 0);
        initialize_transition_weights_1790(
            count,
            |index| support.state(index).map(|record| &record.words),
            authored,
            &mut weights,
            stack,
        )
        .map_err(|error| error.rva)?;
        self.drive_weights = Some(Arc::new(weights));
        Ok(())
    }

    pub fn points(&self) -> &[ControlPointLink] {
        &self.points
    }

    /// Expose a broken reference at 0x219b0 even when other device queries
    /// (for example the budget) do not depend on animation bindings.
    pub fn bindings(&self) -> Result<&[TimelineBinding], DeviceTimelineError> {
        match self.error {
            Some(error) => Err(error),
            None => Ok(&self.bindings),
        }
    }

    pub fn source(&self, binding: u32) -> Option<ControlBindingSource> {
        self.sources.get(binding as usize).copied()
    }

    pub(in crate::control) fn physical_turret_5c8(&self) -> Option<u32> {
        self.turret.map(|physical| physical as u32)
    }

    pub(in crate::control) fn physical_secondary_5d8(&self) -> Option<u32> {
        self.secondary.map(|physical| physical as u32)
    }

    /// Control.dll RVA 0x8b10 up to 0x9036. The owner point count and
    /// binding count are sampled independently before adding each component.
    pub(crate) fn append_component_8b10(
        &mut self,
        component_index: usize,
        component_id: u32,
        mount: u32,
        first_node: Option<u32>,
        control: &PreparedComponentControl,
    ) -> u32 {
        let component_index = component_index as u32;
        let node_offset = if component_id != 0 && mount != u32::MAX {
            first_node.unwrap_or(u32::MAX).wrapping_sub(1)
        } else {
            0
        };
        let point_base = self.points.len() as u32;
        let binding_base = self.bindings.len() as u32;
        if mount != u32::MAX {
            if let Some(list) = &control.point_list {
                self.points.reserve(list.points.len());
                for (i, point) in list.points.iter().enumerate() {
                    let mut link = ControlPointLink::new_b210(
                        Some((component_index, i as u32, point)),
                        component_id,
                    );
                    if component_id != 0 {
                        link.node = if link.node == 0 {
                            mount
                        } else {
                            node_offset.wrapping_add(link.node)
                        };
                    }
                    self.points.push(link);
                }
            }
        }
        self.bindings.reserve(control.timeline_rows.len());
        self.sources.reserve(control.timeline_rows.len());
        for (i, row) in control.timeline_rows.iter().enumerate() {
            self.bindings.push(TimelineBinding {
                node: node_offset.wrapping_add(row.node_index as u32),
                binding_flags: row.flags,
                authored_flags: row.flags,
                initial: row.initial_blend.to_bits(),
                rate: row.raw_parameters[2],
            });
            self.sources.push(ControlBindingSource {
                component_index,
                row_index: i as u32,
                points: [row.raw_parameters[0], row.raw_parameters[1]].map(|slot| {
                    if slot == u32::MAX {
                        slot
                    } else {
                        slot.wrapping_add(point_base)
                    }
                }),
            });
        }
        binding_base
    }

    /// Control.dll RVA 0x8b10, 0x90b4..0x9190. Only new bindings with
    /// flag 8 append tracks, but initialization revisits every device.
    pub(crate) fn finish_component_8b10(
        &mut self,
        binding_base: u32,
        first_new_device: usize,
        devices: &mut [EffectiveControlDevice],
        stack: &mut X87Stack,
    ) {
        let appended = &devices[first_new_device..];
        if let Some(i) = appended.iter().rposition(|d| d.factory_tag == 1) {
            self.turret = Some(first_new_device + i);
        }
        if let Some(i) = appended.iter().rposition(|d| d.factory_tag == 17) {
            self.secondary = Some(first_new_device + i);
        }
        if let Some(i) = self.turret {
            for (j, binding) in self.bindings[binding_base as usize..].iter().enumerate() {
                if binding.binding_flags & 8 != 0 {
                    devices[i]
                        .timeline_tracks
                        .push(new_track(binding_base + j as u32));
                }
            }
        }
        if self.error.is_some() {
            return;
        }
        for (device_index, device) in devices.iter_mut().enumerate() {
            if let Err(source) =
                initialize_tracks_219b0(&self.bindings, &mut device.timeline_tracks, stack)
            {
                self.error = Some(DeviceTimelineError {
                    device_index,
                    source,
                });
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests;
