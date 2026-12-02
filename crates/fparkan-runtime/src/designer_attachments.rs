//! Editing the external branches of a factory Unit DAT.

use crate::{
    designer_chassis::{component, encode_project, factory_default_devices, researched},
    prepare_saved_factory_preview,
    production::{player_owner, with_clan_research},
    Engine, EngineError, StartingCockpit,
};
use fparkan_assets::designer_screen::{DesignerCategory, DesignerSocket};
use fparkan_prototype::{unit_component_tree, UnitComponentTreeNode, UnitDat};

/// Lists researched parts for the original MSH socket's family.
pub fn factory_socket_choices(
    engine: &Engine,
    cockpit: StartingCockpit,
    socket: &DesignerSocket,
) -> Result<Vec<String>, EngineError> {
    let mission = engine
        .loaded
        .as_ref()
        .ok_or_else(|| invalid("no mission"))?;
    let owner = player_owner(&engine.world, cockpit)?;
    let mut choices = with_clan_research(&engine.services.vfs, mission, owner, |research| {
        Ok((0..research.row_count())
            .filter(|&row| {
                researched(research, row, |row| {
                    mission.free_research.learned.contains(&(owner, row))
                })
            })
            .filter_map(|row| std::str::from_utf8(research.row_name(row).ok()?).ok())
            .map(str::to_ascii_lowercase)
            .filter(|name| fits(socket, name))
            .collect::<Vec<_>>())
    })?;
    choices.sort_unstable();
    choices.dedup();
    choices.truncate(64);
    Ok(choices)
}

fn fits(socket: &DesignerSocket, name: &str) -> bool {
    match socket.category {
        DesignerCategory::Turret => name
            .strip_prefix(&socket.family)
            .is_some_and(|suffix| suffix.starts_with('_')),
        DesignerCategory::Weapon => {
            let Some((_, key)) = socket.family.rsplit_once('_') else {
                return false;
            };
            let [size, fit] = key.as_bytes() else {
                return false;
            };
            let [b'e', b'_', b'g', b'u', b'n', b'_', candidate_size, candidate_fit, b'_', ..] =
                name.as_bytes()
            else {
                return false;
            };
            size == candidate_size
                && if *fit == b'r' {
                    matches!(*candidate_fit, b'c' | b'l')
                } else {
                    fit == candidate_fit
                }
        }
        _ => false,
    }
}

/// Installs a branch into a free socket, or removes the current branch if no part is supplied.
pub fn edit_factory_socket(
    engine: &Engine,
    cockpit: StartingCockpit,
    mut project: UnitDat,
    socket: &DesignerSocket,
    resource: Option<&str>,
) -> Result<UnitDat, EngineError> {
    let tree = unit_component_tree(&project.records)
        .map_err(|error| EngineError::Production(error.to_string()))?;
    let parent = tree
        .get(socket.parent)
        .ok_or_else(|| invalid("missing socket parent"))?;
    let role = match socket.category {
        DesignerCategory::Turret => 1,
        DesignerCategory::Weapon => 4,
        _ => return Err(invalid("socket does not accept external equipment")),
    };
    let link = i32::try_from(socket.node).map_err(|_| invalid("invalid external socket index"))?;
    let installed = parent.children.iter().copied().find(|&child| {
        let record = &project.records[child];
        record.kind != 0 && record.parent_or_link == link && record.tail0 == role
    });
    if installed != socket.part {
        return Err(invalid("the external socket changed"));
    }
    match (resource, installed) {
        (None, Some(index)) => {
            project.records.drain(index..subtree_end(&tree, index));
            project.records[socket.parent].immediate_child_count -= 1;
        }
        (Some(name), None) => {
            if !factory_socket_choices(engine, cockpit, socket)?
                .iter()
                .any(|choice| choice.eq_ignore_ascii_case(name))
            {
                return Err(invalid("part is unavailable for this socket"));
            }
            let mut part = component(name.as_bytes(), link, role)
                .ok_or_else(|| invalid("invalid external part key"))?;
            let source = UnitDat {
                header_opaque: project.header_opaque,
                records: vec![part.clone()],
            };
            let assets = prepare_saved_factory_preview(
                engine,
                &source,
                encode_project(&source, &source.records),
            )?;
            let defaults = if let Some(Some(control)) = assets
                .object_component_controls
                .first()
                .and_then(|controls| controls.first())
            {
                factory_default_devices(engine, cockpit, &control.typed_records)?
            } else {
                Vec::new()
            };
            part.immediate_child_count = defaults.len() as u32;
            let end = subtree_end(&tree, socket.parent);
            project
                .records
                .splice(end..end, std::iter::once(part).chain(defaults));
            project.records[socket.parent].immediate_child_count += 1;
        }
        _ => return Err(invalid("the external socket is not in the requested state")),
    }
    Ok(project)
}

