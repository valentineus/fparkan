//! Registered Behavior profile values loaded from the class profile archive.
use crate::{
    normalize_engine_path, read_vfs, EngineError, MissionObjectDraft, PreparedBehaviorProfileState,
};
use fparkan_assets::{
    decode_nres_payload, BehaviorProfileBlock, BehaviorProfileRates, BehaviorProfileVarError,
};
use fparkan_vfs::Vfs;
use std::{collections::HashMap, sync::Arc};

#[cfg(test)]
#[path = "../../../tools/oracle/compare.rs"]
mod oracle;

// Behavior.dll RVA 0x8a80
fn select_behavior_profile(
    class_flags: u32,
    load: impl FnOnce(u32, &'static str, &'static str) -> u32,
) -> u32 {
    use std::cmp::Ordering::{Equal, Greater, Less};

    let entry = match class_flags.cmp(&0x8000_0010) {
        Equal => "prof_plant.var",
        Less => match class_flags.cmp(&0x0102_0000) {
            Equal => "prof_hero.var",
            Less => match class_flags.cmp(&0x0100_8000) {
                Equal => "prof_war.var",
                Less => match class_flags {
                    0x0100_2000 => "prof_trn.var",
                    0x0100_4000 => "prof_bld.var",
                    _ => return class_flags,
                },
                Greater => match class_flags {
                    0x0101_0000 => "prof_hq.var",
                    _ => return class_flags,
                },
            },
            Greater => match class_flags.cmp(&0x8000_0004) {
                Equal => "prof_mine.var",
                Less => match class_flags {
                    0x2000_0000 => "prof_animal.var",
                    0x8000_0002 => "prof_generator.var",
                    _ => return class_flags,
                },
                Greater => match class_flags {
                    0x8000_0008 => "prof_storage.var",
                    _ => return class_flags,
                },
            },
        },
        Greater => match class_flags.cmp(&0x8002_0000) {
            Equal => "prof_bunker.var",
            Less => match class_flags.cmp(&0x8000_0400) {
                Equal => "prof_institute.var",
                Less => match class_flags {
                    0x8000_0040 => "prof_angar.var",
                    0x8000_0200 => "prof_mtp.var",
                    _ => return class_flags,
                },
                Greater => match class_flags {
                    0x8001_0000 => "prof_bunker.var",
                    _ => return class_flags,
                },
            },
            Greater => match class_flags {
                0x8004_0000 => "prof_bunker.var",
                0x8010_0000 | 0x8020_0000 => "prof_tower.var",
                _ => return class_flags,
            },
        },
    };
    load(2, "behpsp.res", entry)
}

pub(super) fn behavior_profile_entry_for_class(class_flags: u32) -> Option<&'static str> {
    let mut profile_entry = None;
    select_behavior_profile(class_flags, |_, _, entry| {
        profile_entry = Some(entry);
        0
    });
    profile_entry
}

