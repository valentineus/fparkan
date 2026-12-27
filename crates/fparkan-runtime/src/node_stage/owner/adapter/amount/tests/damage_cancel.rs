use super::*;
use crate::{node_stage::owner::StageScene, MissionControlNodeInitialMeshState};
use fparkan_msh::animesh_scene::SceneTransform;
use fparkan_x87::control::damage_cancel::{cancel_damage_eb70, DamageCancelHost};

struct Live<'a, 'b> {
    stage: &'a mut OwnerStage<'b, Services>,
    blocked: u8,
    after_delta: Option<(u32, bool)>,
    stage_changed: Option<bool>,
}

impl DamageCancelHost for Live<'_, '_> {
    type Error = OwnerStageError;
    fn damage_blocked(&mut self) -> Result<u8, Self::Error> {
        Ok(self.blocked)
    }
    fn node_amount(&mut self) -> Result<u32, Self::Error> {
        self.stage.node_amount_bits()
    }
    fn apply_node_delta(
        &mut self,
        ordinal: u32,
        delta: u32,
        accumulate: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<(), Self::Error> {
        self.stage
            .apply_node_delta(ordinal, delta, accumulate, stack, errno)?;
        self.after_delta = Some((
            self.stage.node_amount_bits()?,
            self.stage.node_stage_requested(),
        ));
        Ok(())
    }
    fn stage_requested(&mut self) -> Result<u8, Self::Error> {
        Ok(u8::from(self.stage.node_stage_requested()))
    }
    fn update_node_stage(
        &mut self,
        ordinal: u32,
        effects: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<(), Self::Error> {
        self.stage_changed = Some(
            self.stage
                .update_node_stage(ordinal, effects, stack, errno)?,
        );
        Ok(())
    }
}

#[test]
fn cancellation_updates_the_same_loaded_row_and_stage() {
    let mut row = synthetic_node_provider_row(0, 0, 1.0_f32.to_bits());
    row.source_row.max_volume = 4.0;
    row.current_amount_bits = 4.0_f32.to_bits();
    row.current_type1_value_bits = 1.0_f32.to_bits();
    row.current_flags = Some(2);
    row.current_stage = 2;
    row.initial_mesh_state = Some(MissionControlNodeInitialMeshState {
        parent_index: -1,
        flags: 2,
        stage_count: 2,
    });
    let mut table = synthetic_control_device_table_with_providers(
        MissionControlDeviceTableStatus::Available(Vec::new()),
        MissionControlNodeProviderTableStatus::Available(vec![row]),
    );
    table.node_provider_amount_bits = Some(2.0_f32.to_bits());
    table.node_provider_dirty = false;
    let assets = MissionAssets::default();
    let mut mesh = OwnerMesh::default();
    let model = synthetic_model_asset(&[synthetic_node38(0, u16::MAX, [true; 3])]);
    mesh.pose.append_pose_0a460(&model, 0, 0, None).unwrap();
    let mut scratch = NodePropertyScratch::default();
    let mut damage = OwnerDamageState::new();
    const ONE: u32 = 0x3f80_0000;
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
    let mut services = Services {
        cascade: true,
        ..Services::default()
    };
    let mut cell = 0;
    let mut mxcsr = 0x1f80;
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0.5_f32.to_bits());
    let mut errno = 0x1234_5678;
    {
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
            OwnerStageArithmetic {
                cell: &mut cell,
                mxcsr: &mut mxcsr,
                sample_scale: ONE,
            },
        );
        let mut host = Live {
            stage: &mut stage,
            blocked: 0,
            after_delta: None,
            stage_changed: None,
        };
        cancel_damage_eb70(&mut host, &mut stack, &mut errno).unwrap();
        assert_eq!(host.after_delta, Some((0, true)));
        assert_eq!(host.stage_changed, Some(true));
    }
    let MissionControlNodeProviderTableStatus::Available(rows) = &table.node_provider_status else {
        panic!("missing live provider rows")
    };
    assert_eq!(rows[0].current_amount_bits, 2.0_f32.to_bits());
    assert_eq!(rows[0].processed_amount_bits, 2.0_f32.to_bits());
    assert_eq!(rows[0].current_stage, 1);
    assert_eq!(mesh.pose.view().properties[0].state.visible_stage, 1);
    assert_eq!(table.node_provider_amount_bits, Some(0));
    assert!(table.node_provider_dirty);
    assert_eq!(services.cleanup_calls, 1);
    assert_eq!(stack.fstp_m32(), 0.5_f32.to_bits());
    assert_eq!(errno, 0x1234_5678);
}
