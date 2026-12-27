//! Exercise +0x10030 from the physical refresh on the same owner.

use super::*;
use crate::{
    control::globals::ControlGlobals,
    MissionControlOwnerProfileLoadProjectionUnavailableReason as Reason,
};

type Coefficients = Result<Option<[u32; 2]>, Reason>;

#[test]
fn physical_record_uses_live_sphere_and_amount() {
    // Expected words are root amount, ratio and accumulated delta.
    exercise(
        3,
        Ok(Some([0x3f00_0000, 0])),
        Some([0x3fc0_0000, 0x3ec0_0000, 0x4020_0000]),
        false,
    );
    exercise(3, Ok(None), Some([ONE, 0x3e80_0000, 0x4000_0000]), false);
    exercise(4, Ok(Some([ONE, 0])), None, false);
    exercise(3, Err(Reason::MissingProfileCacheOnInto), None, false);
    // The self and disabled-row guards precede any coefficient read.
    exercise(3, Err(Reason::MissingProfileCacheOnInto), None, true);
}

fn exercise(kind: u32, coefficients: Coefficients, expected: Option<[u32; 3]>, guarded: bool) {
    let mut row = synthetic_node_provider_row(0, 0, 0.5_f32.to_bits());
    row.source_row.max_volume = 4.0;
    row.current_amount_bits = 2.0_f32.to_bits();
    row.current_accumulated_delta_bits = 3.0_f32.to_bits();
    let root_flags = if guarded { 0x12 } else { 2 };
    row.current_flags = Some(root_flags);
    row.initial_mesh_state = Some(crate::MissionControlNodeInitialMeshState {
        parent_index: -1,
        flags: root_flags,
        stage_count: 2,
    });
    let mut child = synthetic_node_provider_row(0, 1, ONE);
    child.source_row.max_volume = 4.0;
    child.current_amount_bits = 4.0_f32.to_bits();
    child.current_accumulated_delta_bits = 7.0_f32.to_bits();
    child.current_flags = Some(2);
    child.initial_mesh_state = Some(crate::MissionControlNodeInitialMeshState {
        parent_index: 0,
        flags: 2,
        stage_count: 2,
    });
    let source = row.source.clone();
    let mut table = synthetic_control_device_table_with_providers(
        MissionControlDeviceTableStatus::Available(Vec::new()),
        MissionControlNodeProviderTableStatus::Available(vec![row, child]),
    );
    table.node_provider_amount_bits = Some(6.0_f32.to_bits());
    table.projectile_resistance = coefficients.clone();
    if guarded {
        table.native_control_class = Some(crate::MissionControlClassProjection {
            class_id: 9,
            source: crate::MissionControlClassSource::RootPrototypeFourCc {
                source_type: crate::CONTROL_CLASS_SOURCE_BULL,
            },
        });
    }
    let mut model = synthetic_model_asset(&[
        synthetic_node38(0, u16::MAX, [true; 3]),
        synthetic_node38(0, 0, [true; 3]),
    ]);
    model.res2_bounds = Some(Res2BoundsHeader {
        corners: [[0; 3]; 8],
        extents: [0; 7],
    });
    model.slots[0].sphere_center = [0.0; 3];
    model.slots[0].sphere_radius = 2.0;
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
        view.caches[0].valid = 1;
        view.interpolation.dirty = 0;
        *view.world_dirty = 0;
    }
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
    record[4..8].copy_from_slice(&0x1234_u32.to_le_bytes());
    record[8..12].copy_from_slice(&1_u32.to_le_bytes());
    record[0x34..0x38].copy_from_slice(&ONE.to_le_bytes());
    record[0x38..0x3c].copy_from_slice(&ONE.to_le_bytes());
    fparkan_x87::control::detached::queue::append_11c60(&mut damage.damage, &record).unwrap();
    let mut services = Services {
        skip_effects: true,
        ..Services::default()
    };
    let mut world = World {
        descriptor_kind: Some(kind),
        ..World::default()
    };
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0.5_f32.to_bits());
    let mut errno = 0x1234_5678;
    let mut cell = 0;
    let mut mxcsr = 0x1f80;
    let owner = OwnerStageData {
        table: &mut table,
        mesh: &mut mesh,
        scale_product: Some(&ONE),
        body_clock: None,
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
    assert_eq!(world.collect_calls, 1);
    assert_eq!(errno, 0x1234_5678);
    if coefficients.is_err() && !guarded {
        // +0x10218 loads the delta before reading the missing coefficient.
        assert_eq!(stack.fstp_m32(), ONE);
    }
    assert_eq!(stack.fstp_m32(), 0.5_f32.to_bits());
    let MissionControlNodeProviderTableStatus::Available(rows) =
        &stage.owner.table.node_provider_status
    else {
        panic!("missing provider rows")
    };
    assert_eq!(
        rows[0].current_accumulated_delta_bits,
        expected.map_or(3.0_f32.to_bits(), |words| words[2])
    );
    // The child is changed only by +0x11130, with accumulation disabled.
    assert_eq!(rows[1].current_accumulated_delta_bits, 7.0_f32.to_bits());
    if coefficients.is_err() && !guarded {
        assert!(matches!(
            result,
            Err(OwnerStageError::ProfileLoad {
                rva: 0x10218,
                reason: Reason::MissingProfileCacheOnInto,
            })
        ));
        assert_eq!(stage.damage.damage.active_row(0), Some(&record));
        assert_eq!(rows[0].current_amount_bits, 2.0_f32.to_bits());
        assert_eq!(rows[1].current_amount_bits, 4.0_f32.to_bits());
        assert_eq!(rows[0].current_flags, Some(root_flags));
        assert_eq!(rows[1].current_flags, Some(2));
        assert_eq!((rows[0].current_stage, rows[1].current_stage), (0, 0));
        assert_eq!(
            stage.owner.table.node_provider_amount_bits,
            Some(6.0_f32.to_bits())
        );
        assert!(!stage.owner.table.node_provider_dirty);
        assert_eq!(
            (stage.services.effect_lookups, stage.services.cleanups),
            (0, 0)
        );
        return;
    }
    result.unwrap();
    assert_eq!(stage.damage.damage.count(), 0);
    if let Some([amount, ratio, _]) = expected {
        assert_eq!(rows[0].current_amount_bits, amount);
        assert_eq!(rows[0].current_type1_value_bits, ratio);
        assert_eq!(rows[0].current_stage, 1);
        assert_eq!(rows[0].processed_amount_bits, amount);
        assert_eq!(rows[0].current_flags, Some(0x202));
        assert_eq!(rows[1].current_amount_bits, 0);
        assert_eq!(rows[1].current_type1_value_bits, 0);
        assert_eq!(rows[1].current_stage, 2);
        assert_eq!(rows[1].processed_amount_bits, 0);
        assert_eq!(rows[1].current_flags, Some(0x312));
        assert_eq!(stage.owner.table.node_provider_amount_bits, Some(amount));
        assert!(stage.owner.table.node_provider_dirty);
        assert_eq!(
            (stage.services.effect_lookups, stage.services.cleanups),
            (2, 2)
        );
        let properties = stage.owner.mesh.pose.view().properties;
        assert_eq!(properties[0].state.type1_value_bits, ratio);
        assert_eq!(properties[1].state.type1_value_bits, 0);
        assert_eq!(properties[0].state.visible_stage, 1);
        assert_eq!(properties[1].state.visible_stage, 1);
    } else {
        assert_eq!(rows[0].current_amount_bits, 2.0_f32.to_bits());
        assert_eq!(rows[1].current_amount_bits, 4.0_f32.to_bits());
        assert_eq!(rows[0].current_flags, Some(root_flags));
        assert_eq!(rows[1].current_flags, Some(2));
        assert_eq!((rows[0].current_stage, rows[1].current_stage), (0, 0));
        assert_eq!(
            stage.owner.table.node_provider_amount_bits,
            Some(6.0_f32.to_bits())
        );
        assert!(!stage.owner.table.node_provider_dirty);
        assert_eq!(
            (stage.services.effect_lookups, stage.services.cleanups),
            (0, 0)
        );
    }
}
