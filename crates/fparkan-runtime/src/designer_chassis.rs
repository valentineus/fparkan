//! Factory chassis catalogue and the default devices of a new chassis.

use crate::{
    boarding::WARBOT_CLASS,
    prepare_saved_factory_preview,
    production::{free_duration_ms, player_factory_index, player_owner, with_clan_research},
    Engine, EngineError, StartingCockpit,
};
use fparkan_assets::{PreparedControlTypedRecord, ResearchTrfDocument};
use fparkan_prototype::{UnitComponentRecord, UnitDat};
use fparkan_world::ObjectHandle;
use std::sync::Arc;

/// Lists the researched chassis that fit the selected factory.
pub fn factory_chassis_choices(
    engine: &Engine,
    cockpit: StartingCockpit,
    factory: Option<ObjectHandle>,
) -> Result<Vec<String>, EngineError> {
    let index = player_factory_index(engine, cockpit, factory)?;
    let mission = engine
        .loaded
        .as_ref()
        .ok_or_else(|| invalid("no mission"))?;
    let plant = &mission.object_drafts[index].unit_components[0].resource_raw;
    let owner = player_owner(&engine.world, cockpit)?;
    with_clan_research(&engine.services.vfs, mission, owner, |research| {
        let mut choices = (0..research.row_count())
            .filter(|&row| {
                researched(research, row, |row| {
                    mission.free_research.learned.contains(&(owner, row))
                })
            })
            .filter_map(|row| std::str::from_utf8(research.row_name(row).ok()?).ok())
            .filter_map(|name| {
                let raw = project_field(name.as_bytes())?;
                let size = b"tlmb"
                    .iter()
                    .position(|&size| size == raw[2].to_ascii_lowercase())?;
                free_duration_ms(plant, &raw)?;
                Some((size, name.to_ascii_lowercase()))
            })
            .collect::<Vec<_>>();
        choices.sort_unstable();
        choices.dedup();
        Ok(choices.into_iter().take(64).map(|(_, name)| name).collect())
    })
}

/// Assembles a new chassis from its original Control slots and default parts.
pub fn prepare_factory_chassis(
    engine: &Engine,
    cockpit: StartingCockpit,
    factory: Option<ObjectHandle>,
    chassis: &str,
) -> Result<UnitDat, EngineError> {
    if !factory_chassis_choices(engine, cockpit, factory)?
        .iter()
        .any(|choice| choice.eq_ignore_ascii_case(chassis))
    {
        return Err(invalid("chassis is unavailable for this factory"));
    }
    let mut header_opaque = [0; 8];
    header_opaque[..4].copy_from_slice(&0xf0f1_u32.to_le_bytes());
    header_opaque[4..].copy_from_slice(&WARBOT_CLASS.to_le_bytes());
    let mut project = UnitDat {
        header_opaque,
        records: vec![
            component(chassis.as_bytes(), -1, 0).ok_or_else(|| invalid("invalid chassis key"))?
        ],
    };
    let assets = prepare_saved_factory_preview(
        engine,
        &project,
        encode_project(&project, &project.records),
    )?;
    let control = assets
        .object_component_controls
        .first()
        .and_then(|controls| controls.first())
        .and_then(Option::as_ref)
        .ok_or_else(|| invalid("chassis has no Control data"))?;
    let defaults = factory_default_devices(engine, cockpit, &control.typed_records)?;
    project.records[0].immediate_child_count = defaults.len() as u32;
    project.records.extend(defaults);
    Ok(project)
}

pub(super) fn factory_default_devices(
    engine: &Engine,
    cockpit: StartingCockpit,
    records: &[PreparedControlTypedRecord],
) -> Result<Vec<UnitComponentRecord>, EngineError> {
    let mission = engine
        .loaded
        .as_ref()
        .ok_or_else(|| invalid("no mission"))?;
    let owner = player_owner(&engine.world, cockpit)?;
    with_clan_research(&engine.services.vfs, mission, owner, |research| {
        Ok(default_devices(records, |name| {
            research.find_key(name).ok().flatten().is_some_and(|row| {
                researched(research, row, |row| {
                    mission.free_research.learned.contains(&(owner, row))
                })
            })
        }))
    })
}

pub(super) fn researched(
    research: &ResearchTrfDocument,
    row: usize,
    learned: impl FnOnce(usize) -> bool,
) -> bool {
    let flags = research.flag_byte(row).unwrap_or(0);
    flags & 4 != 0 && (flags & 2 != 0 || learned(row))
}

