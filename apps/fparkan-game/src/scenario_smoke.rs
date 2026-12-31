//! Opt-in licensed scenario diagnostics through the application's normal loader and frame path.

use crate::{create, load_requested_mission, Args, DirectoryVfs, Engine, EngineServices};
use fparkan_assets::mission_catalog::list_mission_keys;
use fparkan_runtime::{
    factory_panel_plants, factory_panel_project, frame, loaded_mission_script_outcome,
    satellite_contacts, starting_cockpit, starting_player_weapons, strategic_buildings,
    strategic_roster, FrameResult,
};
use fparkan_world::ObjectHandle;
use serde::Serialize;
use std::{collections::HashSet, sync::Arc};

#[derive(Serialize)]
struct UiSample {
    bunker_rows: usize,
    manual_bunkers: usize,
    other_building_rows: usize,
    warbot_rows: usize,
    factory_rows: usize,
    factory_projects: usize,
    factory_projects_resolved: usize,
    starting_weapons: usize,
    map_extent: Option<f32>,
    map_buildings: Option<usize>,
    map_units: Option<usize>,
}

#[derive(Serialize)]
struct FrameSample {
    queue_ms: u32,
    tick: u64,
    objects: usize,
    world_events: usize,
    mission_event: bool,
    clan_notices: usize,
    outcome: String,
    // A missing cockpit is reported without assuming the mission requires one.
    ui: Option<UiSample>,
}

fn sample(
    engine: &Engine,
    result: &FrameResult,
    queue_ms: u32,
    issues: &mut Vec<String>,
) -> FrameSample {
    let live: HashSet<ObjectHandle> = result.snapshot.objects.iter().copied().collect();
    let mut check_rows = |name: &str, handles: Vec<ObjectHandle>| {
        let mut seen = HashSet::new();
        for handle in handles {
            if !seen.insert(handle) {
                issues.push(format!("{name}: duplicate handle {handle:?}"));
            }
            if !live.contains(&handle) {
                issues.push(format!("{name}: handle absent from frame {handle:?}"));
            }
        }
    };
    let ui = starting_cockpit(engine).map(|cockpit| {
        let bunkers = strategic_buildings::building_rows(
            engine,
            cockpit,
            strategic_buildings::BuildingSection::Bunkers,
        );
        let buildings = strategic_buildings::building_rows(
            engine,
            cockpit,
            strategic_buildings::BuildingSection::Other,
        );
        let warbots = strategic_roster::warbot_rows(engine, cockpit);
        let factories = factory_panel_plants(engine, cockpit, queue_ms);
        check_rows("bunkers", bunkers.iter().map(|row| row.handle).collect());
        check_rows(
            "buildings",
            buildings.iter().map(|row| row.handle).collect(),
        );
        check_rows("warbots", warbots.iter().map(|row| row.handle).collect());
        check_rows(
            "factories",
            factories.iter().map(|row| row.handle).collect(),
        );
        let projects = factories.iter().flat_map(|plant| {
            plant
                .projects
                .iter()
                .map(move |&scheme| (plant.handle, scheme))
        });
        let mut project_count = 0;
        let mut project_resolved = 0;
        for (plant, scheme) in projects {
            project_count += 1;
            if factory_panel_project(engine, scheme, Some(plant)).is_some() {
                project_resolved += 1;
            }
        }
        let extent = satellite_contacts::landscape_extent(engine);
        UiSample {
            bunker_rows: bunkers.len(),
            manual_bunkers: bunkers.iter().filter(|row| row.manual_control).count(),
            other_building_rows: buildings.len(),
            warbot_rows: warbots.len(),
            factory_rows: factories.len(),
            factory_projects: project_count,
            factory_projects_resolved: project_resolved,
            starting_weapons: starting_player_weapons(engine, cockpit).weapons().len(),
            map_extent: extent,
            map_buildings: extent.map(|extent| {
                satellite_contacts::visible_buildings(engine, cockpit, extent, None).count()
            }),
            map_units: extent.map(|extent| {
                satellite_contacts::visible_units(engine, cockpit, extent, None).count()
            }),
        }
    });
    FrameSample {
        queue_ms,
        tick: result.snapshot.tick.0,
        objects: result.snapshot.objects.len(),
        world_events: result.snapshot.events.len(),
        mission_event: result.mission_event.is_some(),
        clan_notices: result.clan_notices.len(),
        outcome: format!("{:?}", loaded_mission_script_outcome(engine)),
        ui,
    }
}

fn run_mission(root: &std::path::Path, key: &str) -> Result<serde_json::Value, String> {
    let args = Args::parse(&[
        "--root".into(),
        root.to_string_lossy().into_owned(),
        "--mission".into(),
        key.into(),
        "--no-audio".into(),
    ])?;
    let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root))))
        .map_err(|error| format!("create: {error}"))?;
    let loaded =
        load_requested_mission(&mut engine, &args).map_err(|error| format!("load: {error}"))?;
    let prepared = fparkan_runtime::prepared_warbot_weapons(&engine);
    let (prepared_warbots, prepared_weapons) = prepared
        .fold((0usize, 0usize), |(units, weapons), (_, bank)| {
            (units + 1, weapons + bank.weapons().len())
        });
    let mut samples = Vec::new();
    let mut issues = Vec::new();
    // Discrete smoke samples only. These are not a continuous gameplay trace.
    for queue_ms in [1, 17, 1_000] {
        let result = match frame(&mut engine, queue_ms) {
            Ok(result) => result,
            Err(error) => {
                issues.push(format!("frame {queue_ms}: {error}"));
                break;
            }
        };
        if let Some(error) = &result.production_failure {
            issues.push(format!("production {queue_ms}: {error}"));
        }
        samples.push(sample(&engine, &result, queue_ms, &mut issues));
    }
    Ok(serde_json::json!({
        "key": key,
        "registered_objects": loaded.registered_objects,
        "prepared_warbots": prepared_warbots,
        "prepared_weapons": prepared_weapons,
        "samples": samples,
        "issues": issues,
    }))
}

#[test]
#[ignore = "requires licensed mission resources; diagnostic smoke only"]
fn licensed_mission_ui_state_smoke() {
    let root = std::path::PathBuf::from(
        std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed mission root"),
    );
    let keys = list_mission_keys(&DirectoryVfs::new(&root)).expect("list missions");
    assert_eq!(keys.len(), 29, "expected the Part 1 mission catalog");
    let mut failures = 0;
    for key in &keys {
        match run_mission(&root, key) {
            Ok(report) => {
                if !report["issues"].as_array().expect("issue list").is_empty() {
                    failures += 1;
                }
                println!("scenario_smoke {report}");
            }
            Err(error) => {
                failures += 1;
                println!(
                    "scenario_smoke {}",
                    serde_json::json!({"key": key, "error": error})
                );
            }
        }
    }
    println!(
        "scenario_smoke_summary {}",
        serde_json::json!({"missions": keys.len(), "failed": failures})
    );
    assert_eq!(failures, 0, "scenario smoke reported failures");
}
