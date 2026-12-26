//! Keyboard dispatch and event handling within World3D.dll RVA 0xf100.

mod events;
pub mod modifiers;
pub mod owner;

/// One entry in the owner profile's modifier table. Lookups use the first
/// matching scan code. The active word is the result of the earlier 0xf950.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ManualKeyboardModifier {
    pub code: u32,
    pub active: u32,
}

/// The keyboard fields used by the two 0xf100 passes over each 0x88-byte row.
/// The command is carried through to the common 0xfb40 dispatcher.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ManualKeyboardBinding<Command> {
    pub code: u32,                      // +0x5c
    pub event_state: u32,               // +0x60
    pub required_modifier: u32,         // +0x04
    pub excluded_modifiers: Box<[u32]>, // +0x08 list, +0x58 count
    pub active: u32,                    // +0x80
    pub stamped_at: u32,                // +0x84
    pub command: Command,
}

fn modifier_active(modifiers: &[ManualKeyboardModifier], code: u32) -> bool {
    modifiers
        .iter()
        .find(|modifier| modifier.code == code)
        .is_some_and(|modifier| modifier.active != 0)
}

/// World3D.dll RVA 0xf477..0xf4ae. Visit the authored rows in table order.
/// The dispatcher owns any changes to the row's active word.
pub fn dispatch_pending_manual_keyboard<Command, Error>(
    bindings: &mut [ManualKeyboardBinding<Command>],
    mut dispatch: impl FnMut(&mut ManualKeyboardBinding<Command>) -> Result<(), Error>,
) -> Result<(), Error> {
    for binding in bindings {
        if binding.active == 1 {
            dispatch(binding)?;
        }
    }
    Ok(())
}

/// World3D.dll RVA 0xf5ca..0xf6de. Process one queued `{state, code, device}`
/// row after the pending-command passes. `game_epoch` is World3D +0x32a38.
pub fn latch_manual_keyboard_event<Command>(
    bindings: &mut [ManualKeyboardBinding<Command>],
    modifiers: &[ManualKeyboardModifier],
    event: [u32; 3],
    game_epoch: u32,
) {
    let [state, code, device] = event;
    if device != 0 {
        return;
    }
    for binding in bindings.iter_mut().filter(|binding| binding.code == code) {
        if binding.event_state != state {
            binding.active = 0;
            continue;
        }
        let permitted = if binding.required_modifier != 0 {
            modifier_active(modifiers, binding.required_modifier)
        } else {
            !binding
                .excluded_modifiers
                .iter()
                .any(|&modifier| modifier == 0 || modifier_active(modifiers, modifier))
        };
        if permitted {
            binding.active = 1;
            binding.stamped_at = game_epoch;
        }
    }
}

#[cfg(test)]
mod tests;
