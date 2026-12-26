//! World3D's shared manual profiles and the owner handoff at F100.

use crate::input::{
    manual_axis::{ManualAxisManager, ManualAxisOverride},
    manual_keyboard::owner::{
        clear_owner_pose,
        gates::{ManualOwnerGateError, ManualOwnerProfileTokens},
        reset_manual_owner_eb70, ManualOwnerContext, ManualOwnerDevice, ManualOwnerRows,
    },
};

use super::ManualProfileTable;

mod frame;

pub use frame::{
    manual_profile_frame_f100, ManualProfileCommandHost, ManualProfileFrame,
    ManualProfileFrameError,
};

#[derive(Default)]
pub struct ManualProfileCache {
    profiles: Vec<ManualProfileTable>,
}

impl ManualProfileCache {
    pub fn profile(&self, id: i32) -> Option<&ManualProfileTable> {
        self.profiles.get(usize::try_from(id).ok()?)
    }

    pub fn profile_mut(&mut self, id: i32) -> Option<&mut ManualProfileTable> {
        self.profiles.get_mut(usize::try_from(id).ok()?)
    }
}

impl ManualOwnerRows for ManualProfileCache {
    fn visit_pending(
        &mut self,
        profile: i32,
        device: ManualOwnerDevice,
        visit: &mut dyn FnMut(&mut u32),
    ) -> bool {
        let Some(table) = self.profile_mut(profile) else {
            return false;
        };
        table.visit_pending(device, visit);
        true
    }
}

impl ManualOwnerProfileTokens for ManualProfileCache {
    fn store_owner_token(&mut self, profile: i32, token: u32) -> bool {
        let Some(table) = self.profile_mut(profile) else {
            return false;
        };
        table.set_owner_token(token);
        true
    }
}

/// World3D.dll RVA 0xb3e0. Bind the MAN owner's TBL. The load callback is
/// the B4D0 call, including any file errors reported to its caller.
pub fn bind_manual_profile_b3e0<E>(
    context: &mut ManualOwnerContext<'_, ManualProfileCache>,
    table_name: Option<&[u8]>,
    owner_token: u32,
    axis: &mut ManualAxisManager,
    load: impl FnOnce(&[u8], &mut ManualProfileTable) -> Result<(), E>,
) -> Result<(), E> {
    let Some(name) = table_name else {
        return Ok(());
    };
    let name = name.split(|&byte| byte == 0).next().unwrap_or_default();
    let name = if name.is_empty() { b"M1.TBL" } else { name };
    if let Some(id) = context
        .rows
        .profiles
        .iter()
        .position(|table| table.name_matches(name))
    {
        context.owner.profile_id = id as i32;
        return Ok(());
    }

    let mut table = ManualProfileTable::default();
    load(name, &mut table)?;
    table.set_owner_token(owner_token);
    clear_owner_pose(&mut context.owner.flags);
    context.world.shared_input_words = [0; 3];
    *axis = ManualAxisManager {
        command_19_20: ManualAxisOverride {
            enabled: 0,
            baseline: 0,
            magnitude: 0x3f80_0000,
            duration: 0,
        },
        command_4: ManualAxisOverride {
            enabled: 0,
            baseline: 0,
            magnitude: 0x3f33_3333,
            duration: 0,
        },
    };
    context.owner.profile_id = context.rows.profiles.len() as i32;
    context.rows.profiles.push(table);
    Ok(())
}

/// World3D.dll RVA 0xf100..0xf15a. Adopt the active owner token before
/// running the cadence and modifiers. A negative profile returns early.
pub fn prepare_manual_profile_f100(
    context: &mut ManualOwnerContext<'_, ManualProfileCache>,
    owner_token: u32,
) -> Result<bool, ManualOwnerGateError> {
    let profile = context.owner.profile_id;
    if profile < 0 {
        return Ok(false);
    }
    let Some(table) = context.rows.profile_mut(profile) else {
        return Err(ManualOwnerGateError::MissingTokenProfile { profile });
    };
    if table.owner_token() != owner_token {
        clear_owner_pose(&mut context.owner.flags);
        table.set_owner_token(owner_token);
        reset_manual_owner_eb70(context).map_err(ManualOwnerGateError::Reset)?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests;