fn default_devices(
    records: &[PreparedControlTypedRecord],
    available: impl Fn(&[u8]) -> bool,
) -> Vec<UnitComponentRecord> {
    records
        .iter()
        .enumerate()
        .filter_map(|(index, record)| {
            let family = record.string_bytes.as_slice();
            if !family.starts_with(b"i_") || family.starts_with(b"i_brn_") {
                return None;
            }
            let name = [family, b"_df"].concat();
            if !available(&name) {
                return None;
            }
            let role = if family.starts_with(b"i_arm_") {
                2
            } else if record.tag == 2 {
                5
            } else {
                3
            };
            component(&name, index as i32, role)
        })
        .collect()
}

pub(super) fn component(name: &[u8], link: i32, role: u32) -> Option<UnitComponentRecord> {
    let resource_raw = project_field(name)?;
    Some(UnitComponentRecord {
        archive_raw: project_field(b"objects.rlb").expect("static archive name"),
        resource_raw,
        kind: 1,
        parent_or_link: link,
        description_raw: resource_raw,
        tail0: role,
        immediate_child_count: 0,
    })
}

fn project_field(bytes: &[u8]) -> Option<[u8; 32]> {
    if bytes.len() >= 32 || bytes.contains(&0) {
        return None;
    }
    let mut field = [0; 32];
    field[..bytes.len()].copy_from_slice(bytes);
    Some(field)
}

pub(super) fn encode_project(project: &UnitDat, records: &[UnitComponentRecord]) -> Arc<[u8]> {
    let mut bytes = Vec::with_capacity(8 + records.len() * 112);
    bytes.extend_from_slice(&project.header_opaque);
    for part in records {
        bytes.extend_from_slice(&part.archive_raw);
        bytes.extend_from_slice(&part.resource_raw);
        bytes.extend_from_slice(&part.kind.to_le_bytes());
        bytes.extend_from_slice(&part.parent_or_link.to_le_bytes());
        bytes.extend_from_slice(&part.description_raw);
        bytes.extend_from_slice(&part.tail0.to_le_bytes());
        bytes.extend_from_slice(&part.immediate_child_count.to_le_bytes());
    }
    bytes.into()
}

fn invalid(message: &str) -> EngineError {
    EngineError::Production(message.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        clan_factory_schemes, create, edit_factory_project, factory_project_components, frame,
        load_gameplay_mission, order_factory_design, register_saved_factory_project,
        starting_cockpit, EngineServices, FactoryPartChange, MissionMode, MissionRequest,
        MissionStartupInput,
    };
    use fparkan_prototype::decode_unit_dat;
    use fparkan_vfs::DirectoryVfs;

    #[test]
    #[ignore = "requires licensed corpus"]
    fn field_camp_builds_a_chassis_from_its_control_slots() {
        let root = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed root");
        let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).unwrap();
        load_gameplay_mission(
            &mut engine,
            MissionRequest {
                key: "MISSIONS/CAMPAIGN/CAMPAIGN.00/Mission.03/data.tma".into(),
                mode: MissionMode::SingleMission,
            },
            MissionStartupInput {
                queue_time_ms: 0,
                research_creation_gate: false,
            },
            None,
        )
        .unwrap();
        frame(&mut engine, 0).unwrap();
        let cockpit = starting_cockpit(&engine).unwrap();
        let (plant, _, _) = clan_factory_schemes(&engine, cockpit).unwrap()[0];
        let factory = Some(plant);
        let choices = factory_chassis_choices(&engine, cockpit, factory).unwrap();
        assert!(choices.iter().any(|choice| choice == "r_l_03"));
        assert!(prepare_factory_chassis(&engine, cockpit, factory, "r_b_02").is_err());
        let project = prepare_factory_chassis(&engine, cockpit, factory, "r_l_03").unwrap();
        assert_eq!(project.records[0].immediate_child_count, 6);
        for (index, name) in [
            "i_eng_l_df",
            "i_pws_l_df",
            "i_fsh_l_df",
            "i_dsh_l_df",
            "i_rps_l_df",
            "i_arm_l_df",
        ]
        .into_iter()
        .enumerate()
        {
            let record = &project.records[index + 1];
            assert_eq!(record.resource_raw, project_field(name.as_bytes()).unwrap());
            assert_eq!(record.parent_or_link, index as i32);
            assert_eq!(record.tail0, if index == 5 { 2 } else { 3 });
        }
        let changes = [FactoryPartChange {
            component: 2,
            resource: "i_pws_l_01".into(),
        }];
        let bytes = edit_factory_project(&project, &changes).unwrap();
        let edited = decode_unit_dat(&bytes).unwrap();
        assert_eq!(
            edited.records[2].resource_raw,
            project_field(b"i_pws_l_01").unwrap()
        );
        let scheme = register_saved_factory_project(&mut engine, cockpit, factory, bytes).unwrap();
        assert_eq!(
            factory_project_components(&engine, scheme),
            Some(edited.records.as_slice())
        );
        assert_eq!(
            order_factory_design(&mut engine, cockpit, factory, scheme, &[], 1).unwrap(),
            5_000
        );
    }
}
