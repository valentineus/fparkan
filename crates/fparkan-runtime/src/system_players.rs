//! Player row fields projected from MisLoad for iron3d.dll +0x39010.
//!
//! MisLoad.dll +0x1320 supplies the mode, anchor, name, first path and
//! second tag (+0x136a); +0x12a0 supplies the second path. The TMA raw ID is not
//! copied to the System row. See the +0xa1f30/+0xa3640 callers.

use fparkan_assets::{ClanBody, MissionDocument};

/// A view of the fields copied to one System player row.
///
/// Paths and names end at the first NUL, as in the native C-string copy.
/// The index is the source row index even when a resource path is empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SystemPlayerSource<'a> {
    pub(super) clan_index: usize,
    /// System row +0x0c. This is the TMA mode, independent of its raw ID.
    pub(super) clan_mode: u32,
    /// System row +0x04/+0x08, preserving the original float words.
    pub(super) anchor_bits: [u32; 2],
    /// System row +0x24.
    pub(super) name: &'a [u8],
    /// System row +0x30.
    pub(super) script_resource: &'a [u8],
    /// System row +0x3c.
    pub(super) research_resource: &'a [u8],
    /// System row +0x20. The second resource's signed tag is a raw word.
    pub(super) record_slot_count: u32,
}

fn c_string_bytes(bytes: &[u8]) -> &[u8] {
    bytes.split(|byte| *byte == 0).next().unwrap_or_default()
}

/// Visit all source rows in TMA order, including rows with empty paths.
pub(super) fn system_player_sources(
    mission: &MissionDocument,
) -> impl ExactSizeIterator<Item = SystemPlayerSource<'_>> {
    mission.clans.iter().enumerate().map(|(clan_index, clan)| {
        let (first, second) = match &clan.body {
            ClanBody::Standard {
                first_resource,
                second_resource,
                ..
            } => (first_resource, second_resource),
            ClanBody::Spatial {
                first_resource,
                second_resource,
                ..
            } => (first_resource, second_resource),
        };
        SystemPlayerSource {
            clan_index,
            clan_mode: clan.mode,
            anchor_bits: clan.anchor.map(f32::to_bits),
            name: c_string_bytes(&clan.name.raw),
            script_resource: c_string_bytes(&first.raw),
            research_resource: c_string_bytes(&second.path.raw),
            record_slot_count: second.tag as u32,
        }
    })
}

#[cfg(test)]
mod tests;
