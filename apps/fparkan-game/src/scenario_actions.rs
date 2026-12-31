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

// The factory card is opened as a UI precondition; all three actions go through
// the same pointer handler used by the game. The mission owns the order.
#[test]
#[ignore = "requires licensed mission resources"]
fn browsing_a_factory_project_preserves_the_active_order() {
    use fparkan_assets::strategic_factory::{FactoryAction, VISIBLE_PLANTS};
    use fparkan_runtime::factory_panel_plants;
    use winit::event::MouseButton;

    fn click(app: &mut crate::StaticVulkanApp, pointer: [f32; 2]) {
        app.command_view.as_mut().expect("strategic view").pointer = Some(pointer);
        app.click_strategy(MouseButton::Left);
    }

    let mut exercised = 0;
    for key in [
        "MISSIONS/Single.01/data.tma",
        "MISSIONS/CAMPAIGN/CAMPAIGN.01/Mission.01/data.tma",
    ] {
        let (engine, cockpit) = load(key);
        let now = 100;
        let plants = factory_panel_plants(&engine, cockpit, now);
        let Some(index) = plants.iter().take(VISIBLE_PLANTS).position(|plant| {
            plant.projects.len() >= 2
                && plant.free_minds > 0
                && plant.active_project.is_none()
                && !plant.batch
        }) else {
            eprintln!("{key}: no idle visible factory with two projects and a free mind");
            continue;
        };
        let handle = plants[index].handle;
        let first = plants[index].projects[0];
        let other = plants[index].projects[1];
        assert_ne!(first, other);

        // Reuse the ordinary app fixture without a window or audio device.
        let (mut app, _) = crate::tests::clock_test_app(None);
        app.mission_engine = Some(engine);
        app.cockpit = Some(cockpit);
        app.simulation_time_ms = now;
        if !app.open_strategy() {
            eprintln!("{key}: strategic command post unavailable");
            continue;
        }
        app.command_view.as_mut().unwrap().factory = Some(Default::default());
        let initial = app.strategic_factory_frame(now).expect("factory card");
        if initial.plants[initial.active_plant].handle != handle {
            let pointer = [52.0, 172.0 + 20.0 * index as f32];
            assert_eq!(
                initial.controls().hit_test(pointer),
                Some(FactoryAction::Plant(index))
            );
            click(&mut app, pointer);
        }
        let initial = app.strategic_factory_frame(now).expect("selected factory");
        assert_eq!(initial.plants[initial.active_plant].handle, handle);
        assert_eq!(initial.scheme(), Some(first));
        let build = [315.0, 151.0];
        assert_eq!(
            initial.controls().hit_test(build),
            Some(FactoryAction::Build)
        );
        click(&mut app, build);

        // Advance the real mission before switching cards. At a fixed later
        // clock, a cancel/restart would lose this observable progress.
        for elapsed in [500, 1_000, 1_500, 2_000, 2_500] {
            app.simulation_time_ms = now + elapsed;
            frame(
                app.mission_engine.as_mut().expect("loaded mission"),
                app.simulation_time_ms,
            )
            .expect("advance factory production");
        }
        let now = app.simulation_time_ms;
        let pending = app.strategic_factory_frame(now).expect("pending order");
        let order = pending.plants[pending.active_plant].clone();
        assert_eq!(order.active_project, Some(first));
        assert!(
            matches!(order.progress, Some(1..=99)),
            "progress: {:?}",
            order.progress
        );
        let project = [85.0, 126.0];
        assert_eq!(
            pending.controls().hit_test(project),
            Some(FactoryAction::Project(1))
        );
        click(&mut app, project);
        let browsing = app.strategic_factory_frame(now).expect("browsed project");
        assert_eq!(browsing.scheme(), Some(other));
        assert!(!browsing.viewing_active);
        assert_eq!(browsing.plants[browsing.active_plant], order);

        let active = [187.0, 126.0];
        assert_eq!(
            browsing.controls().hit_test(active),
            Some(FactoryAction::ActiveProject)
        );
        click(&mut app, active);
        let current = app.strategic_factory_frame(now).expect("current project");
        assert!(current.viewing_active);
        assert_eq!(current.scheme(), Some(first));
        assert_eq!(current.plants[current.active_plant], order);
        eprintln!("{key}: factory order and card switching exercised");
        exercised += 1;
    }
    assert!(
        exercised > 0,
        "no mission supplied a usable factory scenario"
    );
}
