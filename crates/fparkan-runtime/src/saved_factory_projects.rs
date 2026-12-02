//! Unit DAT files from the local constructor directory.

use crate::{
    boarding::WARBOT_CLASS,
    build_prototype_graph_report, extend_graph_report_with_visual_dependencies,
    normalize_engine_path,
    production::{
        clan_scheme_cost, free_duration_ms, player_factory_index, player_owner, scheme_cost,
    },
    research::load_technology_table,
    resource_name,
    robot_designer::{mission_player, restore_mounts},
    AssetManager, CachedResourceRepository, Engine, EngineError, MissionAssets, MissionDocument,
    ResourceRepository, StartingCockpit, PROTOTYPE_TYPE_EXTO,
};
use fparkan_path::NormalizedPath;
use fparkan_prototype::{decode_unit_dat, unit_component_tree, UnitDat};
use fparkan_vfs::{MemoryVfs, OverlayVfs, Vfs, VfsError};
use fparkan_world::ObjectHandle;
use std::sync::Arc;

/// A named Unit DAT from the original designer directory.
pub fn is_saved_factory_project_name(filename: &str) -> bool {
    let lower = filename.to_ascii_lowercase();
    lower.ends_with(".dat")
        && !["temp_unit", "bld_unit_", "view_unit_"]
            .iter()
            .any(|prefix| lower.starts_with(prefix))
}

/// Reads a saved robot if its size and equipment are available to this factory.
pub fn inspect_saved_factory_project(
    engine: &Engine,
    cockpit: StartingCockpit,
    plant: Option<ObjectHandle>,
    bytes: &[u8],
) -> Option<UnitDat> {
    let project = decode_unit_dat(bytes).ok()?;
    if !warbot_header(project.header_opaque) {
        return None;
    }
    let mission = engine.loaded.as_ref()?;
    let index = player_factory_index(engine, cockpit, plant).ok()?;
    let chassis = &project.records.first()?.resource_raw;
    free_duration_ms(
        &mission.object_drafts[index]
            .unit_components
            .first()?
            .resource_raw,
        chassis,
    )?;
    let owner = player_owner(&engine.world, cockpit).ok()?;
    clan_scheme_cost(&engine.services.vfs, mission, owner, &project.records).ok()?;
    Some(project)
}

/// Resolves the model and materials of an inspected project without changing the mission.
pub fn prepare_saved_factory_preview(
    engine: &Engine,
    project: &UnitDat,
    bytes: Arc<[u8]>,
) -> Result<MissionAssets, EngineError> {
    let vfs = engine.services.vfs.clone().ok_or(EngineError::MissingVfs)?;
    let manager = AssetManager::new(CachedResourceRepository::new(vfs.clone()));
    let path = normalize_engine_path("project preview", "fparkan/preview-project.dat")?;
    prepare_geometry(&vfs, &manager, &path, project, bytes)
}

