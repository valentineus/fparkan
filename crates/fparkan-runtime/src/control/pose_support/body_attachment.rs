//! Control's positive event-4 path for an attached AniMesh body.

use super::{
    activation::{apply_mesh_scale_09ee0, copy_active_support_3192c, ActiveSupportContacts},
    activation_devices::{attach_devices_2dc20, AttachmentDevicesHost},
    AllocateReferences, PoseSupport,
};
use crate::{
    control::timeline::{
        owner_mesh::{matrix::PoseEvents, OwnerMesh},
        OwnerTimeline,
    },
    EffectiveControlDevice, MissionAssets, MissionControlNodeProviderRow,
};
use fparkan_assets::PreparedComponentControl;
use fparkan_msh::{animesh_scene::setter::SceneArithmetic, MshError};
use fparkan_x87::{
    control::pose::{
        activation::{ActivationAllocator, ActivationHistory, ActivationScale},
        body_step::BodyStepState,
        clock::{
            attach_body_clocks_318d9, begin_body_attachment_31868, seed_device_clocks_2dbd0,
            BodyClock,
        },
        supports::{update_supports_19df0, SupportScratch, SupportState},
    },
    X87Stack,
};
use std::num::NonZeroU32;

/// Physical owner storage as of the positive event-4 call. The owner keeps
/// this state across subsequent calls.
pub struct BodyAttachmentState<'a> {
    pub clock: &'a mut BodyClock,
    pub body: &'a mut BodyStepState,
    pub scale: &'a mut ActivationScale,
    pub history: &'a mut ActivationHistory<ActiveSupportContacts>,
    pub support: &'a mut SupportState,
}

/// Mutable physical Control body state retained by its mesh owner.
#[cfg_attr(test, derive(Clone, Debug, PartialEq, Eq))]
pub struct BodyOwner {
    pub(crate) clock: BodyClock,
    pub(crate) body: BodyStepState,
    pub(crate) scale: ActivationScale,
    pub(crate) history: ActivationHistory<ActiveSupportContacts>,
    pub(crate) support: SupportState,
}

/// Addresses within the profile of this same physical owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BodyProfileWords {
    Original,
    Current,
}

/// The two independently stored pointers at body +0x1ac and +0x1b0.
/// Their targets are resolved against the owning object's canonical profile.
#[derive(Default)]
pub(crate) struct BodyProfileBinding {
    base: Option<BodyProfileWords>,
    active: Option<BodyProfileWords>,
}

impl BodyProfileBinding {
    /// Control.dll RVA 0x143e0 stores both pointer arguments in order.
    pub(crate) fn bind_143e0(
        &mut self,
        base: Option<BodyProfileWords>,
        active: Option<BodyProfileWords>,
    ) {
        self.base = base;
        self.active = active;
    }

    pub(crate) fn is_owner_profile(&self) -> bool {
        self.base == Some(BodyProfileWords::Original)
            && self.active == Some(BodyProfileWords::Current)
    }
}

impl BodyOwner {
    /// Construct physical body storage from its five independently owned parts.
    pub fn new(
        clock: BodyClock,
        body: BodyStepState,
        scale: ActivationScale,
        history: ActivationHistory<ActiveSupportContacts>,
        support: SupportState,
    ) -> Self {
        Self {
            clock,
            body,
            scale,
            history,
            support,
        }
    }

    pub fn borrow(&mut self) -> BodyAttachmentState<'_> {
        BodyAttachmentState {
            clock: &mut self.clock,
            body: &mut self.body,
            scale: &mut self.scale,
            history: &mut self.history,
            support: &mut self.support,
        }
    }
}

/// The prefix visible to a positive event 4 at the physical owner.
/// Constructed by the component loader after all of this component's devices.
pub struct BodyAttachmentTables<'a> {
    pub(crate) assets: &'a MissionAssets,
    pub(crate) controls: &'a [Option<PreparedComponentControl>],
    pub(crate) timeline: &'a mut OwnerTimeline,
    pub(crate) devices: &'a mut Vec<EffectiveControlDevice>,
    pub(crate) providers: &'a mut [MissionControlNodeProviderRow],
    pub(crate) physical_provider_count: u32,
}

/// The actual stack scratch and allocation provider for 0x19df0. Matrix
/// notifications and support lookups use the same scene arithmetic.
pub struct AttachmentSupportIo<'a> {
    pub sample_scale: u32,
    pub scratch: SupportScratch,
    pub arithmetic: SceneArithmetic<'a>,
    pub events: &'a mut dyn PoseEvents,
    pub allocate_references: &'a mut AllocateReferences<'a>,
}

