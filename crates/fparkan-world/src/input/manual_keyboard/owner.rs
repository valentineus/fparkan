//! World3D.dll manual-owner event and shared pending-input reset.

use super::ManualKeyboardBinding;
use crate::input::{manual_axis::ManualAxisRow, manual_flags::ManualFlagState, InputSnapshot};

pub mod gates;
pub mod query;

/// The MAN fields read and written by 0xec80, alongside the existing flag state.
pub struct ManualOwnerState {
    pub flags: ManualFlagState,
    pub profile_id: i32,   // +0x14
    pub owner_time: u32,   // +0x18
    pub input_serial: u32, // +0x1c
    pub permit: u8,        // +0x30
    pub axis: u8,          // +0x31
    pub dispatch: u8,      // +0x32
    pub timer_34: u32,     // +0x34
    pub timer_38: u32,     // +0x38
}

impl ManualOwnerState {
    /// B270's scheduling fields. The supplied flag state is owned by the caller.
    pub fn from_b270(flags: ManualFlagState) -> Self {
        Self {
            flags,
            profile_id: -1,
            owner_time: 0,
            input_serial: 0,
            permit: 1,
            axis: 1,
            dispatch: 1,
            timer_34: 0,
            timer_38: 0,
        }
    }
}

/// Shared World3D cells. The three words at +0x79523c are distinct from MAN pose.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ManualOwnerWorld {
    pub input_serial: u32,            // +0x7951a8
    pub shared_input_words: [u32; 3], // +0x79523c, +0x795240, +0x795244
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ManualOwnerDevice {
    Keyboard,
    Mouse,
    Joystick,
}

/// Access only the pending word in an existing 0x88-byte binding.
pub trait ManualOwnerPendingRow {
    fn pending_mut(&mut self) -> &mut u32;
}

impl<C> ManualOwnerPendingRow for ManualKeyboardBinding<C> {
    fn pending_mut(&mut self) -> &mut u32 {
        &mut self.active
    }
}

impl ManualOwnerPendingRow for ManualAxisRow {
    fn pending_mut(&mut self) -> &mut u32 {
        &mut self.active
    }
}

/// Visit the selected profile's existing rows in native table order.
/// Return false if that profile cannot be addressed.
pub trait ManualOwnerRows {
    fn visit_pending(
        &mut self,
        profile: i32,
        device: ManualOwnerDevice,
        visit: &mut dyn FnMut(&mut u32),
    ) -> bool;
}

/// A borrowed profile view over the caller's existing binding tables.
pub struct ManualOwnerProfile<'a, K, M, J> {
    pub id: i32,
    pub keyboard: &'a mut [K],
    pub mouse: &'a mut [M],
    pub joystick: &'a mut [J],
}

impl<K: ManualOwnerPendingRow, M: ManualOwnerPendingRow, J: ManualOwnerPendingRow> ManualOwnerRows
    for ManualOwnerProfile<'_, K, M, J>
{
    fn visit_pending(
        &mut self,
        profile: i32,
        device: ManualOwnerDevice,
        visit: &mut dyn FnMut(&mut u32),
    ) -> bool {
        if profile != self.id {
            return false;
        }
        match device {
            ManualOwnerDevice::Keyboard => {
                for row in self.keyboard.iter_mut() {
                    visit(row.pending_mut());
                }
            }
            ManualOwnerDevice::Mouse => {
                for row in self.mouse.iter_mut() {
                    visit(row.pending_mut());
                }
            }
            ManualOwnerDevice::Joystick => {
                for row in self.joystick.iter_mut() {
                    visit(row.pending_mut());
                }
            }
        }
        true
    }
}

/// One live context shared with the external calls made by 0xec80.
pub struct ManualOwnerContext<'a, Rows: ManualOwnerRows + ?Sized> {
    pub owner: &'a mut ManualOwnerState,
    pub world: &'a mut ManualOwnerWorld,
    pub input: &'a mut InputSnapshot,
    pub rows: &'a mut Rows,
}

