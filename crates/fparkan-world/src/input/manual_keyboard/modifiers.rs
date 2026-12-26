//! World3D.dll's early modifier pass over the shared manual action rows.

use super::{owner::ManualOwnerDevice, ManualKeyboardBinding, ManualKeyboardModifier};
use crate::input::{manual_axis::ManualAxisRow, InputSnapshot};

/// An authored pointer to a physical row in one of the three input tables.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ManualModifierLink {
    pub source: ManualOwnerDevice,
    pub physical_index: u32,
}

/// Borrow the fields F950 uses from the existing action row.
pub struct ManualModifierRow<'a> {
    pub required_modifier: u32,
    pub scan: u32,
    pub event_state: u32,
    pub active: &'a mut u32,
    pub stamped_at: &'a mut u32,
}

impl<'a> ManualModifierRow<'a> {
    pub fn keyboard<C>(row: &'a mut ManualKeyboardBinding<C>) -> Self {
        Self {
            required_modifier: row.required_modifier,
            scan: row.code,
            event_state: row.event_state,
            active: &mut row.active,
            stamped_at: &mut row.stamped_at,
        }
    }

    /// Axis rows keep their authored modifier in the profile's row metadata.
    pub fn axis(row: &'a mut ManualAxisRow, required_modifier: u32) -> Self {
        Self {
            required_modifier,
            scan: row.scan,
            event_state: row.transition_kind,
            active: &mut row.active,
            stamped_at: &mut row.started,
        }
    }
}

/// Resolve a link to the same row used by EB70 and the later F100 pass.
pub trait ManualModifierRows {
    fn modifier_row(&mut self, link: ManualModifierLink) -> Option<ManualModifierRow<'_>>;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ManualModifierError {
    MissingLinks { modifier: usize },
    MissingRow(ManualModifierLink),
    KeyOutsideSnapshot { scan: u32 },
    ModifierCount(u32),
    LinkCount { modifier: usize, count: u32 },
    InvalidRowOffset(u32),
}

pub(crate) trait ManualModifierTable: ManualModifierRows {
    fn modifier_count(&self) -> Result<usize, ManualModifierError>;
    fn modifier_code(&self, modifier: usize) -> u32;
    fn set_modifier_state(&mut self, modifier: usize, state: u32);
    fn link_count(&self, modifier: usize) -> Result<usize, ManualModifierError>;
    fn link(
        &self,
        modifier: usize,
        index: usize,
    ) -> Result<ManualModifierLink, ManualModifierError>;
}

struct SplitModifiers<'a, L, R: ?Sized> {
    modifiers: &'a mut [ManualKeyboardModifier],
    links: &'a [L],
    rows: &'a mut R,
}

impl<L, R: ManualModifierRows + ?Sized> ManualModifierRows for SplitModifiers<'_, L, R> {
    fn modifier_row(&mut self, link: ManualModifierLink) -> Option<ManualModifierRow<'_>> {
        self.rows.modifier_row(link)
    }
}

impl<L: AsRef<[ManualModifierLink]>, R: ManualModifierRows + ?Sized> ManualModifierTable
    for SplitModifiers<'_, L, R>
{
    fn modifier_count(&self) -> Result<usize, ManualModifierError> {
        Ok(self.modifiers.len())
    }

    fn modifier_code(&self, modifier: usize) -> u32 {
        self.modifiers[modifier].code
    }

    fn set_modifier_state(&mut self, modifier: usize, state: u32) {
        self.modifiers[modifier].active = state;
    }

    fn link_count(&self, modifier: usize) -> Result<usize, ManualModifierError> {
        self.links
            .get(modifier)
            .map(|links| links.as_ref().len())
            .ok_or(ManualModifierError::MissingLinks { modifier })
    }

    fn link(
        &self,
        modifier: usize,
        index: usize,
    ) -> Result<ManualModifierLink, ManualModifierError> {
        Ok(self.links[modifier].as_ref()[index])
    }
}

/// World3D.dll RVA 0xf950. Process each queued event and each matching modifier
/// in authored order. Links may alias the same mutable action row.
pub fn manual_modifiers_f950<R: ManualModifierRows + ?Sized>(
    input: &InputSnapshot,
    modifiers: &mut [ManualKeyboardModifier],
    links: &[impl AsRef<[ManualModifierLink]>],
    rows: &mut R,
    game_epoch: &u32,
) -> Result<(), ManualModifierError> {
    apply_manual_modifiers_f950(
        input,
        &mut SplitModifiers {
            modifiers,
            links,
            rows,
        },
        game_epoch,
    )
}

pub(crate) fn apply_manual_modifiers_f950(
    input: &InputSnapshot,
    table: &mut impl ManualModifierTable,
    game_epoch: &u32,
) -> Result<(), ManualModifierError> {
    for &[state, code, _device] in &input.manual_events {
        for index in 0..table.modifier_count()? {
            if table.modifier_code(index) != code {
                continue;
            }
            table.set_modifier_state(index, state);
            for action in 0..table.link_count(index)? {
                let link = table.link(index, action)?;
                let row = table
                    .modifier_row(link)
                    .ok_or(ManualModifierError::MissingRow(link))?;
                let key = input
                    .keys
                    .get(row.scan as usize)
                    .ok_or(ManualModifierError::KeyOutsideSnapshot { scan: row.scan })?;
                if *key != 1 {
                    continue;
                }
                let enables_down = (state != 0) == (row.required_modifier == code);
                if *row.active == 0 && row.event_state == u32::from(enables_down) {
                    *row.active = 1;
                    *row.stamped_at = *game_epoch;
                } else if *row.active == 1 && !enables_down && row.event_state == 1 {
                    *row.active = 0;
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
