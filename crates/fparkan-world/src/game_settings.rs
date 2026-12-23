//! World3D.dll registry of game settings interfaces.

/// Two separate global regions at World3D.dll RVAs 0x795200 and 0x122658.
pub struct SettingsTable {
    pub count: u32,
    pub entries: [[u32; 2]; 128],
}

impl SettingsTable {
    /// World3D.dll RVA 0xa150: the table-initialization part of
    /// CreateGameSettings, starting with the zeroed BSS.
    pub fn new_a150() -> Self {
        Self {
            count: 0,
            entries: [[0xffff, 0]; 128],
        }
    }

    /// World3D.dll RVA 0xa640 (vtable 0x20ab0, slot +0x24).
    pub fn register_a640(
        &mut self,
        section: u32,
        object: u32,
        message: impl FnOnce(&Self, u32, u32) -> u32,
    ) -> u32 {
        let mut i = 0u32;
        while i < self.count {
            let entry = self
                .entries
                .get(i as usize)
                .expect("World3D.dll RVA 0xa640: settings scan beyond the table");
            if entry[1] == 0 {
                break;
            }
            i = i.wrapping_add(1);
        }
        if i == self.count {
            self.count = self.count.wrapping_add(1);
        }
        if i >= 128 {
            return message(self, 0x1002_3e38, 0);
        }
        let entry = &mut self.entries[i as usize];
        entry[0] = (entry[0] & 0xffff0000) | (section & 0xffff);
        entry[1] = object;
        i
    }

    /// World3D.dll RVA 0xa3b0 (vtable 0x20ab0, slot +8).
    pub fn set_a3b0(&self, key: u32, value: u32, set: impl FnOnce(u32, u32, u32) -> u32) -> u32 {
        let n = self.count;
        let mut i = 0u32;
        while i < n {
            let entry = self
                .entries
                .get(i as usize)
                .expect("World3D.dll RVA 0xa3b0: settings scan beyond the table");
            if entry[0] as u16 == key as u16 && entry[1] != 0 {
                if (i as i32) < 0 {
                    return i;
                }
                // 0xa3ea reads the unaligned DWORD spanning key and value.
                let index = (key >> 16) | (value << 16);
                return set(entry[1], index, value);
            }
            i = i.wrapping_add(1);
        }
        n
    }

    /// World3D.dll RVA 0xa600 (vtable 0x20ab0, slot +0x20).
    pub fn preset_a600(
        &mut self,
        preset: u32,
        mut apply: impl FnMut(&mut Self, u32, u32) -> u32,
    ) -> u32 {
        let mut eax = self.count;
        let mut i = 0u32;
        while i < eax {
            let object = self
                .entries
                .get(i as usize)
                .expect("World3D.dll RVA 0xa600: settings scan beyond the table")[1];
            if object != 0 {
                apply(self, object, preset);
            }
            eax = self.count;
            i = i.wrapping_add(1);
        }
        eax
    }
}

#[cfg(test)]
mod tests;
