//! World3D's post-modifier 0xf100 row passes.

use super::{row_at, ManualModifierLink, ManualOwnerDevice, ManualProfileTable};
use super::{CAPACITY, DEVICES, EXCLUDED_COUNT, EXCLUDED_FIRST, MOD_CAPACITY, MOD_CODE, MOD_COUNT};
use super::{MOD_STATE, ROW_WORDS, SCAN};
use crate::input::InputSnapshot;

const EVENT_STATE: usize = 0x60 / 4;
const ACTIVE: usize = 0x80 / 4;
const STAMP: usize = 0x84 / 4;

/// Live cells used by the row passes and the external 0xfb40 dispatcher.
pub struct ManualProfileDispatchContext<'a> {
    pub table: &'a mut ManualProfileTable,
    pub input: &'a mut InputSnapshot,
    /// World3D +0x795210, the analog joystick gate.
    pub joystick_state: &'a mut u32,
    /// World3D +0x32a38. Each accepted row reads the current value.
    pub game_epoch: &'a mut u32,
}

impl ManualProfileDispatchContext<'_> {
    /// Borrow a physical row, including a row beyond its published count.
    pub fn row_mut(&mut self, link: ManualModifierLink) -> Option<&mut [u32; 34]> {
        self.table.physical_row_mut(link)
    }

    /// Borrow the complete physical profile for callbacks that alter shared cells.
    pub fn words_mut(&mut self) -> &mut [u32] {
        self.table.words.as_mut_slice()
    }
}

/// The supplied profile contains a count or link outside its physical storage.
#[derive(Debug, Eq, PartialEq)]
pub enum ManualProfileDispatchError<E> {
    Host(E),
    RowCount {
        device: ManualOwnerDevice,
        count: u32,
    },
    ModifierCount(u32),
    ExclusionCount {
        row: ManualModifierLink,
        count: u32,
    },
}

fn link(device: usize, index: usize) -> ManualModifierLink {
    ManualModifierLink {
        source: DEVICES[device],
        physical_index: index as u32,
    }
}

fn count<E>(
    context: &ManualProfileDispatchContext<'_>,
    device: usize,
) -> Result<usize, ManualProfileDispatchError<E>> {
    let raw = context.table.row_count(DEVICES[device]) as u32;
    if raw as i32 <= 0 {
        return Ok(0);
    }
    if raw as usize > CAPACITY[device] {
        return Err(ManualProfileDispatchError::RowCount {
            device: DEVICES[device],
            count: raw,
        });
    }
    Ok(raw as usize)
}

fn modifier<E>(
    context: &ManualProfileDispatchContext<'_>,
    code: u32,
) -> Result<Option<u32>, ManualProfileDispatchError<E>> {
    let words = context.table.words();
    let count = words[MOD_COUNT];
    if count as i32 <= 0 {
        return Ok(None);
    }
    if count as usize > MOD_CAPACITY {
        return Err(ManualProfileDispatchError::ModifierCount(count));
    }
    Ok((0..count as usize)
        .find(|&i| words[MOD_CODE + i] == code)
        .map(|i| words[MOD_STATE + i]))
}

fn permitted<E>(
    context: &ManualProfileDispatchContext<'_>,
    device: usize,
    index: usize,
) -> Result<bool, ManualProfileDispatchError<E>> {
    let first = row_at(device, index);
    let row = &context.table.words()[first..first + ROW_WORDS];
    let required = row[1];
    if required != 0 {
        return Ok(modifier(context, required)?.is_some_and(|state| state != 0));
    }
    let excluded = row[EXCLUDED_COUNT];
    for i in 0..excluded as usize {
        if i >= EXCLUDED_COUNT - EXCLUDED_FIRST {
            return Err(ManualProfileDispatchError::ExclusionCount {
                row: link(device, index),
                count: excluded,
            });
        }
        let code = row[EXCLUDED_FIRST + i];
        if code == 0 || modifier(context, code)?.is_some_and(|state| state != 0) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// World3D.dll RVA 0xf2c3..0xf8d4, following the 0xf950 modifier pass.
///
/// `dispatch` enters 0xfb40 with the physical row and live shared state. It may
/// modify the profile, input queue, or clock. Each subsequent loop condition
/// and accepted timestamp is read from that state again.
pub fn dispatch_manual_rows_f100<E>(
    context: &mut ManualProfileDispatchContext<'_>,
    mut dispatch: impl FnMut(&mut ManualProfileDispatchContext<'_>, ManualModifierLink) -> Result<(), E>,
) -> Result<(), ManualProfileDispatchError<E>> {
    for device in [2, 1] {
        let mut index = 0;
        while index < count(context, device)? {
            let first = row_at(device, index);
            let analog = if device == 2 {
                *context.joystick_state
            } else {
                context.input.mouse_state
            };
            if context.table.words()[first + ACTIVE] == 2
                && analog != 0
                && permitted(context, device, index)?
            {
                dispatch(context, link(device, index)).map_err(ManualProfileDispatchError::Host)?;
            }
            index += 1;
        }
    }

    for device in 0..3 {
        let mut index = 0;
        while index < count(context, device)? {
            let first = row_at(device, index);
            if context.table.words()[first + ACTIVE] == 1 {
                dispatch(context, link(device, index)).map_err(ManualProfileDispatchError::Host)?;
            }
            index += 1;
        }
    }

    let mut event = 0;
    while event < context.input.manual_events.len() {
        let [state, scan, device] = context.input.manual_events[event];
        if device < 3 {
            let device = device as usize;
            let mut index = 0;
            while index < count(context, device)? {
                let first = row_at(device, index);
                let row = &context.table.words()[first..first + ROW_WORDS];
                if (device == 0 || row[ACTIVE] != 2) && row[SCAN] == scan {
                    if row[EVENT_STATE] != state {
                        context.table.words[first + ACTIVE] = 0;
                    } else if permitted(context, device, index)? {
                        context.table.words[first + ACTIVE] = 1;
                        context.table.words[first + STAMP] = *context.game_epoch;
                        if device != 0 {
                            dispatch(context, link(device, index))
                                .map_err(ManualProfileDispatchError::Host)?;
                        }
                    }
                }
                index += 1;
            }
        }
        event += 1;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
