use super::{OwnerStageData, OwnerStageError};
use crate::{
    create, load_gameplay_mission, node_stage::update::StageProviderField, EngineServices,
    MissionMode, MissionRequest, MissionStartupInput, OriginalObjectId,
};
use fparkan_msh::node_property::NodePropertyScratch;
use fparkan_vfs::DirectoryVfs;
use std::sync::Arc;

#[test]
#[ignore = "requires the original GOG AutoDemo resources"]
fn stage_rows_and_nodes_follow_the_same_live_generation() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT").expect("GOG root");
    let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).unwrap();
    load_gameplay_mission(
        &mut engine,
        MissionRequest {
            key: "MISSIONS/Autodemo.00/data.tma".into(),
            mode: MissionMode::AutoDemo,
        },
        MissionStartupInput {
            queue_time_ms: 0,
            research_creation_gate: false,
        },
        None,
    )
    .unwrap();
    let handle = engine
        .loaded
        .as_ref()
        .unwrap()
        .control_device_tables
        .iter()
        .find(|table| table.original_id == Some(OriginalObjectId(0)))
        .unwrap()
        .handle;
    let mut scratch = NodePropertyScratch::default();
    let (row, stage) = {
        let mut owner = OwnerStageData::from_loaded(&mut engine, handle, &mut scratch).unwrap();
        assert_eq!(owner.first_component(0), 0);
        assert!(owner.count_component(0) > 0);
        let row = owner.bind_provider(0).unwrap();
        let stage = owner.borrowed_provider(row).unwrap().current_stage ^ 1;
        owner
            .write_provider(row.index(), StageProviderField::Stage, stage)
            .unwrap();
        owner.set_mesh_stage(0, stage).unwrap();
        (row, stage)
    };
    {
        let owner = OwnerStageData::from_loaded(&mut engine, handle, &mut scratch).unwrap();
        assert_eq!(owner.borrowed_provider(row).unwrap().current_stage, stage);
        assert_eq!(
            owner.mesh.pose.view().properties[0].state.visible_stage,
            stage
        );
    }

    // Leave the old table and mesh resident to check the world's generation gate.
    fparkan_world::request_delete(&mut engine.world, handle).unwrap();
    let next = fparkan_world::construct_replacement(
        &mut engine.world,
        fparkan_world::ObjectDraft { original_id: None },
    )
    .unwrap();
    assert_eq!(next.slot, handle.slot);
    assert_ne!(next.generation, handle.generation);
    assert!(matches!(
        OwnerStageData::from_loaded(&mut engine, handle, &mut scratch),
        Err(OwnerStageError::Missing {
            field: "live Control owner",
            ..
        })
    ));
    assert!(OwnerStageData::from_loaded(&mut engine, next, &mut scratch).is_err());
}
