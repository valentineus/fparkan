use super::{
    row_at, ManualModifierLink, ManualProfileTable, CAPACITY, DEVICES, LINK_CAPACITY, MOD_CAPACITY,
    MOD_CODE, MOD_COUNT, MOD_LENGTH, MOD_LINKS, MOD_STATE, ROW_WORDS, SCAN,
};
use crate::input::manual_keyboard::modifiers::{
    ManualModifierError, ManualModifierRow, ManualModifierRows, ManualModifierTable,
};

impl ManualModifierRows for ManualProfileTable {
    fn modifier_row(&mut self, link: ManualModifierLink) -> Option<ManualModifierRow<'_>> {
        let row = self.physical_row_mut(link)?;
        let required_modifier = row[1];
        let scan = row[SCAN];
        let event_state = row[0x60 / 4];
        let [active, stamped_at] = &mut row[0x80 / 4..] else {
            unreachable!("two World3D row state words")
        };
        Some(ManualModifierRow {
            required_modifier,
            scan,
            event_state,
            active,
            stamped_at,
        })
    }
}

impl ManualModifierTable for ManualProfileTable {
    fn modifier_count(&self) -> Result<usize, ManualModifierError> {
        let count = self.words[MOD_COUNT];
        if count as i32 <= 0 {
            return Ok(0);
        }
        if count as usize > MOD_CAPACITY {
            return Err(ManualModifierError::ModifierCount(count));
        }
        Ok(count as usize)
    }

    fn modifier_code(&self, modifier: usize) -> u32 {
        self.words[MOD_CODE + modifier]
    }

    fn set_modifier_state(&mut self, modifier: usize, state: u32) {
        self.words[MOD_STATE + modifier] = state;
    }

    fn link_count(&self, modifier: usize) -> Result<usize, ManualModifierError> {
        let count = self.words[MOD_LENGTH + modifier];
        if count as i32 <= 0 {
            return Ok(0);
        }
        if count as usize > LINK_CAPACITY {
            return Err(ManualModifierError::LinkCount { modifier, count });
        }
        Ok(count as usize)
    }

    fn link(
        &self,
        modifier: usize,
        index: usize,
    ) -> Result<ManualModifierLink, ManualModifierError> {
        let offset = self.words[MOD_LINKS + modifier * LINK_CAPACITY + index];
        for (device, kind) in DEVICES.into_iter().enumerate() {
            let base = row_at(device, 0) * 4;
            let capacity = CAPACITY[device] * ROW_WORDS * 4;
            if (base..base + capacity).contains(&(offset as usize)) {
                let delta = offset as usize - base;
                if delta % (ROW_WORDS * 4) == 0 {
                    return Ok(ManualModifierLink {
                        source: kind,
                        physical_index: (delta / (ROW_WORDS * 4)) as u32,
                    });
                }
            }
        }
        Err(ManualModifierError::InvalidRowOffset(offset))
    }
}
