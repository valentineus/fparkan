use super::{OwnerStageData, OwnerStageError};
use crate::{
    create, load_gameplay_mission, node_stage::update::StageProviderField, EngineServices,
    MissionMode, MissionRequest, MissionStartupInput, OriginalObjectId,
};
use fparkan_msh::node_property::NodePropertyScratch;
use fparkan_vfs::DirectoryVfs;
use fparkan_x87::control::pose::{
    activation::{
        fallback_activation_words_01220, ActivationHistory, ActivationRecord, ActivationScale,
    },
    body_step::{BodyStepMotion, BodyStepState},
    clock::BodyClock,
    interpolation::PoseInterpolationState,
    supports::{ActiveSupportContacts, SupportGroup, SupportState},
    transition::OwnerPhaseState,
};
use std::sync::Arc;

/// Synthetic physical body for tests of the owner projection.
pub(in crate::node_stage) fn body_with_clock(
    now: u32,
) -> crate::control::timeline::owner_mesh::BodyOwner {
    use crate::control::timeline::owner_mesh::BodyOwner;

    mod owner_packet {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tools/oracle/control_body_step_owner.rs"
        ));
    }

    let body = owner_packet::read_owner(&[0; owner_packet::OWNER_BYTES], true, false);
    BodyOwner::new(
        BodyClock {
            now,
            ..BodyClock::new()
        },
        body,
        ActivationScale {
            scale: [0x3f80_0000; 3],
            product: 0x3f80_0000,
            metrics: [0; 3],
        },
        ActivationHistory {
            state_index: 0,
            backing: None,
            length: 0,
            capacity: 0,
            physical_count: 0,
            current: ActivationRecord {
                words: fallback_activation_words_01220(),
                contacts: ActiveSupportContacts::Raw(0),
            },
        },
        SupportState {
            default_key: [0; 5],
            contact_count: 0,
            group_count: 0,
            physical_group_count: 0,
            groups: Vec::new(),
            fallback: SupportGroup::fallback_01220(),
            references: Vec::new(),
            reference_count: 0,
            reference_capacity: 0,
            scale: [0x3f80_0000; 3],
        },
    )
}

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
    {
        let physical = engine
            .loaded
            .as_mut()
            .unwrap()
            .control_meshes
            .get_mut(&handle)
            .unwrap()
            .as_mut()
            .unwrap();
        physical.body = Some(Box::new(body_with_clock(0x42c8_0000)));
    }
    let mut scratch = NodePropertyScratch::default();
    let (row, stage) = {
        let mut owner = OwnerStageData::from_loaded(&mut engine, handle, &mut scratch).unwrap();
        assert_eq!(owner.body_clock.unwrap().now, 0x42c8_0000);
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
        assert_eq!(owner.body_clock.unwrap().now, 0x42c8_0000);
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