fn subtree_end(tree: &[UnitComponentTreeNode], mut index: usize) -> usize {
    while let Some(&last) = tree[index].children.last() {
        index = last;
    }
    index + 1
}

fn invalid(message: &str) -> EngineError {
    EngineError::Production(message.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        clan_factory_schemes, create, edit_factory_project, factory_project_components, frame,
        load_gameplay_mission, order_factory_design, prepare_factory_chassis,
        register_saved_factory_project, starting_cockpit, EngineServices, MissionMode,
        MissionRequest, MissionStartupInput,
    };
    use fparkan_assets::designer_screen::designer_sockets;
    use fparkan_vfs::DirectoryVfs;
    use std::sync::Arc;

    #[test]
    fn a_universal_socket_combines_the_two_native_weapon_families() {
        let mut socket = DesignerSocket {
            category: DesignerCategory::Weapon,
            parent: 0,
            node: 1,
            family: "universal_lr".into(),
            part: None,
        };
        assert!(fits(&socket, "e_gun_lc_01"));
        assert!(fits(&socket, "e_gun_ll_05"));
        assert!(!fits(&socket, "e_gun_mc_01"));
        assert!(!fits(&socket, "e_gun_ls_01"));
        socket.family = "central_lc".into();
        assert!(fits(&socket, "e_gun_lc_01"));
        assert!(!fits(&socket, "e_gun_ll_05"));
    }

    #[test]
    #[ignore = "requires licensed corpus"]
    fn field_camp_mounts_and_removes_real_external_unit_dat_branches() {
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
        let sockets = |engine: &Engine, project: &UnitDat| {
            let bytes = encode_project(project, &project.records);
            let assets = prepare_saved_factory_preview(engine, project, bytes).unwrap();
            designer_sockets(&assets, 0, &project.records)
        };
        let project = prepare_factory_chassis(&engine, cockpit, Some(plant), "r_l_03").unwrap();
        let mount = &sockets(&engine, &project)[0];
        assert_eq!(
            (mount.node, mount.family.as_str(), mount.part),
            (7, "e_tur_lt", None)
        );
        assert!(edit_factory_socket(
            &engine,
            cockpit,
            project.clone(),
            mount,
            Some("e_tur_lb_01")
        )
        .is_err());
        let mut project =
            edit_factory_socket(&engine, cockpit, project, mount, Some("e_tur_lt_01")).unwrap();
        for node in [6, 7] {
            let mounts = sockets(&engine, &project);
            let mount = mounts
                .iter()
                .find(|mount| mount.category == DesignerCategory::Weapon && mount.node == node)
                .unwrap();
            assert_eq!(mount.family, "universal_lr");
            project =
                edit_factory_socket(&engine, cockpit, project, mount, Some("e_gun_lc_01")).unwrap();
        }
        let mounts = sockets(&engine, &project);
        let first = mounts
            .iter()
            .find(|mount| mount.node == 6 && mount.category == DesignerCategory::Weapon)
            .unwrap();
        let tree = unit_component_tree(&project.records).unwrap();
        let gun = first.part.unwrap();
        let cartridge = tree[gun].children[0];
        assert_eq!(
            &project.records[cartridge].resource_raw[..10],
            b"i_c01_l_df"
        );
        assert_eq!(project.records[cartridge].tail0, 5);
        let project = edit_factory_socket(&engine, cockpit, project, first, None).unwrap();
        let mounts = sockets(&engine, &project);
        assert!(mounts
            .iter()
            .any(|mount| mount.node == 6 && mount.part.is_none()));
        assert!(mounts.iter().any(|mount| mount.node == 7
            && mount.category == DesignerCategory::Weapon
            && mount.part.is_some()));
        assert_eq!(
            project
                .records
                .iter()
                .filter(|part| part.tail0 == 5)
                .count(),
            1
        );
        let bytes = edit_factory_project(&project, &[]).unwrap();
        let scheme =
            register_saved_factory_project(&mut engine, cockpit, Some(plant), bytes).unwrap();
        assert_eq!(
            factory_project_components(&engine, scheme),
            Some(project.records.as_slice())
        );
        assert_eq!(
            order_factory_design(&mut engine, cockpit, Some(plant), scheme, &[], 1).unwrap(),
            5_000
        );
    }
}
