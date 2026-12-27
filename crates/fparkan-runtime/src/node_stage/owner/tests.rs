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

fn assert_initial_damage(damage: &super::OwnerDamageState) {
    assert_eq!(damage.motion.marker(), 0x3b65c);
    assert_eq!(damage.damage.marker(), 0x3b658);
    assert_eq!((damage.motion.count(), damage.motion.capacity()), (0, 0));
    assert_eq!((damage.damage.count(), damage.damage.capacity()), (0, 0));
    assert_eq!((damage.target_override, damage.effect_counter), (0, 0));
    assert_eq!(damage.damage_multiplier, 0x3f80_0000);
    assert!(damage.node_amount.is_none());
}

#[test]
fn physical_owners_initialize_independent_damage_storage() {
    use crate::control::timeline::owner_mesh::PhysicalOwner;

    let mut first = PhysicalOwner::default();
    let second = PhysicalOwner::default();
    assert_initial_damage(&first.damage);
    assert_initial_damage(&second.damage);
    fparkan_x87::control::detached::queue::append_11c60(&mut first.damage.damage, &[0x5a; 0x48])
        .unwrap();
    first.damage.effect_counter = 17;
    assert_eq!(first.damage.damage.active_row(0), Some(&[0x5a; 0x48]));
    assert_initial_damage(&second.damage);
}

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
    let (row, stage, damage_allocation, motion_allocation) = {
        let (mut owner, damage) =
            OwnerStageData::from_loaded_parts(&mut engine, handle, &mut scratch).unwrap();
        assert_initial_damage(damage);
        fparkan_x87::control::detached::queue::append_11b50(&mut damage.motion, &[0x3c; 0x88])
            .unwrap();
        fparkan_x87::control::detached::queue::append_11c60(&mut damage.damage, &[0x5a; 0x48])
            .unwrap();
        damage.target_override = 0x1234;
        damage.effect_counter = 17;
        damage.damage_multiplier = 2.0_f32.to_bits();
        let damage_allocation = damage.damage.allocation_identity();
        let motion_allocation = damage.motion.allocation_identity();
        assert_eq!(owner.body_clock.unwrap().now, 0x42c8_0000);
        assert_eq!(owner.first_component(0), 0);
        assert!(owner.count_component(0) > 0);
        let row = owner.bind_provider(0).unwrap();
        let stage = owner.borrowed_provider(row).unwrap().current_stage ^ 1;
        owner
            .write_provider(row.index(), StageProviderField::Stage, stage)
            .unwrap();
        owner.set_mesh_stage(0, stage).unwrap();
        (row, stage, damage_allocation, motion_allocation)
    };
    {
        let (owner, damage) =
            OwnerStageData::from_loaded_parts(&mut engine, handle, &mut scratch).unwrap();
        assert_eq!(owner.body_clock.unwrap().now, 0x42c8_0000);
        assert_eq!(owner.borrowed_provider(row).unwrap().current_stage, stage);
        assert_eq!(
            owner.mesh.pose.view().properties[0].state.visible_stage,
            stage
        );
        assert_eq!(damage.damage.active_row(0), Some(&[0x5a; 0x48]));
        assert_eq!(damage.motion.active_row(0), Some(&[0x3c; 0x88]));
        assert_eq!(damage.damage.allocation_identity(), damage_allocation);
        assert_eq!(damage.motion.allocation_identity(), motion_allocation);
        assert_eq!(
            (damage.target_override, damage.effect_counter),
            (0x1234, 17)
        );
        assert_eq!(damage.damage_multiplier, 2.0_f32.to_bits());
    }

    // The retired allocation may remain resident. The world gate rejects it.
    fparkan_world::request_delete(&mut engine.world, handle).unwrap();
    let next = fparkan_world::construct_replacement(
        &mut engine.world,
        fparkan_world::ObjectDraft { original_id: None },
    )
    .unwrap();
    assert_eq!(next.slot, handle.slot);
    assert_ne!(next.generation, handle.generation);
    assert!(matches!(
        OwnerStageData::from_loaded_parts(&mut engine, handle, &mut scratch),
        Err(OwnerStageError::Missing {
            field: "live Control owner",
            ..
        })
    ));
    assert!(OwnerStageData::from_loaded(&mut engine, next, &mut scratch).is_err());
    assert!(OwnerStageData::from_loaded_parts(&mut engine, next, &mut scratch).is_err());
}
