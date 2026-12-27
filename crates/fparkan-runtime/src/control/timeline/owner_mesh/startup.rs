//! Events at the boundary between the scene and its physical Control owner.

use super::{BodyOwner, OwnerMesh, OwnerTimeline};
pub use crate::control::pose_support::{
    activation::ActiveSupportContacts,
    activation_devices::{AttachmentDevicesHost, Tag9Receiver},
    body_attachment::{
        attach_body_31868, AttachmentSupportIo, BodyAttachmentHost, BodyAttachmentState,
        BodyAttachmentTables,
    },
    load_support_groups_8b10, AllocateReferences,
};
use crate::{
    EffectiveControlDevice, MissionAssets, MissionControlNodeProviderTableStatus,
    MissionObjectDraft, ObjectHandle,
};
use fparkan_assets::PreparedComponentControl;
use fparkan_msh::MshError;
use fparkan_x87::X87Stack;

/// The prefix present at the end of one Control +0x8b10 call. A later INTO
/// may replace a descriptor, or an EXTO may extend the same timeline.
pub struct ComponentPrefix<'a> {
    pub(crate) assets: &'a MissionAssets,
    pub(crate) controls: &'a [Option<PreparedComponentControl>],
    pub(crate) timeline: &'a mut OwnerTimeline,
    pub(crate) devices: &'a mut Vec<EffectiveControlDevice>,
    pub(crate) providers: &'a mut MissionControlNodeProviderTableStatus,
    pub(crate) stack: &'a mut X87Stack,
    pub(crate) body: &'a mut Option<Box<BodyOwner>>,
}

/// Installation point for the body owned by this physical Control object.
pub struct BodySlot<'a> {
    body: &'a mut Option<Box<BodyOwner>>,
}

impl BodySlot<'_> {
    /// Install the first body after its attachment succeeds.
    ///
    /// # Errors
    /// A second attachment reports the component and leaves the first body intact.
    pub fn install(&mut self, body: BodyOwner, component: u32) -> Result<(), MshError> {
        if self.body.is_some() {
            return Err(MshError::InvalidGeometry(format!(
                "Control.dll RVA 0x31868: body already installed at component {component}"
            )));
        }
        *self.body = Some(Box::new(body));
        Ok(())
    }
}

impl<'a> ComponentPrefix<'a> {
    /// Borrow the current scene inputs before delivering the mesh notification.
    pub fn mesh_inputs(&mut self) -> (&MissionAssets, &mut X87Stack) {
        (self.assets, self.stack)
    }

    /// Resolve the authored chassis for initial support and effect selection.
    pub fn root_control(&self) -> Option<&'a PreparedComponentControl> {
        self.controls.first()?.as_ref()
    }

    /// Reborrow the loader's physical storage for Control +0x31868. The
    /// caller builds its scene host on this very stack, with the positive
    /// event clock supplied by the scene.
    pub fn into_body(self) -> Result<(BodyAttachmentTables<'a>, &'a mut X87Stack), MshError> {
        let (tables, stack, _) = self.into_body_with_slot()?;
        Ok((tables, stack))
    }

    /// Borrow the attachment inputs and the owner’s body installation point.
    ///
    /// # Errors
    /// The physical provider table must be available and fit the native count.
    pub fn into_body_with_slot(
        self,
    ) -> Result<(BodyAttachmentTables<'a>, &'a mut X87Stack, BodySlot<'a>), MshError> {
        let MissionControlNodeProviderTableStatus::Available(providers) = self.providers else {
            return Err(MshError::InvalidGeometry(
                "Control.dll RVA 0x9ee0: missing physical provider table".into(),
            ));
        };
        let physical_provider_count = u32::try_from(providers.len()).map_err(|_| {
            MshError::InvalidGeometry(
                "Control.dll RVA 0x9ee0: provider count exceeds the native range".into(),
            )
        })?;
        Ok((
            BodyAttachmentTables {
                assets: self.assets,
                controls: self.controls,
                devices: self.devices,
                timeline: self.timeline,
                physical_provider_count,
                providers,
            },
            self.stack,
            BodySlot { body: self.body },
        ))
    }
}

/// The caller owns the scene inputs, including object identities and clocks.
/// A projection of the device table alone has no scene receiver.
pub trait SceneAssembly: Tag9Receiver {
    fn begin_owner(
        &mut self,
        index: usize,
        handle: ObjectHandle,
        draft: &MissionObjectDraft,
        terrain: &crate::TerrainWorld,
        assets: &MissionAssets,
    ) -> bool;

    /// AniMesh +0x7266 runs after appending the EXTO nodes and before
    /// Control +0x903c can bind the new component to existing devices.
    fn exto_added(
        &mut self,
        mesh: &mut OwnerMesh,
        assets: &MissionAssets,
        component: u32,
        stack: &mut X87Stack,
    ) -> Result<(), MshError>;

    /// The first call supplies the root at event 4. Later calls can attach
    /// a child camera before the next EXTO's mesh notifications.
    fn devices_ready(
        &mut self,
        mesh: &mut OwnerMesh,
        component: u32,
        prefix: ComponentPrefix<'_>,
    ) -> Result<(), MshError>;
}

#[cfg(test)]
pub(crate) mod replay;
