//! World3D.dll class-2 manual weapon commands.

/// The two class-2 operations used for manual weapons.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ManualWeaponAction {
    Select,
    Mode(u32),
}

/// The two bytes read from a physical manual-control row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ManualWeaponRowState {
    /// Native byte at row +0x59.
    pub permitted: u8,
    /// Native byte at row +0x5a.
    pub selected: u8,
}

/// Access to the current Control table and the owner's manual-control rows.
pub trait ManualWeaponHost {
    type Error;

    /// Find a current descriptor tag from the inclusive physical row index.
    fn find(&mut self, start: u32, tag: u32) -> Result<Option<u32>, Self::Error>;

    /// Read selector 1. The class-2 command copies the result when available.
    fn read_property_one(&mut self, row: u32) -> Result<Option<[u32; 3]>, Self::Error>;

    /// Read the current physical row, or return None for an absent row.
    fn row_state(&self, row: u32) -> Option<ManualWeaponRowState>;

    /// The owner's byte at +0x30 is nonzero.
    fn owner_permitted(&self) -> bool;

    /// Store the raw selection byte at row +0x5a.
    fn set_selected(&mut self, row: u32, selected: u8) -> Result<(), Self::Error>;

    /// Dispatch selector 0x600. A native false result is a completed call.
    fn set_mode(&mut self, row: u32, mode: u32) -> Result<(), Self::Error>;
}

/// A projection error while applying a manual weapon command.
#[derive(Debug, Eq, PartialEq)]
pub enum ManualWeaponError<E> {
    Host(E),
    MissingRow { row: u32 },
    InvalidLookup { start: u32, found: u32 },
}

fn find_from<H: ManualWeaponHost>(
    host: &mut H,
    start: u32,
    tag: u32,
) -> Result<Option<u32>, ManualWeaponError<H::Error>> {
    let found = host.find(start, tag).map_err(ManualWeaponError::Host)?;
    if let Some(found) = found {
        if found < start || found > i32::MAX as u32 {
            return Err(ManualWeaponError::InvalidLookup { start, found });
        }
    }
    Ok(found)
}

fn find_ordinal<H: ManualWeaponHost>(
    host: &mut H,
    ordinal: u32,
    tag: u32,
) -> Result<Option<u32>, ManualWeaponError<H::Error>> {
    let mut start = 0;
    for index in 1..=ordinal {
        let Some(found) = find_from(host, start, tag)? else {
            return Ok(None);
        };
        if index == ordinal {
            return Ok(Some(found));
        }
        start = found + 1;
    }
    Ok(None)
}

fn row_state<H: ManualWeaponHost>(
    host: &H,
    row: u32,
) -> Result<ManualWeaponRowState, ManualWeaponError<H::Error>> {
    host.row_state(row)
        .ok_or(ManualWeaponError::MissingRow { row })
}

fn set_mode<H: ManualWeaponHost>(
    host: &mut H,
    row: u32,
    mode: u32,
) -> Result<(), ManualWeaponError<H::Error>> {
    host.set_mode(row, mode).map_err(ManualWeaponError::Host)
}

fn set_selected<H: ManualWeaponHost>(
    host: &mut H,
    row: u32,
    selected: u8,
) -> Result<(), ManualWeaponError<H::Error>> {
    host.set_selected(row, selected)
        .map_err(ManualWeaponError::Host)
}

fn apply<H: ManualWeaponHost>(
    ordinal: i32,
    action: ManualWeaponAction,
    host: &mut H,
) -> Result<bool, ManualWeaponError<H::Error>> {
    let explicit = if ordinal > 0 {
        let Some(row) = find_ordinal(host, ordinal as u32, 2)? else {
            // The native lookup-miss exit clears the pending word directly.
            return Ok(true);
        };
        Some(row)
    } else {
        None
    };
    if ordinal != -1 {
        let _ = host
            .read_property_one(explicit.unwrap_or(u32::MAX))
            .map_err(ManualWeaponError::Host)?;
    }

    if let Some(row) = explicit {
        let state = row_state(host, row)?;
        match action {
            ManualWeaponAction::Mode(mode) => {
                if state.permitted != 0 {
                    set_mode(host, row, mode)?;
                }
            }
            ManualWeaponAction::Select => {
                if state.permitted != 0 && host.owner_permitted() {
                    let pair = find_ordinal(host, ordinal as u32, 24)?;
                    let was_selected = row_state(host, row)?.selected != 0;
                    set_selected(host, row, u8::from(!was_selected))?;
                    set_mode(host, row, if was_selected { 0 } else { 0x1000 })?;
                    if let Some(pair) = pair {
                        set_mode(host, pair, if was_selected { 2 } else { 1 })?;
                    }
                }
            }
        }
        return Ok(false);
    }

    let mut start = 0;
    let mut ordinal = 0;
    while let Some(row) = find_from(host, start, 2)? {
        ordinal += 1;
        let state = row_state(host, row)?;
        match action {
            ManualWeaponAction::Mode(mode) => {
                // This branch compares the raw selected byte with one.
                if state.permitted != 0 && state.selected == 1 {
                    set_mode(host, row, mode)?;
                }
            }
            ManualWeaponAction::Select => {
                if state.permitted != 0 && host.owner_permitted() {
                    let pair = find_ordinal(host, ordinal, 24)?;
                    set_mode(host, row, 0x1000)?;
                    if let Some(pair) = pair {
                        set_mode(host, pair, 0x21)?;
                    }
                    // The group branch writes this after both mode calls.
                    set_selected(host, row, 1)?;
                }
            }
        }
        start = row + 1;
    }
    Ok(false)
}

/// Apply World3D.dll RVA 0xfb40's class-2 command.
///
/// The command's pending word is borrowed from its owner. A zero word leaves
/// the host untouched. The raw +0x7c word controls the normal return's pending
/// clear. Projection errors retain already performed effects and clear the
/// pending word.
pub fn apply_manual_weapon_action<H: ManualWeaponHost>(
    active: &mut u32,
    repeat_word: u32,
    ordinal: i32,
    action: ManualWeaponAction,
    host: &mut H,
) -> Result<(), ManualWeaponError<H::Error>> {
    if *active == 0 {
        return Ok(());
    }
    let result = apply(ordinal, action, host);
    match result {
        Ok(lookup_miss) => {
            if lookup_miss || (*active != 2 && repeat_word == 0) {
                *active = 0;
            }
            Ok(())
        }
        Err(error) => {
            *active = 0;
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests;
