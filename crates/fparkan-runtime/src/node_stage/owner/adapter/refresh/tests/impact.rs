//! Exercise +0x12fe2 through the same owner's scene, mesh and queues.

use super::*;
use crate::{
    control::globals::ControlGlobals, MissionControlOwnerProfile,
    MissionControlOwnerProfileLoadProjection,
};

#[test]
fn detached_child_uses_live_owner_and_clock() {
    exercise(true);
    exercise(false);
}

fn exercise(with_body: bool) {
    let mut root = synthetic_node_provider_row(0, 0, ONE);
    root.current_flags = Some(2);
    root.initial_mesh_state = Some(crate::MissionControlNodeInitialMeshState {
        parent_index: -1,
        flags: 2,
        stage_count: 1,
    });
    let mut child = synthetic_node_provider_row(0, 1, ONE);
    child.current_flags = Some(0x10);
    child.initial_mesh_state = Some(crate::MissionControlNodeInitialMeshState {
        parent_index: 0,
        flags: 0x10,
        stage_count: 1,
    });
    let source = root.source.clone();
    let mut table = synthetic_control_device_table_with_providers(
        MissionControlDeviceTableStatus::Available(Vec::new()),
        MissionControlNodeProviderTableStatus::Available(vec![root, child]),
    );
    table.native_control_class = Some(crate::MissionControlClassProjection {
        class_id: 4,
        source: crate::MissionControlClassSource::RootPrototypeFourCc {
            source_type: crate::CONTROL_CLASS_SOURCE_BTLU,
        },
    });
    table.owner_profile = Some(MissionControlOwnerProfile {
        source: source.clone(),
        unit_component_index: 0,
        native_component_id: 0,
        original_words: [0; 27],
        current_words: [0; 27],
        scalars: Default::default(),
        load_projection: Ok(MissionControlOwnerProfileLoadProjection {
            aggregate_530_bits: 0,
            aggregate_534_bits: 0,
            aggregate_538_bits: 0,
            row_20_bits: vec![ONE, ONE],
        }),
        fca0_projection: Ok(()),
    });
    let mut model = synthetic_model_asset(&[
        synthetic_node38(0, u16::MAX, [true; 3]),
        synthetic_node38(0, 0, [true; 3]),
    ]);
    model.res2_bounds = Some(Res2BoundsHeader {
        corners: [[0; 3]; 8],
        extents: [0; 7],
    });
    model.slots[0].aabb_max = [1.0; 3];
    let model_id = AssetId::<PreparedModel>::new(1);
    let visual = PreparedVisual {
        id: AssetId::new(1),
        mesh: None,
        source_type: None,
        model_id: Some(model_id),
        wear_id: None,
        model_nodes: 2,
        model_slots: 1,
        model_batches: 0,
        material_count: 0,
        material_ids: Vec::new(),
        texture_ids: Vec::new(),
        texture_count: 0,
        lightmap_count: 0,
    };
    let mut assets = MissionAssets::default();
    assets.models.push(PreparedModel {
        id: model_id,
        source,
        validated: model,
        mesh_dependencies: Vec::new(),
    });
    let mut mesh = OwnerMesh::default();
    mesh.append(&assets, Some(&visual), 0, None).unwrap();
    {
        let view = mesh.pose.view();
        for cache in view.caches.iter_mut() {
            cache.valid = 1;
        }
        view.interpolation.dirty = 0;
        *view.world_dirty = 0;
        assert_eq!(view.properties[1].hidden, 0);
    }
    let mut physical = crate::control::timeline::owner_mesh::PhysicalOwner {
        mesh,
        body: with_body.then(|| {
            Box::new(crate::node_stage::owner::tests::body_with_clock(
                0x42c8_0000,
            ))
        }),
        profile_binding: Default::default(),
        ..Default::default()
    };
    let clock_address = physical.body.as_deref().map(|body| &body.clock as *const _);
    let matrix = [ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE];
    let mut transform = SceneTransform {
        parent: None,
        joint: -1,
        provider: None,
        local: matrix,
        relative: matrix,
        world: matrix,
        local_ready: 1,
        relative_ready: 1,
        world_ready: 1,
    };
    let mut scene_id = 0x1234;
    let scene = StageScene {
        registered_id: &mut scene_id,
        transform: &mut transform,
    };
    let mut scratch = NodePropertyScratch::default();
    let mut damage = OwnerDamageState::new();
    let mut record = [0; 0x48];
    record[..4].copy_from_slice(&DESCRIPTOR.to_le_bytes());
    record[8..0x0c].copy_from_slice(&1_u32.to_le_bytes());
    record[0x1c..0x20].copy_from_slice(&0x4000_0000_u32.to_le_bytes());
    record[0x34..0x38].copy_from_slice(&0x42c8_0000_u32.to_le_bytes());
    fparkan_x87::control::detached::queue::append_11c60(&mut damage.damage, &record).unwrap();
    let mut services = Services::default();
    let mut world = World::default();
    let mut stack = X87Stack::EMPTY;
    let mut errno = 0x1234_5678;
    let mut cell = 0;
    let mut mxcsr = 0x1f80;
    let owner = OwnerStageData {
        table: &mut table,
        mesh: &mut physical.mesh,
        scale_product: physical.body.as_deref().map(|body| &body.scale.product),
        body_clock: physical.body.as_deref().map(|body| &body.clock),
        assets: &assets,
        scratch: &mut scratch,
    };
    let mut stage = OwnerStage::new(
        owner,
        &mut damage,
        Some(scene),
        &mut services,
        crate::node_stage::owner::OwnerStageArithmetic {
            cell: &mut cell,
            mxcsr: &mut mxcsr,
            sample_scale: ONE,
        },
    );
    assert_eq!(*stage.scene.as_ref().unwrap().registered_id, 0x1234);
    assert_eq!(stage.damage.damage.active_row(0), Some(&record));
    assert_eq!(
        stage.owner.body_clock.map(|clock| clock as *const _),
        clock_address
    );
    let result = stage.refresh_physical(
        RefreshInterfaces {
            scene: 1,
            queue: 2,
            terrain: 3,
        },
        &ControlGlobals::new(),
        &mut world,
        &mut stack,
        &mut errno,
    );
    if with_body {
        result.unwrap();
        assert_eq!(stage.damage.damage.count(), 0);
        assert_eq!(stage.damage.motion.count(), 1);
        let motion = stage.damage.motion.active_row(0).unwrap();
        assert_eq!(&motion[..4], &0x42c8_0000_u32.to_le_bytes());
        assert_eq!(&motion[0x64..0x68], &1_u32.to_le_bytes());
        assert_eq!(
            stage
                .owner
                .read_provider(1, StageProviderField::Flags)
                .unwrap(),
            0x50
        );
        assert_eq!(stage.owner.mesh.pose.view().properties[1].hidden, 1);
    } else {
        assert!(matches!(
            result,
            Err(OwnerStageError::Missing {
                rva: 0x105fa,
                field: "physical owner clock",
            })
        ));
        assert_eq!(stage.damage.damage.active_row(0), Some(&record));
        assert_eq!(stage.damage.motion.count(), 0);
        assert_eq!(
            stage
                .owner
                .read_provider(1, StageProviderField::Flags)
                .unwrap(),
            0x10
        );
        assert_eq!(stage.owner.mesh.pose.view().properties[1].hidden, 0);
        assert!(world.descriptor_reads > 0);
    }
}
