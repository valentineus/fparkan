//! Regression for the strategic toolbar's disabled Warbots button.

use super::{ActiveCommandView, BuildingSection, CommandCamera, CommandPost};
use crate::{create, load_requested_mission, Args, DirectoryVfs, Engine, EngineServices};
use fparkan_runtime::{frame, starting_cockpit, StartingCockpit};
use std::{path::PathBuf, sync::Arc};

fn load(key: &str) -> (Engine, StartingCockpit) {
    let root = PathBuf::from(
        std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed mission root"),
    );
    let args = Args::parse(&[
        "--root".into(),
        root.to_string_lossy().into_owned(),
        "--mission".into(),
        key.into(),
        "--no-audio".into(),
    ])
    .unwrap();
    let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(&root)))).unwrap();
    load_requested_mission(&mut engine, &args).unwrap();
    frame(&mut engine, 1).unwrap();
    let cockpit = starting_cockpit(&engine).unwrap();
    (engine, cockpit)
}

fn view_with_bunkers(engine: &Engine, cockpit: StartingCockpit) -> ActiveCommandView {
    let rows = fparkan_runtime::strategic_buildings::building_rows(
        engine,
        cockpit,
        BuildingSection::Bunkers,
    );
    let post = CommandPost::Bunker(rows.first().expect("mission bunker").handle);
    let mut view = ActiveCommandView {
        camera: CommandCamera::new(engine, post).expect("live bunker"),
        command_posts: Vec::new(),
        pointer: None,
        toolbar: Default::default(),
        warbots_open: false,
        factory: None,
        building_section: Some(BuildingSection::Bunkers),
        selected_building: None,
        selected_warbot: None,
        order_input: None,
    };
    view.refresh_building_selection(&rows)
        .expect("first bunker selected");
    view
}

#[test]
#[ignore = "requires licensed mission resources"]
fn disabled_warbots_preserves_the_open_bunker_list() {
    let (engine, cockpit) = load("MISSIONS/CAMPAIGN/CAMPAIGN.01/Mission.01/data.tma");
    assert!(!fparkan_runtime::strategic_toolbar::available_sections(&engine, cockpit)[0]);
    let mut view = view_with_bunkers(&engine, cockpit);
    let selected = view.selected_building.expect("selected bunker");
    assert!(view.toggle_warbots(&engine, cockpit).is_none());
    assert_eq!(view.building_section, Some(BuildingSection::Bunkers));
    assert_eq!(view.selected_building, Some(selected));
    assert!(!view.warbots_open);
}

#[test]
#[ignore = "requires licensed mission resources"]
fn available_warbots_still_opens_and_closes_the_list() {
    let (engine, cockpit) = load("MISSIONS/Single.01/data.tma");
    assert!(fparkan_runtime::strategic_toolbar::available_sections(&engine, cockpit)[0]);
    let mut view = view_with_bunkers(&engine, cockpit);
    let row = view
        .toggle_warbots(&engine, cockpit)
        .expect("selected warbot");
    assert!(view.warbots_open);
    assert_eq!(view.selected_warbot, Some(row.handle));
    assert_eq!(view.building_section, None);
    assert_eq!(view.selected_building, None);
    assert!(view.toggle_warbots(&engine, cockpit).is_none());
    assert!(!view.warbots_open);
}
