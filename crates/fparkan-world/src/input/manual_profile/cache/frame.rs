//! World3D F100 composed from the native profile, mouse and row passes.

use fparkan_x87::X87Stack;

use super::{prepare_manual_profile_f100, ManualProfileCache};
use crate::input::{
    manual::{manual_mouse_cadence_f100, ManualMouseState},
    manual_keyboard::{
        modifiers::{apply_manual_modifiers_f950, ManualModifierError, ManualModifierLink},
        owner::{
            gates::ManualOwnerGateError, ManualOwnerContext, ManualOwnerState, ManualOwnerWorld,
        },
    },
    manual_profile::load::{
        dispatch_manual_rows_f100, ManualProfileDispatchContext, ManualProfileDispatchError,
    },
};

pub struct ManualProfileFrame<'a> {
    /// World3D +0x32a38, consulted while accepting or dispatching events.
    pub game_epoch: &'a mut u32,
    /// World3D +0x795210, with its own lifetime independent of the device count.
    pub joystick_state: &'a mut u32,
    pub mouse: &'a mut ManualMouseState,
    pub mouse_sensitivity: u32,
    pub stack: &'a mut X87Stack,
}

pub struct ManualProfileCommandHost<'a> {
    pub owner: &'a mut ManualOwnerState,
    pub world: &'a mut ManualOwnerWorld,
    pub mouse: &'a mut ManualMouseState,
    pub stack: &'a mut X87Stack,
}

#[derive(Debug, Eq, PartialEq)]
pub enum ManualProfileFrameError<E> {
    Profile(ManualOwnerGateError),
    Modifier(ManualModifierError),
    Dispatch(ManualProfileDispatchError<E>),
}

/// World3D.dll RVA 0xf100. The current profile's physical rows remain the
/// same table through the pass, even if a command rebinds the owner.
pub fn manual_profile_frame_f100<E>(
    context: &mut ManualOwnerContext<'_, ManualProfileCache>,
    owner_token: u32,
    frame: &mut ManualProfileFrame<'_>,
    time_get_time: impl FnOnce() -> u32,
    mut dispatch: impl FnMut(
        &mut ManualProfileCommandHost<'_>,
        &mut ManualProfileDispatchContext<'_>,
        ManualModifierLink,
    ) -> Result<(), E>,
) -> Result<(), ManualProfileFrameError<E>> {
    if !prepare_manual_profile_f100(context, owner_token)
        .map_err(ManualProfileFrameError::Profile)?
    {
        return Ok(());
    }
    if context.input.active != 0 {
        manual_mouse_cadence_f100(
            context.input,
            frame.mouse,
            time_get_time(),
            frame.mouse_sensitivity,
            frame.stack,
        );
    }
    let profile = context.owner.profile_id;
    let table = context
        .rows
        .profile_mut(profile)
        .ok_or(ManualProfileFrameError::Profile(
            ManualOwnerGateError::MissingTokenProfile { profile },
        ))?;
    apply_manual_modifiers_f950(context.input, table, frame.game_epoch)
        .map_err(ManualProfileFrameError::Modifier)?;

    let mut host = ManualProfileCommandHost {
        owner: context.owner,
        world: context.world,
        mouse: frame.mouse,
        stack: frame.stack,
    };
    let mut dispatch_context = ManualProfileDispatchContext {
        table,
        input: context.input,
        joystick_state: frame.joystick_state,
        game_epoch: frame.game_epoch,
    };
    dispatch_manual_rows_f100(&mut dispatch_context, |table, physical_row| {
        dispatch(&mut host, table, physical_row)
    })
    .map_err(ManualProfileFrameError::Dispatch)
}

#[cfg(test)]
mod tests;
