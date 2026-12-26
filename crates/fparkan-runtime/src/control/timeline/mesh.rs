//! Control's owner table and AniMesh share global node ordinals at +0x903c.

use super::{DeviceTimelineError, OwnerTimeline};
use crate::EffectiveControlDevice;
use fparkan_assets::PreparedComponentControl;
use fparkan_msh::{
    animesh_pose::{cache::PoseMatrixMesh, set_node_endpoints_56c0, set_node_sample_5630},
    change_node_flags_5500, MshError,
};
use fparkan_x87::{
    control::timeline::{
        initialize_tracks_219b0,
        mesh_setup::{setup_mesh_9950, MeshSetupError, MeshSetupHost},
        TimelineBinding,
    },
    X87Stack,
};

/// Failure at a concrete provider entry during owner mesh setup.
#[derive(Debug)]
pub enum SetupFailure {
    MissingNode { rva: u32, node: u32 },
    Visibility(std::collections::TryReserveError),
    Phase(MshError),
    Tracks(DeviceTimelineError),
}

struct Setup<'owner, 'mesh> {
    timeline: &'owner mut OwnerTimeline,
    devices: &'owner mut [EffectiveControlDevice],
    controls: &'owner [Option<PreparedComponentControl>],
    mesh: PoseMatrixMesh<'mesh>,
}

impl OwnerTimeline {
    /// Control.dll RVA 0x9950, called at 0x903c before installing the new
    /// devices. Only the provider fields are borrowed. The authored CTL rows
    /// and the key buffers remain in the prepared assets.
    ///
    /// # Errors
    /// Stops at the first broken link or provider failure. Earlier writes
    /// belong to the live nodes, bindings and device tracks.
    pub fn setup_mesh_9950(
        &mut self,
        devices: &mut [EffectiveControlDevice],
        controls: &[Option<PreparedComponentControl>],
        mesh: PoseMatrixMesh<'_>,
        stack: &mut X87Stack,
    ) -> Result<u32, MeshSetupError<SetupFailure>> {
        setup_mesh_9950(
            &mut Setup {
                timeline: self,
                devices,
                controls,
                mesh,
            },
            stack,
        )
    }
}

impl MeshSetupHost for Setup<'_, '_> {
    type Binding = u32;
    type Error = SetupFailure;

    fn binding_count(&self) -> u32 {
        self.timeline.bindings.len() as u32
    }

    fn binding_at(&self, index: u32) -> Option<(u32, &TimelineBinding)> {
        self.binding(index).map(|row| (index, row))
    }

    fn endpoints(&self, index: u32) -> Option<[u32; 2]> {
        let row = self.timeline.source(index)?.resolve(self.controls)?;
        Some([row.frame_a.to_bits(), row.frame_b.to_bits()])
    }

    fn binding(&self, index: u32) -> Option<&TimelineBinding> {
        self.timeline.bindings.get(index as usize)
    }

    fn binding_mut(&mut self, index: u32) -> Option<&mut TimelineBinding> {
        self.timeline.bindings.get_mut(index as usize)
    }

    fn set_node_flags(
        &mut self,
        node: u32,
        mode: u32,
        mask: u32,
        _: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        let mesh = &mut self.mesh;
        if node as usize >= mesh.properties.len() || mesh.properties.len() != mesh.caches.len() {
            return Err(SetupFailure::MissingNode { rva: 0x5500, node });
        }
        change_node_flags_5500(
            mesh.properties,
            mesh.caches,
            mesh.interpolation,
            mesh.visible,
            node as usize,
            mode,
            mask,
        )
        .map(|_| ())
        .map_err(SetupFailure::Visibility)
    }

    fn set_node_endpoints(
        &mut self,
        node: u32,
        endpoints: [[u32; 2]; 2],
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        let mesh = &mut self.mesh;
        set_node_endpoints_56c0(
            mesh.interpolation,
            mesh.caches,
            mesh.phases,
            stack,
            node,
            endpoints,
        )
        .map(|_| ())
        .map_err(SetupFailure::Phase)
    }

    fn set_node_sample(
        &mut self,
        node: u32,
        phase: u32,
        weight: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        let mesh = &mut self.mesh;
        set_node_sample_5630(
            mesh.interpolation,
            mesh.caches,
            mesh.phases,
            stack,
            node,
            phase,
            weight,
        )
        .map(|_| ())
        .map_err(SetupFailure::Phase)
    }

    fn node_flags(&mut self, node: u32, _: &mut X87Stack) -> Result<u32, Self::Error> {
        let index = node as usize;
        let mesh = &self.mesh;
        let (props, cache) = mesh
            .properties
            .get(index)
            .zip(mesh.caches.get(index))
            .ok_or(SetupFailure::MissingNode { rva: 0x54e0, node })?;
        Ok(props.node_flags_54e0(cache))
    }

    fn device_count(&self) -> u32 {
        self.devices.len() as u32
    }

    fn initialize_device(&mut self, index: u32, stack: &mut X87Stack) -> Result<(), Self::Error> {
        let device_index = index as usize;
        let tracks = &mut self.devices[device_index].timeline_tracks;
        initialize_tracks_219b0(&self.timeline.bindings, tracks, stack).map_err(|source| {
            SetupFailure::Tracks(DeviceTimelineError {
                device_index,
                source,
            })
        })
    }
}

#[cfg(test)]
mod tests;
