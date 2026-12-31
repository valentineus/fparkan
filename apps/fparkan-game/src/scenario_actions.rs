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

// Exercise the factory card's actual action handlers against a loaded mission.
#[test]
#[ignore = "requires licensed mission resources"]
fn cancel_factory_order_returns_card_to_first_recent_project() {
    use super::FactorySelection;
    use fparkan_assets::strategic_factory::FactoryAction;
    use fparkan_runtime::{factory_panel_plants, order_clan_factory_scheme};

    let (mut engine, cockpit) = load("MISSIONS/Single.01/data.tma");
    let mut selection = FactorySelection::default();
    let initial = selection
        .frame(factory_panel_plants(&engine, cockpit, 100), 100, false)
        .expect("factory card");
    let plant = &initial.plants[initial.active_plant];
    let first = plant.projects[0];
    let other = plant.projects[1];
    assert_ne!(first, other);
    order_clan_factory_scheme(&mut engine, cockpit, plant.handle, first, 100).unwrap();

    let pending = selection
        .frame(factory_panel_plants(&engine, cockpit, 101), 101, false)
        .expect("pending factory card");
    assert_eq!(
        pending.controls().hit_test([85.0, 126.0]),
        Some(FactoryAction::Project(1))
    );
    selection.select_project(other, 102);
    let browsing = selection
        .frame(factory_panel_plants(&engine, cockpit, 103), 103, false)
        .expect("browsing factory card");
    assert_eq!(browsing.scheme(), Some(other));
    assert_eq!(
        browsing.controls().hit_test([315.0, 151.0]),
        Some(FactoryAction::Cancel)
    );
    selection
        .cancel_order(
            &mut engine,
            cockpit,
            &browsing.plants[browsing.active_plant],
            104,
        )
        .unwrap();
    let idle = selection
        .frame(factory_panel_plants(&engine, cockpit, 105), 105, false)
        .expect("idle factory card");
    assert_eq!(idle.scheme(), Some(first));
    assert!(!idle.viewing_active);
    assert_eq!(idle.model_started_ms, 104);
    assert_eq!(idle.plants[idle.active_plant].active_project, None);

    // A rejected cancellation leaves the card and its clock untouched.
    selection.select_project(other, 106);
    assert!(selection
        .cancel_order(&mut engine, cockpit, &idle.plants[idle.active_plant], 107)
        .is_err());
    let after_error = selection
        .frame(factory_panel_plants(&engine, cockpit, 108), 108, false)
        .expect("factory card after rejected cancellation");
    assert_eq!(after_error.scheme(), Some(other));
    assert_eq!(after_error.model_started_ms, 106);
}
