//! Physical MAN rows owned by a World3D manual manager.

/// Records at manager +0x58 through +0x16f, including the sentinel record.
pub type ManualRows = [[u8; 4]; 0x46];

const GLOBAL_ROW: u32 = 0x45;
const HERO_SCENE_KIND: u32 = 0x0102_0000;

fn row_index(row: u32) -> usize {
    (if row == u32::MAX { GLOBAL_ROW } else { row }) as usize
}

/// World3D.dll RVA 0xf000. Pack the first three bytes of a physical MAN row.
///
/// The sentinel index selects the last record at +0x16c.
/// Returns `None` for an index outside the manager's allocation.
pub fn manual_row_flags_f000(rows: &ManualRows, row: u32) -> Option<u32> {
    let [target, permitted, selected, _] = *rows.get(row_index(row))?;
    Some(
        u32::from(target != 0) | (u32::from(permitted != 0) << 1) | (u32::from(selected != 0) << 2),
    )
}

/// The MAN state modified by World3D.dll RVA 0xed20.
#[derive(Debug, Eq, PartialEq)]
pub struct ManualFlagState {
    pub rows: ManualRows,
    /// Manager DWORDs +0x20 and +0x24.
    pub owner_pose_words: [u32; 2],
    /// Manager bytes +0x28 and +0x29.
    pub owner_pose_bytes: [u8; 2],
    /// Manager DWORD +0x2c.
    pub owner_pose_reference: u32,
    /// Manager byte +0x3c.
    pub device_pose_pending: u8,
}

/// Access to the actor and current Control table used by the MAN setter.
pub trait ManualFlagHost {
    type Error;

    /// Read the owner vector through the specified actor vtable slot.
    fn read_owner_pose(
        &mut self,
        state: &ManualFlagState,
        slot: u32,
        value: &mut [u32; 3],
    ) -> Result<(), Self::Error>;

    /// Read the current descriptor tag, including factory overrides.
    fn device_tag(&mut self, state: &ManualFlagState, row: u32) -> Result<u32, Self::Error>;

    /// Read the flags at +0x60 of the object returned by selector 0x64.
    fn device_metadata_flags(
        &mut self,
        state: &ManualFlagState,
        row: u32,
    ) -> Result<Option<u32>, Self::Error>;

    /// Find a current tag from an inclusive physical index.
    fn find_device(
        &mut self,
        state: &ManualFlagState,
        start: u32,
        tag: u32,
    ) -> Result<Option<u32>, Self::Error>;

    /// Get the kind through MAN query 0x10 and the returned interface's slot +0x38.
    fn owner_kind(&mut self, state: &ManualFlagState) -> Result<Option<u32>, Self::Error>;

    /// Dispatch the raw mode word. A native false result is a completed call.
    fn set_device_mode(
        &mut self,
        state: &ManualFlagState,
        row: u32,
        mode: u32,
    ) -> Result<(), Self::Error>;

    /// Pass the binary32 vector to Control's slot +0x38.
    fn write_device_pose(
        &mut self,
        state: &ManualFlagState,
        row: u32,
        value: [u32; 3],
    ) -> Result<(), Self::Error>;
}

#[derive(Debug, Eq, PartialEq)]
pub enum ManualFlagError<E> {
    Host(E),
    InvalidRow { row: u32 },
    InconsistentDeviceTable { row: u32 },
}

fn find_ordinal<H: ManualFlagHost>(
    state: &ManualFlagState,
    host: &mut H,
    ordinal: u32,
    tag: u32,
) -> Result<Option<u32>, ManualFlagError<H::Error>> {
    let mut start = 0;
    for position in 1..=ordinal {
        let found = host
            .find_device(state, start, tag)
            .map_err(ManualFlagError::Host)?;
        let Some(found) = found.filter(|&index| index <= i32::MAX as u32) else {
            return Ok(None);
        };
        if found < start {
            return Err(ManualFlagError::InconsistentDeviceTable { row: found });
        }
        if position == ordinal {
            return Ok(Some(found));
        }
        start = found + 1;
    }
    Ok(None)
}

/// World3D.dll RVA 0xed20. Update one MAN record and dispatch its device effects.
pub fn set_manual_row_flags_ed20<H: ManualFlagHost>(
    state: &mut ManualFlagState,
    row: u32,
    flags: u32,
    host: &mut H,
) -> Result<(), ManualFlagError<H::Error>> {
    let index = row_index(row);
    let bytes = state
        .rows
        .get_mut(index)
        .ok_or(ManualFlagError::InvalidRow { row })?;
    let target = flags & 1 != 0;
    let permitted = flags & 2 != 0;
    bytes[0] = u8::from(target);
    bytes[1] = u8::from(permitted);
    if !target && !permitted {
        bytes[2] = 0;
        bytes[3] = 0;
    }

    if index == GLOBAL_ROW as usize {
        if target {
            host.read_owner_pose(state, 0x10, &mut [0; 3])
                .map_err(ManualFlagError::Host)?;
            host.read_owner_pose(state, 0x0c, &mut [0; 3])
                .map_err(ManualFlagError::Host)?;
            state.owner_pose_words = [0; 2];
            state.owner_pose_bytes = [0; 2];
            state.owner_pose_reference = 0;
        }
        return Ok(());
    }

    let tag = host.device_tag(state, row).map_err(ManualFlagError::Host)?;
    if !permitted {
        if tag == 2 {
            let flags = host
                .device_metadata_flags(state, row)
                .map_err(ManualFlagError::Host)?;
            if flags.is_some_and(|flags| flags & 4 != 0) {
                host.set_device_mode(state, row, 0)
                    .map_err(ManualFlagError::Host)?;
            }
        }
        return Ok(());
    }

    match tag {
        1 => {
            host.set_device_mode(state, row, 0x200)
                .map_err(ManualFlagError::Host)?;
            host.write_device_pose(state, row, [0x3f00_0000, 0x3f00_0000, 0])
                .map_err(ManualFlagError::Host)?;
            state.device_pose_pending = 0;
        }
        2 => {
            let metadata = host
                .device_metadata_flags(state, row)
                .map_err(ManualFlagError::Host)?;
            if let Some(flags) = metadata {
                let mut ordinal = 1;
                loop {
                    match find_ordinal(state, host, ordinal, 2)? {
                        Some(index) if index == row => break,
                        Some(_) => ordinal += 1,
                        None => return Err(ManualFlagError::InconsistentDeviceTable { row }),
                    }
                }
                let pair = find_ordinal(state, host, ordinal, 24)?;
                let selected = if flags & 4 != 0 {
                    Some(true)
                } else {
                    host.owner_kind(state)
                        .map_err(ManualFlagError::Host)?
                        .map(|kind| kind != HERO_SCENE_KIND)
                };
                if let Some(selected) = selected {
                    state.rows[index][2] = u8::from(selected);
                    if let Some(pair) = pair {
                        host.set_device_mode(state, pair, if selected { 0x21 } else { 0x22 })
                            .map_err(ManualFlagError::Host)?;
                    }
                }
            } else {
                state.rows[index][2] = 1;
            }
            host.set_device_mode(state, row, 0)
                .map_err(ManualFlagError::Host)?;
        }
        4 => {
            state.rows[index][2] = 1;
            host.set_device_mode(state, row, 0x200)
                .map_err(ManualFlagError::Host)?;
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod native_tests;
