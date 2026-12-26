//! World3D.dll MAN enable and disable slots.

use super::{
    clear_owner_pose, reset_manual_owner_eb70, ManualOwnerContext, ManualOwnerRows,
    ManualOwnerState, MissingManualOwnerProfile,
};

/// The cached token belongs to the same profile storage as the pending rows.
pub trait ManualOwnerProfileTokens: ManualOwnerRows {
    /// Store the raw owner +0x10 word in the selected profile. Return false
    /// when that profile cannot be addressed.
    fn store_owner_token(&mut self, profile: i32, token: u32) -> bool;
}

#[derive(Debug, Eq, PartialEq)]
pub enum ManualOwnerGateError {
    MissingTokenProfile { profile: i32 },
    Reset(MissingManualOwnerProfile),
}

/// World3D.dll RVA 0xf0a0. EAX returns the acted-on owner.
pub fn disable_manual_owner_f0a0(owner: &mut ManualOwnerState) -> &mut ManualOwnerState {
    owner.dispatch = 0;
    owner
}

/// World3D.dll RVA 0xf0b0. `owner_token` is the raw word at MAN +0x10.
/// The return is the relative profile offset left in EAX by 0xeb70.
pub fn enable_manual_owner_f0b0<Rows: ManualOwnerProfileTokens + ?Sized>(
    context: &mut ManualOwnerContext<'_, Rows>,
    owner_token: u32,
) -> Result<u32, ManualOwnerGateError> {
    clear_owner_pose(&mut context.owner.flags);
    let profile = context.owner.profile_id;
    if profile < 0 || !context.rows.store_owner_token(profile, owner_token) {
        return Err(ManualOwnerGateError::MissingTokenProfile { profile });
    }
    reset_manual_owner_eb70(context).map_err(ManualOwnerGateError::Reset)?;
    context.owner.dispatch = 1;
    Ok((profile as u32).wrapping_mul(0xc7a4))
}

#[cfg(test)]
mod tests;
