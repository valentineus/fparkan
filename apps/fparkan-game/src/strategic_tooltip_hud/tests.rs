use super::*;
use crate::strategic_buildings_hud::BuildingsFrame;
use fparkan_assets::strategic_buildings::MANUAL_TOOLTIP;
use fparkan_runtime::strategic_buildings::{BuildingRow, BuildingSection};
use fparkan_world::ObjectHandle;

fn buildings(section: BuildingSection, manual_control: bool) -> BuildingsFrame {
    BuildingsFrame {
        section,
        rows: vec![BuildingRow {
            handle: ObjectHandle {
                slot: 0,
                generation: 0,
            },
            class: 0,
            size: 0,
            label: 0,
            durability_percent: None,
            manual_control,
        }],
        selected: None,
    }
}

#[test]
fn bunker_buttons_select_their_loaded_tooltip_labels() {
    let frame = buildings(BuildingSection::Bunkers, true);
    let manual = frame.tooltip([136.0, 25.0]).unwrap();
    assert_eq!(manual, MANUAL_TOOLTIP);
    let index = panel_label(manual).expect("manual button must select a loaded label");
    assert_eq!(index, TOOLTIP_IDS.len());
    assert_eq!(CARD_LABELS[index - TOOLTIP_IDS.len()], MANUAL_TOOLTIP);

    let command = frame.tooltip([102.0, 25.0]).unwrap();
    assert_eq!(command, COMMAND_TOOLTIP);
    assert_eq!(panel_label(command), Some(BUNKER_OFFSET));
    assert_eq!(frame.tooltip([136.0, 39.0]), None);
    assert_eq!(
        buildings(BuildingSection::Bunkers, false).tooltip([136.0, 25.0]),
        None
    );
    assert_eq!(
        buildings(BuildingSection::Other, true).tooltip([136.0, 25.0]),
        None
    );
}

#[test]
fn factory_tooltip_indices_keep_their_atlas_offsets() {
    for (index, id) in strategic_factory::TOOLTIP_IDS.into_iter().enumerate() {
        assert_eq!(panel_label(id), Some(FACTORY_OFFSET + index));
    }
    assert_eq!(panel_label(u32::MAX), None);
}

#[test]
#[ignore = "requires licensed GOG mission resources"]
fn licensed_two_fortresses_bunker_manual_tooltip() {
    use crate::{create, load_requested_mission, Args, DirectoryVfs, EngineServices};
    use fparkan_runtime::{frame, starting_cockpit, strategic_buildings::building_rows};
    use std::sync::Arc;

    let root = std::path::PathBuf::from(
        std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("licensed root"),
    );
    let args = Args::parse(&[
        "--root".into(),
        root.to_string_lossy().into_owned(),
        "--mission".into(),
        "MISSIONS/Single.01/data.tma".into(),
    ])
    .unwrap();
    let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(&root)))).unwrap();
    load_requested_mission(&mut engine, &args).unwrap();
    frame(&mut engine, 1).unwrap();
    let cockpit = starting_cockpit(&engine).unwrap();
    let rows = building_rows(&engine, cockpit, BuildingSection::Bunkers);
    let row = rows
        .iter()
        .take(fparkan_assets::strategic_buildings::VISIBLE_ROWS)
        .position(|row| row.manual_control)
        .expect("mission must expose a visible manually controllable bunker");
    let frame = BuildingsFrame {
        section: BuildingSection::Bunkers,
        rows,
        selected: None,
    };
    let y = 25.0 + 20.0 * row as f32;
    let manual = frame.tooltip([136.0, y]).unwrap();
    assert_eq!(manual, MANUAL_TOOLTIP);
    let index = panel_label(manual).expect("manual label must be drawn");
    assert_eq!(CARD_LABELS[index - TOOLTIP_IDS.len()], manual);
    assert_eq!(
        panel_label(frame.tooltip([102.0, y]).unwrap()),
        Some(BUNKER_OFFSET)
    );
    assert_eq!(frame.tooltip([136.0, y + 14.0]), None);
}