fn warbot_header(header: [u8; 8]) -> bool {
    let flags = WARBOT_CLASS.to_le_bytes();
    header[..4] == 0xf0f1_u32.to_le_bytes() && header[4..] == flags
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        capture_neutral_building, clan_factory_schemes, create, deploy_mine,
        factory_project_components, factory_project_schemes, factory_saved_schemes, frame,
        load_gameplay_mission, loaded_mission_object_drafts, order_factory_design,
        restore_factory_design, starting_cockpit, EngineServices, MissionMode, MissionRequest,
        MissionStartupInput,
    };
    use fparkan_vfs::DirectoryVfs;
    use fparkan_world::{handle_by_original_id, set_transform, transform_state, OriginalObjectId};

    #[test]
    #[ignore = "requires licensed corpus"]
    fn field_camp_can_order_a_saved_design_with_other_mounts() {
        let corpus = std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed root");
        let directory = Arc::new(DirectoryVfs::new(corpus));
        let path = |p| normalize_engine_path("test project", p).unwrap();
        let source = directory
            .read(&path("UNITS/UNITS/PREBLD/14swlk.dat"))
            .unwrap();
        // Remove the second gun and its internal ammunition slot from the
        // original turret's four-child tree.
        let mut bytes = source[..8 + 12 * 112].to_vec();
        bytes[8 + 7 * 112 + 108..8 + 8 * 112].copy_from_slice(&3_u32.to_le_bytes());
        let bytes: Arc<[u8]> = bytes.into();
        let mut local = MemoryVfs::default();
        local.insert(path("UNITS/Imported.dat"), bytes.clone());
        local.insert(path("UNITS/ImportedCopy.dat"), bytes.clone());
        local.insert(path("UNITS/Unknown.dat"), Arc::from(&b"truncated"[..]));
        let vfs = Arc::new(OverlayVfs::from_layers(vec![Arc::new(local), directory]));
        let mut engine = create(EngineServices::new(vfs)).unwrap();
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
        let plant = handle_by_original_id(&engine.world, OriginalObjectId(7)).unwrap();
        let recent = clan_factory_schemes(&engine, cockpit).unwrap();
        let recent = recent
            .into_iter()
            .filter(|&(factory, _, _)| factory == plant)
            .map(|(_, scheme, _)| scheme)
            .collect::<Vec<_>>();
        assert_eq!(recent.len(), 2);
        assert!(restore_factory_design(&engine, cockpit, recent, &bytes).is_none());
        let saved = factory_saved_schemes(&engine, cockpit, Some(plant)).unwrap();
        assert_eq!(saved.len(), 1, "identical geometry shares the reserve");
        let (scheme, changes) = restore_factory_design(&engine, cockpit, saved, &bytes).unwrap();
        assert!(changes.is_empty());
        assert!(factory_project_schemes(&engine).any(|index| index == scheme));
        let roots = loaded_mission_object_drafts(&engine).unwrap().len();
        let loose = inspect_saved_factory_project(&engine, cockpit, Some(plant), &bytes).unwrap();
        let preview = prepare_saved_factory_preview(&engine, &loose, bytes.clone()).unwrap();
        assert_eq!(preview.visuals_for_object(0).len(), loose.records.len());
        assert_eq!(loaded_mission_object_drafts(&engine).unwrap().len(), roots);
        let expected = decode_unit_dat(&bytes).unwrap().records;
        assert_eq!(
            factory_project_components(&engine, scheme).unwrap(),
            expected
        );
        assert_eq!(
            order_factory_design(&mut engine, cockpit, Some(plant), scheme, &[], 1).unwrap(),
            5_000
        );

        // Supply the stock factory using the field camp's two neutral facilities.
        let mut pose = transform_state(&engine.world, cockpit.handle).unwrap();
        let handle = handle_by_original_id(&engine.world, OriginalObjectId(0)).unwrap();
        let state = transform_state(&engine.world, handle).unwrap();
        let mission = engine.loaded.as_ref().unwrap();
        let [a, b, c] = crate::mission_events::communicator_triangles(
            &mission.mission_assets,
            0,
            mission.object_drafts[0].unit_dat_header_flags.unwrap(),
            state,
        )
        .unwrap()[0];
        pose.position = std::array::from_fn(|axis| ((a[axis] + b[axis] + c[axis]) / 3.0).to_bits());
        set_transform(&mut engine.world, cockpit.handle, pose).unwrap();
        assert_eq!(
            capture_neutral_building(&mut engine, cockpit).unwrap(),
            Some(OriginalObjectId(0))
        );
        pose.position = [1026.08_f32, 902.706, 81.24426].map(f32::to_bits);
        set_transform(&mut engine.world, cockpit.handle, pose).unwrap();
        deploy_mine(&mut engine, cockpit).unwrap();
        pose.position = [659.4_f32, 1050.6, 80.04].map(f32::to_bits);
        set_transform(&mut engine.world, cockpit.handle, pose).unwrap();
        assert_eq!(
            capture_neutral_building(&mut engine, cockpit).unwrap(),
            Some(OriginalObjectId(9))
        );
        let robot = (1..190_100)
            .step_by(50)
            .find_map(|time| {
                let tick = frame(&mut engine, time).unwrap();
                assert!(
                    tick.production_failure.is_none(),
                    "{:?}",
                    tick.production_failure
                );
                tick.produced_unit
            })
            .expect("the factory released the saved assembly");
        let draft = &loaded_mission_object_drafts(&engine).unwrap()[robot.object_index];
        assert_eq!(draft.unit_components, expected);
    }
}

