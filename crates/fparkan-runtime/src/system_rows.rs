//! Owned copy of the player-row inputs to iron3d.dll +0x39010.
//!
//! System +0xa1000 constructs nine rows at +0x724. The loading paths at
//! +0xa1f30, +0xa2b70 and +0xa3640 populate them in MisLoad order. This
//! boundary precedes SuperAI creation at +0x392e0.

use super::system_players::{system_player_sources, SystemPlayerSource};
use fparkan_assets::MissionDocument;

const SYSTEM_PLAYER_CAPACITY: usize = 9;

/// The native copy loop has no capacity check. Rust cannot write past the
/// nine constructed rows, so report that boundary before copying.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SystemRowsCapacityError {
    pub(super) count: usize,
}

#[allow(
    dead_code,
    reason = "Preserve copied fields for the future SuperAI receiver"
)]
/// Fields copied by +0x39010. Runtime AI ownership is added only when the
/// real +0x392e0 receiver and its helper have been implemented.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct SystemPlayerRow {
    /// Source index, retained for the Rust mission loader.
    pub(super) clan_index: usize,
    /// +0x04/+0x08, copied as raw float words.
    pub(super) anchor_bits: [u32; 2],
    /// +0x0c, independent of the TMA raw ID.
    pub(super) clan_mode: u32,
    /// +0x18, initially zero. +0x39440 writes this before its AI callback.
    pub(super) mode_word: u32,
    /// +0x1c, initially zero. +0x392e0 writes this before AI creation.
    pub(super) player_index: u32,
    /// +0x20, the second resource tag as a raw word.
    pub(super) record_slot_count: u32,
    /// Owned C-string contents at +0x24, +0x30 and +0x3c.
    pub(super) name: Vec<u8>,
    pub(super) script_resource: Vec<u8>,
    pub(super) research_resource: Vec<u8>,
}

impl SystemPlayerRow {
    fn clear(&mut self) {
        self.clan_index = 0;
        self.anchor_bits = [0; 2];
        self.clan_mode = 0;
        self.mode_word = 0;
        self.player_index = 0;
        self.record_slot_count = 0;
        self.name.clear();
        self.script_resource.clear();
        self.research_resource.clear();
    }

    // iron3d.dll +0x39010 copies into the already constructed row.
    fn copy_source(&mut self, source: SystemPlayerSource<'_>) {
        self.clan_index = source.clan_index;
        self.anchor_bits = source.anchor_bits;
        self.clan_mode = source.clan_mode;
        self.record_slot_count = source.record_slot_count;
        self.name.extend_from_slice(source.name);
        self.script_resource
            .extend_from_slice(source.script_resource);
        self.research_resource
            .extend_from_slice(source.research_resource);
    }
}

/// One owner for the constructed rows and the source count at System +0xacc.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct SystemRows {
    rows: [SystemPlayerRow; SYSTEM_PLAYER_CAPACITY],
    count: usize,
}

impl SystemRows {
    /// iron3d.dll +0xa1000 constructs nine rows before a mission fills them.
    pub(super) fn new() -> Self {
        Self {
            rows: std::array::from_fn(|_| SystemPlayerRow::default()),
            count: 0,
        }
    }

    /// Clear a failed load while retaining the same constructed row storage.
    pub(super) fn clear(&mut self) {
        self.count = 0;
        for row in &mut self.rows {
            row.clear();
        }
    }

    /// Copy source fields in order into the existing rows, including empty paths.
    pub(super) fn populate(
        &mut self,
        mission: &MissionDocument,
    ) -> Result<(), SystemRowsCapacityError> {
        let sources = system_player_sources(mission);
        let count = sources.len();
        if count > SYSTEM_PLAYER_CAPACITY {
            return Err(SystemRowsCapacityError { count });
        }
        self.clear();
        for source in sources {
            self.rows[source.clan_index].copy_source(source);
        }
        self.count = count;
        Ok(())
    }

    #[cfg(test)]
    fn from_mission(mission: &MissionDocument) -> Result<Self, SystemRowsCapacityError> {
        let mut rows = Self::new();
        rows.populate(mission)?;
        Ok(rows)
    }

    pub(super) fn rows(&self) -> &[SystemPlayerRow] {
        &self.rows[..self.count]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fparkan_assets::{decode_mission_payload, TmaProfile};
    use std::sync::Arc;

    fn mission(count: usize) -> MissionDocument {
        fn word(bytes: &mut Vec<u8>, value: u32) {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        fn string(bytes: &mut Vec<u8>, value: &[u8]) {
            word(bytes, value.len() as u32);
            bytes.extend_from_slice(value);
        }

        let mut bytes = Vec::new();
        for value in [1, 0, 6, count as u32] {
            word(&mut bytes, value);
        }
        for index in 0..count {
            string(&mut bytes, b"name\0ignored");
            word(&mut bytes, u32::MAX - index as u32); // Raw ID, not mode.
            word(&mut bytes, (index as f32 + 0.5).to_bits());
            word(&mut bytes, (-2.0_f32).to_bits());
            word(&mut bytes, if index % 2 == 0 { 0 } else { 2 });
            string(&mut bytes, if index == 0 { b"" } else { b"first\0tail" });
            word(&mut bytes, 0); // No spatial entries in section version 6.
            string(&mut bytes, if index == 1 { b"" } else { b"second\0tail" });
            word(&mut bytes, if index == 2 { u32::MAX } else { index as u32 });
            word(&mut bytes, 0); // Relations.
        }
        for value in [10, 0] {
            word(&mut bytes, value);
        }
        string(&mut bytes, b"");
        word(&mut bytes, 0);
        string(&mut bytes, b"");
        word(&mut bytes, 1);
        word(&mut bytes, 0);
        decode_mission_payload(Arc::from(bytes), TmaProfile::Strict).expect("valid TMA")
    }

    #[test]
    fn owns_copied_rows_including_empty_paths() {
        let rows = {
            let mission = mission(3);
            SystemRows::from_mission(&mission).unwrap()
        };
        assert_eq!(rows.rows().len(), 3);
        for (index, row) in rows.rows().iter().enumerate() {
            assert_eq!(row.clan_index, index);
            assert_eq!(row.clan_mode, if index % 2 == 0 { 0 } else { 2 });
            assert_eq!(
                row.anchor_bits,
                [(index as f32 + 0.5).to_bits(), (-2.0_f32).to_bits()]
            );
            assert_eq!(row.name, b"name");
            assert_eq!(
                row.script_resource,
                if index == 0 { &b""[..] } else { &b"first"[..] }
            );
            assert_eq!(
                row.research_resource,
                if index == 1 { &b""[..] } else { &b"second"[..] }
            );
            assert_eq!(
                row.record_slot_count,
                if index == 2 { u32::MAX } else { index as u32 }
            );
            assert_eq!((row.mode_word, row.player_index), (0, 0));
        }
    }

    #[test]
    fn constructed_capacity_and_empty_mission() {
        assert!(SystemRows::from_mission(&mission(0))
            .unwrap()
            .rows()
            .is_empty());
        assert_eq!(
            SystemRows::from_mission(&mission(9)).unwrap().rows().len(),
            9
        );
        assert_eq!(
            SystemRows::from_mission(&mission(10)).unwrap_err(),
            SystemRowsCapacityError { count: 10 }
        );
    }
}
