//! Reopening the strategic roster filters depleted controllers.

use super::{ActiveCommandView, CommandCamera, CommandPost};
use crate::{create, load_requested_mission, Args, DirectoryVfs, EngineServices};
use fparkan_runtime::{
    frame, starting_cockpit, strategic_buildings::building_rows, strategic_roster::warbot_rows,
};
use std::{path::PathBuf, sync::Arc};

#[test]
#[ignore = "requires licensed mission resources"]
fn reopening_roster_reselects_after_controller_depletion() {
    let root = PathBuf::from(
        std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed mission root"),
    );
    let args = Args::parse(&[
        "--root".into(),
        root.to_string_lossy().into_owned(),
        "--mission".into(),
        "MISSIONS/Single.01/data.tma".into(),
        "--no-audio".into(),
    ])
    .unwrap();
    let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(&root)))).unwrap();
    load_requested_mission(&mut engine, &args).unwrap();
    frame(&mut engine, 1).unwrap();
    let cockpit = starting_cockpit(&engine).unwrap();
    let bunker = building_rows(&engine, cockpit, super::BuildingSection::Bunkers)
        .first()
        .expect("mission bunker")
        .handle;
    let mut view = ActiveCommandView {
        camera: CommandCamera::new(&engine, CommandPost::Bunker(bunker)).expect("live bunker"),
        command_posts: Vec::new(),
        pointer: None,
        toolbar: Default::default(),
        warbots_open: false,
        factory: None,
        building_section: None,
        selected_building: None,
        selected_warbot: None,
        order_input: None,
    };
    let initial = view
        .toggle_warbots(&engine, cockpit)
        .expect("first selection");
    assert_eq!(view.selected_warbot, Some(initial.handle));
    assert!(view.toggle_warbots(&engine, cockpit).is_none());
    assert!(view.toggle_warbots(&engine, cockpit).is_none());
    assert_eq!(view.selected_warbot, Some(initial.handle));
    assert!(view.toggle_warbots(&engine, cockpit).is_none());

    // Model the row snapshot after depletion while the list was closed.
    // The real mission establishes the registered rows and normal open/close path.
    let mut rows = warbot_rows(&engine, cockpit);
    let depleted = rows
        .iter_mut()
        .find(|row| row.handle == initial.handle)
        .unwrap();
    depleted.selectable = false;
    let depleted = *depleted;
    let next = rows
        .iter()
        .find(|row| row.selectable)
        .expect("another warbot")
        .handle;
    assert_eq!(
        view.refresh_warbots(&rows).map(|row| row.handle),
        Some(next)
    );
    assert_eq!(view.selected_warbot, Some(next));
    assert!(view.warbots_open);

    // A manual selection in an open list survives a frame refresh.
    assert!(!view.select_warbot(depleted));
    assert_eq!(view.selected_warbot, Some(initial.handle));
    assert!(view.refresh_warbots(&rows).is_none());
    assert_eq!(view.selected_warbot, Some(initial.handle));
}