pub(super) fn prepare<R: ResourceRepository>(
    vfs: Arc<dyn Vfs>,
    manager: &AssetManager<R>,
    mission: &MissionDocument,
    existing: &[NormalizedPath],
) -> (Arc<dyn Vfs>, Vec<NormalizedPath>) {
    let directory =
        normalize_engine_path("saved projects", "UNITS").expect("static project directory");
    let files = match vfs.list_files(&directory) {
        Ok(files) => files,
        Err(VfsError::NotFound(_)) => return (vfs, Vec::new()),
        Err(error) => {
            eprintln!("factory_project_directory_unavailable {error}");
            return (vfs, Vec::new());
        }
    };
    let mut files = files
        .into_iter()
        .filter(|path| {
            path.as_str()
                .rsplit_once('/')
                .is_some_and(|(_, name)| is_saved_factory_project_name(name))
                && !existing.contains(path)
        })
        .peekable();
    if files.peek().is_none() {
        return (vfs, Vec::new());
    }
    let Some(owner) = mission_player(mission) else {
        return (vfs, Vec::new());
    };
    let Ok(research) = load_technology_table(vfs.as_ref(), mission, owner) else {
        return (vfs, Vec::new());
    };
    let mut shapes = existing
        .iter()
        .filter_map(|path| decode_unit_dat(&vfs.read(path).ok()?).ok())
        .collect::<Vec<_>>();
    let mut snapshot = MemoryVfs::default();
    let mut projects = Vec::new();
    for path in files {
        let Ok(bytes) = vfs.read(&path) else { continue };
        let Ok(project) = decode_unit_dat(&bytes) else {
            continue;
        };
        // A part may become known during the mission. The designer checks
        // actual research again when it lists the file.
        if !warbot_header(project.header_opaque)
            || scheme_cost(&project.records, &research, |_| true).is_err()
            || shapes.iter().any(|base| {
                base.header_opaque == project.header_opaque
                    && restore_mounts(&base.records, &project.records).is_some()
            })
        {
            continue;
        }
        if let Err(error) = prepare_geometry(&vfs, manager, &path, &project, bytes.clone()) {
            eprintln!(
                "factory_project_geometry_unavailable path={} {error}",
                path.as_str()
            );
            continue;
        }
        snapshot.insert(path.clone(), bytes);
        projects.push(path);
        shapes.push(project);
    }
    if projects.is_empty() {
        (vfs, projects)
    } else {
        (
            Arc::new(OverlayVfs::from_layers(vec![Arc::new(snapshot), vfs])),
            projects,
        )
    }
}

fn prepare_geometry<R: ResourceRepository>(
    vfs: &Arc<dyn Vfs>,
    manager: &AssetManager<R>,
    path: &NormalizedPath,
    project: &UnitDat,
    bytes: Arc<[u8]>,
) -> Result<MissionAssets, EngineError> {
    let invalid = |message: &str| EngineError::Production(message.into());
    let mut candidate = MemoryVfs::default();
    candidate.insert(path.clone(), bytes);
    let source = OverlayVfs::from_layers(vec![Arc::new(candidate), vfs.clone()]);
    let (mut graph, prototypes, mut report) = build_prototype_graph_report(
        manager.repository(),
        &source,
        &[resource_name(path.as_bytes())],
    );
    extend_graph_report_with_visual_dependencies(
        manager.repository(),
        &mut report,
        &mut graph,
        &prototypes,
    );
    if !report.is_success() {
        return Err(EngineError::PrototypeGraph {
            failures: report.failures,
        });
    }
    if graph.root_unit_components.first() != Some(&project.records) {
        return Err(invalid("project preview records do not match Unit DAT"));
    }
    let assets = manager
        .prepare_mission_assets(&graph.root_prototype_request_spans, &prototypes)
        .map_err(|source| EngineError::AssetPreparation {
            mission: path.as_str().into(),
            source,
        })?;
    let tree = unit_component_tree(&project.records)
        .map_err(|error| EngineError::Production(error.to_string()))?;
    let model_nodes = assets
        .visuals_for_object(0)
        .iter()
        .map(|id| {
            assets
                .visual_by_id(*id)
                .map(|visual| (visual.source_type, visual.model_nodes))
        })
        .collect::<Vec<_>>();
    let mounts_available = model_nodes.len() == project.records.len()
        && matches!(model_nodes.first(), Some(Some((_, nodes))) if *nodes != 0)
        && model_nodes
            .iter()
            .enumerate()
            .skip(1)
            .all(|(index, visual)| {
                let Some((kind, nodes)) = visual else {
                    return false;
                };
                if *kind != Some(PROTOTYPE_TYPE_EXTO) {
                    return true;
                }
                let Some(parent) = tree[index].parent_index else {
                    return false;
                };
                let Some((parent_kind, parent_nodes)) = model_nodes[parent] else {
                    return false;
                };
                *nodes != 0
                    && (parent == 0 || parent_kind == Some(PROTOTYPE_TYPE_EXTO))
                    && usize::try_from(project.records[index].parent_or_link)
                        .is_ok_and(|socket| socket < parent_nodes)
            });
    if !mounts_available {
        return Err(invalid("project has an unavailable model mount"));
    }
    Ok(assets)
}