pub(super) fn prepare_behavior_profile_states(
    vfs: &Arc<dyn Vfs>,
    object_drafts: &[MissionObjectDraft],
) -> Result<Vec<Option<PreparedBehaviorProfileState>>, EngineError> {
    let archive_name = object_drafts.iter().find_map(|draft| {
        let class_flags = draft.unit_dat_header_flags?;
        let mut archive_name = None;
        select_behavior_profile(class_flags, |_, archive, _| {
            archive_name = Some(archive);
            0
        });
        archive_name
    });
    let archive_path = archive_name
        .map(|name| normalize_engine_path("Behavior profile archive", name))
        .transpose()?;
    let profile_archive = archive_path
        .as_ref()
        .map(|path| {
            let bytes = read_vfs(vfs, path)?;
            decode_nres_payload(bytes).map_err(|source| EngineError::Nres {
                path: path.as_str().to_string(),
                source,
            })
        })
        .transpose()?;
    let mut values_by_entry = HashMap::<&'static str, (BehaviorProfileRates, u32)>::new();
    let mut states = Vec::with_capacity(object_drafts.len());

    for draft in object_drafts {
        let Some(class_flags) = draft.unit_dat_header_flags else {
            states.push(None);
            continue;
        };
        let Some(original_id) = draft.original_id else {
            states.push(None);
            continue;
        };
        let profile_entry = behavior_profile_entry_for_class(class_flags);
        let (transfer_ore_off_board_bits, transfer_power_out_bits, go_speed_percent_bits) =
            if let Some(entry_name) = profile_entry {
                let rates = if let Some(rates) = values_by_entry.get(entry_name) {
                    *rates
                } else {
                    let path = archive_path
                        .as_ref()
                        .expect("known profiles require the profile archive path");
                    let archive = profile_archive
                        .as_ref()
                        .expect("known profiles require the decoded profile archive");
                    let entry_id =
                        archive
                            .find(entry_name)
                            .ok_or_else(|| EngineError::BehaviorProfile {
                                path: path.as_str().to_string(),
                                entry: entry_name.to_string(),
                                message: "entry was not found".to_string(),
                            })?;
                    let payload =
                        archive
                            .payload(entry_id)
                            .map_err(|source| EngineError::Nres {
                                path: path.as_str().to_string(),
                                source,
                            })?;
                    let decode_error =
                        |source: BehaviorProfileVarError| EngineError::BehaviorProfile {
                            path: path.as_str().to_string(),
                            entry: entry_name.to_string(),
                            message: source.to_string(),
                        };
                    let rates = (
                        fparkan_assets::decode_behavior_profile_rates(payload)
                            .map_err(&decode_error)?,
                        fparkan_assets::decode_behavior_go_speed_percent(payload)
                            .map_err(&decode_error)?,
                    );
                    values_by_entry.insert(entry_name, rates);
                    rates
                };
                (
                    rates.0.transfer_ore_off_board_bits,
                    rates.0.transfer_power_out_bits,
                    rates.1,
                )
            } else {
                let mut profile = BehaviorProfileBlock([0; 32]);
                profile.construct();
                (profile.0[0x58 / 4], profile.0[0x60 / 4], 1.0_f32.to_bits())
            };
        states.push(Some(PreparedBehaviorProfileState {
            original_id,
            class_flags,
            profile_entry,
            transfer_ore_off_board_bits,
            transfer_power_out_bits,
            go_speed_percent_bits,
        }));
    }
    Ok(states)
}

#[cfg(test)]
mod tests {
    use super::{oracle, select_behavior_profile};

    #[test]
    fn behavior_profile_miss_returns_class_without_loading() {
        let class_flags = 0x8000_0003;

        assert_eq!(
            select_behavior_profile(class_flags, |_, _, _| panic!("unexpected profile load")),
            class_flags
        );
    }

    #[test]
    fn behavior_profile_hit_returns_loader_reply() {
        let mut load_arguments = None;
        let result = select_behavior_profile(0x8000_0004, |mode, archive, entry| {
            load_arguments = Some((mode, archive, entry));
            0x1234_5678
        });

        assert_eq!(result, 0x1234_5678);
        assert_eq!(load_arguments, Some((2, "behpsp.res", "prof_mine.var")));
    }

    #[test]
    #[ignore = "requires the original GOG Behavior.dll and the 32-bit oracle"]
    fn compare_gog_behavior_profile() {
        let class_flags: [u32; 26] = [
            0x0100_2000,
            0x0100_4000,
            0x0100_8000,
            0x0101_0000,
            0x0102_0000,
            0x2000_0000,
            0x8000_0002,
            0x8000_0004,
            0x8000_0008,
            0x8000_0010,
            0x8000_0040,
            0x8000_0200,
            0x8000_0400,
            0x8001_0000,
            0x8002_0000,
            0x8004_0000,
            0x8010_0000,
            0x8020_0000,
            0x0000_0000,
            0x0100_8001,
            0x8000_0003,
            0x8000_000c,
            0x8000_0020,
            0x8000_0401,
            0xdead_beef,
            0xffff_ffff,
        ];
        let inputs: Vec<_> = class_flags
            .into_iter()
            .map(|class_flags| {
                let mut packet = vec![0xa5; 48];
                packet[..4].copy_from_slice(&class_flags.to_le_bytes());
                packet[4..8].copy_from_slice(&0x1234_5678_u32.to_le_bytes());
                packet[8..12].fill(0);
                packet
            })
            .collect();

        oracle::compare_abi("Behavior.dll", 0x8a80, 0, "bprofile", &inputs, |packet| {
            let class_flags = u32::from_le_bytes(packet[..4].try_into().unwrap());
            let reply = u32::from_le_bytes(packet[4..8].try_into().unwrap());
            select_behavior_profile(class_flags, |mode, archive, entry| {
                packet[8] += 1;
                packet[12..16].copy_from_slice(&mode.to_le_bytes());
                packet[16..16 + archive.len()].copy_from_slice(archive.as_bytes());
                packet[16 + archive.len()] = 0;
                packet[28..28 + entry.len()].copy_from_slice(entry.as_bytes());
                packet[28 + entry.len()] = 0;
                reply
            })
        });
    }
}