pub trait BodyAttachmentHost:
    AttachmentDevicesHost + ActivationAllocator<Error = MshError>
{
    /// Reborrow the x87 stack shared with the scene and effect callbacks.
    fn stack(&mut self) -> &mut X87Stack;

    /// Borrow the live slot returned by scene selector 2 after any lazy refresh.
    fn scene_world_2470(&mut self) -> Result<&[u32; 16], MshError>;

    /// Resolve the current 0x19df0 inputs, including the caller's scratch.
    fn support_io_19df0(&mut self) -> Result<AttachmentSupportIo<'_>, MshError>;

    /// The first-attachment initial effect group selected at owner +0x4dc.
    fn play_initial_effects_2800(
        &mut self,
        mesh: &mut OwnerMesh,
        devices: &mut [EffectiveControlDevice],
    ) -> Result<(), MshError>;

    /// The class-10 alignment callback after the initial action block.
    fn align_body_18800(
        &mut self,
        mesh: &mut OwnerMesh,
        body: &mut BodyStepState,
    ) -> Result<(), MshError>;

    /// Send flags to owner +0x34 slot +0x14 if that interface is present.
    fn publish_flags_319b2(&mut self, flags: u32) -> Result<(), MshError>;
}

pub(super) fn apply_active_words(body: &mut BodyStepState, words: &[u32; 39]) {
    body.phase.pose.flags = words[1];
    body.selectors = words[2];
    body.mesh_rotation_first.copy_from_slice(&words[3..5]);
    body.mesh_rotation_second.copy_from_slice(&words[5..7]);
    body.blend = words[7];
    body.elapsed = words[8];
    body.lower.copy_from_slice(&words[9..12]);
    body.upper.copy_from_slice(&words[12..15]);
    body.first_direction.copy_from_slice(&words[22..25]);
    body.first_duration = words[25];
    body.phase.pose.old_pivot.copy_from_slice(&words[26..29]);
    body.second_direction.copy_from_slice(&words[29..32]);
    body.second_duration = words[32];
    body.phase.pose.new_pivot.copy_from_slice(&words[33..36]);
}

/// Control.dll RVA 0x31868 through the positive event-4 return. OwnedPoseMesh,
/// physical devices and scene services already belong to the selected owner.
/// The three body matrices are written directly from the one returned scene
/// slot. State selection precedes support rebuilding on the first attachment.
///
/// # Errors
/// A missing receiver, allocation, or unresolved callback is propagated at
/// its native boundary. State and callback effects before that point survive.
pub fn attach_body_31868(
    owner: &mut OwnerMesh,
    state: BodyAttachmentState<'_>,
    tables: BodyAttachmentTables<'_>,
    game_time: NonZeroU32,
    host: &mut impl BodyAttachmentHost,
) -> Result<(), MshError> {
    let initialize = begin_body_attachment_31868(state.clock, state.body.owner_mode, host.stack());
    let matrix = host.scene_world_2470()?;
    state.body.phase.pose.published = *matrix;
    state.body.phase.pose.base = *matrix;
    state.body.phase.pose.prior = *matrix;

    let adjusted = attach_body_clocks_318d9(state.clock, state.body, game_time, host.stack());
    for device in tables.devices.iter_mut() {
        seed_device_clocks_2dbd0(
            std::slice::from_mut(&mut device.timeline_schedule.clock),
            adjusted,
            host.stack(),
        );
    }
    attach_devices_2dc20(tables.devices, host)?;
    apply_mesh_scale_09ee0(
        state.scale,
        state.support,
        owner.pose(),
        tables.physical_provider_count,
        tables.providers,
        host.stack(),
    )
    .map_err(|error| MshError::InvalidGeometry(format!("Control.dll RVA 0x9ee0: {error:?}")))?;

    if initialize {
        copy_active_support_3192c(state.history, state.support, host).map_err(|error| {
            MshError::InvalidGeometry(format!("Control.dll RVA 0x3192c: {error:?}"))
        })?;
        apply_active_words(state.body, &state.history.current.words);
    }
    {
        let io = host.support_io_19df0()?;
        let mut matrix = owner.matrix_access(tables.assets, io.sample_scale, io.events)?;
        let mut supports = PoseSupport {
            matrix: &mut matrix,
            timeline: tables.timeline,
            controls: tables.controls,
            allocate_references: io.allocate_references,
        };
        update_supports_19df0(
            state.support,
            &io.scratch,
            io.arithmetic.stack,
            io.arithmetic.mxcsr,
            io.arithmetic.cell,
            &mut supports,
        )
        .map_err(|error| {
            MshError::InvalidGeometry(format!("Control.dll RVA 0x19df0: {error:?}"))
        })?;
    }
    if initialize {
        tables
            .timeline
            .setup_mesh_9950(
                tables.devices,
                tables.controls,
                owner.pose.view(),
                host.stack(),
            )
            .map_err(|error| {
                MshError::InvalidGeometry(format!("Control.dll RVA 0x9950: {error:?}"))
            })?;
        host.play_initial_effects_2800(owner, tables.devices)?;
    }
    if state.body.owner_mode == 10 {
        host.align_body_18800(owner, state.body)?;
    }
    host.publish_flags_319b2(state.body.phase.pose.flags)
}

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
mod profile_binding_tests;