/// External calls made by 0xec80. Each may change the live context.
pub trait ManualOwnerTickHost<Rows: ManualOwnerRows + ?Sized> {
    type Error;

    /// Full stdClearKeyboard at 0x11830, including message removal and releases.
    fn clear_keyboard_11830(
        &mut self,
        context: &mut ManualOwnerContext<'_, Rows>,
    ) -> Result<(), Self::Error>;

    /// The current owner's vtable slot +0x10, ordinarily 0xf100.
    fn dispatch_f100(
        &mut self,
        context: &mut ManualOwnerContext<'_, Rows>,
    ) -> Result<(), Self::Error>;

    /// The 0xb300 call for selector 4. The argument is the native payload word.
    fn event_b300(
        &mut self,
        context: &mut ManualOwnerContext<'_, Rows>,
        argument: u32,
    ) -> Result<(), Self::Error>;
}

#[derive(Debug, Eq, PartialEq)]
pub struct MissingManualOwnerProfile {
    pub profile: i32,
    pub device: ManualOwnerDevice,
}

#[derive(Debug, Eq, PartialEq)]
pub enum ManualOwnerTickError<E> {
    Host(E),
    Profile(MissingManualOwnerProfile),
}

pub(crate) fn clear_owner_pose(flags: &mut ManualFlagState) {
    flags.owner_pose_words = [0; 2];
    flags.owner_pose_bytes = [0; 2];
    flags.owner_pose_reference = 0;
}

/// World3D.dll RVA 0xeb70. Clear pending value one across the selected profile.
pub fn reset_manual_owner_eb70<Rows: ManualOwnerRows + ?Sized>(
    context: &mut ManualOwnerContext<'_, Rows>,
) -> Result<(), MissingManualOwnerProfile> {
    let profile = context.owner.profile_id;
    clear_owner_pose(&mut context.owner.flags);
    context.world.shared_input_words = [0; 3];
    if profile < 0 {
        return Ok(());
    }
    for device in [
        ManualOwnerDevice::Keyboard,
        ManualOwnerDevice::Mouse,
        ManualOwnerDevice::Joystick,
    ] {
        let mut clear = |pending: &mut u32| {
            if *pending == 1 {
                *pending = 0;
            }
        };
        if !context.rows.visit_pending(profile, device, &mut clear) {
            return Err(MissingManualOwnerProfile { profile, device });
        }
    }
    Ok(())
}

/// World3D.dll RVA 0xec80. Selector 1 advances the owner, and 4 calls 0xb300.
pub fn manual_owner_event_ec80<Rows: ManualOwnerRows + ?Sized, H: ManualOwnerTickHost<Rows>>(
    context: &mut ManualOwnerContext<'_, Rows>,
    selector: u32,
    argument: u32,
    host: &mut H,
) -> Result<(), ManualOwnerTickError<H::Error>> {
    if selector == 4 {
        return host
            .event_b300(context, argument)
            .map_err(ManualOwnerTickError::Host);
    }
    if selector != 1 || argument == context.owner.owner_time {
        return Ok(());
    }
    let previous_serial = context.owner.input_serial;
    context.owner.owner_time = argument;
    if context.world.input_serial.wrapping_sub(previous_serial) > 1 {
        clear_owner_pose(&mut context.owner.flags);
        host.clear_keyboard_11830(context)
            .map_err(ManualOwnerTickError::Host)?;
        reset_manual_owner_eb70(context).map_err(ManualOwnerTickError::Profile)?;
    }
    let dispatch = context.owner.dispatch;
    context.owner.input_serial = context.world.input_serial;
    if dispatch != 0 {
        host.dispatch_f100(context)
            .map_err(ManualOwnerTickError::Host)?;
    }
    if context.owner.timer_34 != 0 {
        context.owner.timer_34 -= 1;
        if context.owner.timer_34 == 0 {
            context.owner.permit = 1;
        }
    }
    if context.owner.timer_38 != 0 {
        context.owner.timer_38 -= 1;
        if context.owner.timer_38 == 0 {
            context.owner.axis = 1;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
