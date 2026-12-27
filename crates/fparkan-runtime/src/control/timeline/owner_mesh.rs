//! Mesh ownership during the class-4 Control component load.

pub(crate) mod bounds;
pub mod effects;
pub mod events;
pub(crate) mod matrix;
mod scan;
pub mod startup;

use super::{mesh::SetupFailure, OwnerTimeline};
pub use crate::control::pose_support::body_attachment::BodyOwner;
pub(crate) use crate::control::pose_support::body_attachment::{
    BodyProfileBinding, BodyProfileWords,
};
use crate::{EffectiveControlDevice, Engine, MissionAssets, ObjectHandle};
use fparkan_assets::{PreparedComponentControl, PreparedModel, PreparedVisual};
use fparkan_msh::animesh_scene::setter::SceneArithmetic;
use fparkan_msh::{
    animesh_pose::assembly::OwnedPoseMesh, animesh_scene::bounds::MeshBounds, MshError,
};
use fparkan_x87::{control::timeline::mesh_setup::MeshSetupError, X87Stack};

/// The model references follow native component IDs, including gaps for INTO.
/// One object owns the mutable nodes. Mission assets retain the key streams.
#[derive(Default)]
pub struct OwnerMesh {
    pub(crate) pose: OwnedPoseMesh,
    // Mission models are append-only. Resolve each asset ID once on attachment.
    models: Vec<Option<usize>>,
    parts: Vec<bounds::BoundsPart>,
    bounds: Option<MeshBounds>,
    filtered_ready: bool,
    changed: Vec<u32>,
}

/// First unresolved provider at the physical mesh-loading boundary.
#[derive(Debug)]
pub enum OwnerMeshError {
    /// AniMesh +0xa460 requires a resolved model for the root and every EXTO.
    Model { component: u32 },
    /// An EXTO must attach to an existing global node.
    Mount { component: u32, node: Option<u32> },
    /// The AniMesh node constructor rejected the model.
    Assembly { component: u32, source: MshError },
    /// The CTL bindings are loaded but their mesh callback failed.
    Setup {
        component: u32,
        source: MeshSetupError<SetupFailure>,
    },
}

/// The physical state belonging to one live Control object generation.
pub(crate) struct PhysicalOwner {
    pub(crate) mesh: OwnerMesh,
    pub(crate) body: Option<Box<BodyOwner>>,
    pub(crate) profile_binding: BodyProfileBinding,
    pub(crate) damage: crate::node_stage::update::OwnerDamageState,
}

impl Default for PhysicalOwner {
    fn default() -> Self {
        Self {
            mesh: OwnerMesh::default(),
            body: None,
            profile_binding: BodyProfileBinding::default(),
            damage: crate::node_stage::update::OwnerDamageState::new(),
        }
    }
}

pub(crate) type MeshLoad = Result<PhysicalOwner, OwnerMeshError>;

struct OwnerAccess<'a, N: matrix::PoseEvents + ?Sized> {
    matrix: matrix::MatrixAccess<'a, N>,
    parts: &'a [bounds::BoundsPart],
    filtered_ready: &'a mut bool,
}

/// The device projection is also used without a renderer or a physical mesh.
/// A failed mesh keeps its first error while the device table is finalized.
pub(crate) fn load_step(
    slot: Option<&mut MeshLoad>,
    step: impl FnOnce(&mut PhysicalOwner) -> Result<(), OwnerMeshError>,
) {
    let Some(slot) = slot else { return };
    if let Ok(owner) = slot {
        if let Err(error) = step(owner) {
            *slot = Err(error);
        }
    }
}

