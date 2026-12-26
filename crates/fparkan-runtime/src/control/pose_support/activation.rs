//! Runtime providers for Control's first active support state.

use crate::MissionControlNodeProviderRow;
use fparkan_assets::PreparedControlSupports;
use fparkan_msh::animesh_pose::assembly::OwnedPoseMesh;
use fparkan_x87::{
    control::pose::{
        activation::{
            append_activation_3192c, fallback_activation_words_01220, update_activation_scale_9ee0,
            ActivationAllocator, ActivationError, ActivationHistory, ActivationHost,
            ActivationPhysical, ActivationRecord, ActivationScale,
        },
        supports::{SupportMember, SupportState},
    },
    X87Stack,
};
use std::convert::Infallible;

impl ActivationPhysical for MissionControlNodeProviderRow {
    fn scaled_amounts(&mut self) -> (&mut u32, &mut u32) {
        (
            &mut self.current_amount_bits,
            &mut self.processed_amount_bits,
        )
    }
}

struct MeshScale<'a>(&'a OwnedPoseMesh);

impl ActivationHost for MeshScale<'_> {
    type Error = Infallible;

    // AniMesh.dll RVA 0x14750, IID 18 slot 0x38.
    fn fetch_scale(&mut self, out: &mut [u32; 3], _: &mut X87Stack) -> Result<(), Infallible> {
        *out = self.0.scale_words().1;
        Ok(())
    }
}

/// Control.dll RVA 0x9ee0. Reuse the owner's physical provider rows and expose
/// the scale stored by AniMesh even when its enable byte is zero.
///
/// # Errors
/// The native physical count must have a corresponding loaded row whenever
/// the product ratio causes the original to touch that row.
pub(crate) fn apply_mesh_scale_09ee0(
    scale: &mut ActivationScale,
    support: &mut SupportState,
    mesh: &OwnedPoseMesh,
    physical_count: u32,
    rows: &mut [MissionControlNodeProviderRow],
    stack: &mut X87Stack,
) -> Result<(), ActivationError<Infallible>> {
    let result =
        update_activation_scale_9ee0(scale, physical_count, rows, stack, &mut MeshScale(mesh));
    support.scale = scale.scale;
    result
}

/// Owner +0x19c, copied as the selected state's last word. The active state
/// sees later writes to the same contact table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveSupportContacts {
    Group(u32),
    Raw(u32),
}

impl ActiveSupportContacts {
    pub fn rows(self, support: &SupportState) -> Option<&[SupportMember]> {
        match self {
            Self::Group(index) => support
                .groups
                .get(index as usize)
                .map(|group| group.members.as_slice()),
            Self::Raw(_) => None,
        }
    }
}

/// Control.dll RVAs 0x3192c..0x3197e. After the first-attachment clock check,
/// append the state index and copy the selected record before calling 0x19df0.
/// The source records share the live per-group results and contact rows.
///
/// # Errors
/// Reports inconsistencies between the owner's CTLD resource and physical
/// table, and propagates allocation errors from the caller.
pub(crate) fn copy_active_support_3192c<H: ActivationAllocator>(
    history: &mut ActivationHistory<ActiveSupportContacts>,
    support: &SupportState,
    authored: Option<&PreparedControlSupports>,
    allocator: &mut H,
) -> Result<(), ActivationError<H::Error>> {
    history.physical_count = support.physical_group_count;
    append_activation_3192c(history, allocator, |selection| {
        let (mut words, group, contacts) = if let Some(index) = selection {
            let authored = authored?.state(index)?;
            let group = support.groups.get(index as usize)?;
            let contacts = if support.contact_count != 0 {
                ActiveSupportContacts::Group(index)
            } else {
                ActiveSupportContacts::Raw(authored.empty_contact_word?)
            };
            (authored.words, group, contacts)
        } else {
            (
                fallback_activation_words_01220(),
                &support.fallback,
                ActiveSupportContacts::Raw(0),
            )
        };
        words[0x58 / 4..0x90 / 4].copy_from_slice(&group.result);
        Some(ActivationRecord { words, contacts })
    })
}

#[cfg(test)]
mod tests;