impl OwnerMesh {
    /// Resolve the source model of a native component, independently of any
    /// later descriptor override on its devices.
    pub fn model<'a>(
        &self,
        assets: &'a MissionAssets,
        component: u32,
    ) -> Option<&'a PreparedModel> {
        assets.models.get((*self.models.get(component as usize)?)?)
    }

    /// The mission model indices in Control order. INTO entries have no nodes.
    pub fn model_indices(&self) -> &[Option<usize>] {
        &self.models
    }

    /// The mesh after component construction and the applicable CTL callbacks.
    pub fn pose(&self) -> &OwnedPoseMesh {
        &self.pose
    }

    /// AniMesh +0x6fc0, event 0x15. A scene notification at +0x72bd
    /// publishes selector 2 to the same root that the bounds prepass reads.
    /// The getter receives the scene stored on the mesh, not the sender.
    pub fn scene_changed(
        &mut self,
        kind: u32,
        stored_scene: Option<u32>,
        getter: impl FnOnce(u32, u32) -> Result<[u32; 16], MshError>,
    ) -> Result<(), MshError> {
        let pose = self.pose.view();
        fparkan_msh::animesh_scene::mesh_scene_changed_72bd(
            kind,
            stored_scene,
            pose.root_world,
            pose.world_dirty,
            getter,
        )
    }

    /// Read a matrix at an address already resolved on this node table.
    pub fn read_node_matrix_address_5320(&self, address: u32) -> Option<&[u32; 16]> {
        self.pose.matrix_at_offset_5320(address)
    }

    /// Borrow the actual A460 receiver. A provider can refresh the cache and
    /// re-enter scene callbacks between obtaining a matrix address and using it.
    pub(crate) fn matrix_access<'a, N: matrix::PoseEvents + ?Sized>(
        &'a mut self,
        assets: &'a MissionAssets,
        sample_scale: u32,
        events: &'a mut N,
    ) -> Result<matrix::MatrixAccess<'a, N>, MshError> {
        Ok(self.access(assets, sample_scale, events)?.matrix)
    }

    fn access<'a, N: matrix::PoseEvents + ?Sized>(
        &'a mut self,
        assets: &'a MissionAssets,
        sample_scale: u32,
        events: &'a mut N,
    ) -> Result<OwnerAccess<'a, N>, MshError> {
        let matrix = matrix::MatrixAccess {
            mesh: self.pose.view(),
            assets,
            models: &self.models,
            changed: &mut self.changed,
            bounds: self.bounds.as_mut().ok_or_else(|| {
                MshError::InvalidGeometry("AniMesh.dll RVA 0xa460: missing root bounds".into())
            })?,
            events,
            sample_scale,
        };
        Ok(OwnerAccess {
            matrix,
            parts: &self.parts,
            filtered_ready: &mut self.filtered_ready,
        })
    }

    // AniMesh.dll RVA 0x9510. The initial call is made from event 4
    // (+0x70bd). Subsequent EXTO calls share this pose and its dirty bytes.
    pub fn update_bounds_9510<N: bounds::BoundsEvents + ?Sized>(
        &mut self,
        assets: &MissionAssets,
        sample_scale: u32,
        events: &mut N,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        let mut access = self.access(assets, sample_scale, events)?;
        bounds::BoundsAccess::new(&mut access.matrix, access.parts, access.filtered_ready)
            .update(arithmetic)
    }

    // AniMesh.dll RVA 0xa460. Resolve a mount through the already assembled
    // mesh. An INTO component can replace a descriptor but cannot supply the
    // mounting node's original Res10 name.
    pub(crate) fn append(
        &mut self,
        assets: &MissionAssets,
        visual: Option<&PreparedVisual>,
        component: u32,
        mount: Option<u32>,
    ) -> Result<(), OwnerMeshError> {
        let missing = || OwnerMeshError::Model { component };
        let id = visual.and_then(|v| v.model_id).ok_or_else(missing)?;
        let (model_index, model) = assets
            .models
            .iter()
            .enumerate()
            .find(|(_, model)| model.id == id)
            .ok_or_else(missing)?;
        let first_node = self.pose.view().matrices.len() as u32;
        let (mount, name) = if component == 0 {
            (0, None)
        } else {
            let invalid = || OwnerMeshError::Mount {
                component,
                node: mount,
            };
            let ordinal = mount.ok_or_else(invalid)?;
            let (parent, authored) = {
                let view = self.pose.view();
                let node = view.matrices.get(ordinal as usize).ok_or_else(invalid)?;
                (node.component, node.authored_node)
            };
            let owner = self.model(assets, parent).ok_or_else(invalid)?;
            let name = owner
                .validated
                .node_names
                .as_ref()
                .and_then(|names| names.get(authored as usize))
                .and_then(Option::as_deref);
            (ordinal, name)
        };
        let assembly = |source| OwnerMeshError::Assembly { component, source };
        self.pose
            .append_pose_0a460(&model.validated, component, mount, name)
            .map_err(assembly)?;
        if component == 0 {
            self.bounds = Some(bounds::initial_bounds(model).map_err(assembly)?);
        } else {
            self.bounds.as_mut().ok_or_else(missing)?.dirty = 1;
        }
        self.parts.push(bounds::BoundsPart {
            component,
            node: (component != 0).then_some(first_node),
        });
        self.changed.resize(self.pose.view().matrices.len(), 0);
        self.models.resize(component as usize + 1, None);
        self.models[component as usize] = Some(model_index);
        Ok(())
    }

    // Control.dll RVA 0x903c. Only the devices that existed when the
    // component was entered participate in this call.
    pub(crate) fn bind(
        &mut self,
        component: u32,
        timeline: &mut OwnerTimeline,
        devices: &mut [EffectiveControlDevice],
        controls: &[Option<PreparedComponentControl>],
        stack: &mut X87Stack,
    ) -> Result<u32, OwnerMeshError> {
        timeline
            .setup_mesh_9950(devices, controls, self.pose.view(), stack)
            .map_err(|source| OwnerMeshError::Setup { component, source })
    }
}

/// The original class-4 owner's mesh or the first failed component.
/// A retired handle cannot access another generation in the same world slot.
pub fn loaded_owner_mesh(
    engine: &Engine,
    handle: ObjectHandle,
) -> Option<Result<&OwnerMesh, &OwnerMeshError>> {
    fparkan_world::transform_state(&engine.world, handle).ok()?;
    engine
        .loaded
        .as_ref()?
        .control_meshes
        .get(&handle)
        .map(|result| result.as_ref().map(|owner| &owner.mesh))
}

/// Borrow the mesh and body of the exact live object generation together.
pub fn loaded_owner_body_mut(
    engine: &mut Engine,
    handle: ObjectHandle,
) -> Option<(&mut OwnerMesh, &mut BodyOwner)> {
    fparkan_world::transform_state(&engine.world, handle).ok()?;
    let owner = engine
        .loaded
        .as_mut()?
        .control_meshes
        .get_mut(&handle)?
        .as_mut()
        .ok()?;
    Some((&mut owner.mesh, owner.body.as_deref_mut()?))
}

/// Borrow the mesh, body and canonical profile of the same live generation.
/// The profile is returned even when its load or Fca0 projection failed.
/// A consumer of either projection must check that projection separately.
pub fn loaded_owner_body_profile_mut(
    engine: &mut Engine,
    handle: ObjectHandle,
) -> Option<(
    &mut OwnerMesh,
    &mut BodyOwner,
    &mut crate::MissionControlOwnerProfile,
)> {
    fparkan_world::transform_state(&engine.world, handle).ok()?;
    let mission = engine.loaded.as_mut()?;
    let owner = mission.control_meshes.get_mut(&handle)?.as_mut().ok()?;
    if !owner.profile_binding.is_owner_profile() {
        return None;
    }
    let body = owner.body.as_deref_mut()?;
    let profile = mission
        .control_device_tables
        .iter_mut()
        .find(|table| table.handle == handle)?
        .owner_profile
        .as_mut()?;
    Some((&mut owner.mesh, body, profile))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_mesh_does_not_receive_later_callbacks() {
        load_step(None, |_| panic!("absent mesh"));
        let mut mesh = Ok(PhysicalOwner::default());
        load_step(Some(&mut mesh), |_| {
            Err(OwnerMeshError::Model { component: 2 })
        });
        load_step(Some(&mut mesh), |_| panic!("failed mesh"));
        assert!(matches!(mesh, Err(OwnerMeshError::Model { component: 2 })));
    }
}

#[cfg(test)]
mod impact;
