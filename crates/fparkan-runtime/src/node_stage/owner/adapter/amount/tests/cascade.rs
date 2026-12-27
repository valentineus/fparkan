use super::*;
use crate::{
    node_stage::{
        cascade::{propagate_node_stage_11130, StageCascadeContext},
        owner::StageScene,
        update::StageProviderField as Field,
    },
    MissionControlNodeInitialMeshState,
};

// Test-only until the physical pass has a live caller. Both nested operations
// borrow the same owner, x87 stack and CRT errno.
struct Cascade<'a, 'b, 'c> {
    stage: &'a mut OwnerStage<'b, Services>,
    errno: &'c mut u32,
}

impl Cascade<'_, '_, '_> {
    fn read(&self, ordinal: u32, field: Field) -> Result<u32, OwnerStageError> {
        let row = self.stage.owner.resolve_provider(ordinal)?;
        self.stage.owner.read_provider(row, field)
    }
}

impl StageCascadeContext for Cascade<'_, '_, '_> {
    type Error = OwnerStageError;

    fn count(&mut self) -> Result<u32, Self::Error> {
        match &self.stage.owner.table.node_provider_status {
            MissionControlNodeProviderTableStatus::Available(rows) => u32::try_from(rows.len())
                .map_err(|_| OwnerStageError::Missing {
                    rva: 0x11130,
                    field: "provider count",
                }),
            MissionControlNodeProviderTableStatus::Unavailable(reason) => {
                Err(OwnerStageError::ProviderTable {
                    rva: 0x11130,
                    reason: reason.clone(),
                })
            }
        }
    }

    fn stage(&mut self, ordinal: u32) -> Result<u32, Self::Error> {
        self.read(ordinal, Field::Stage)
    }

    fn flags(&mut self, ordinal: u32) -> Result<u32, Self::Error> {
        self.read(ordinal, Field::Flags)
    }

    fn parent(&mut self, ordinal: u32) -> Result<u32, Self::Error> {
        self.read(ordinal, Field::Parent)
    }

    fn amount(&mut self, ordinal: u32) -> Result<u32, Self::Error> {
        self.read(ordinal, Field::Amount)
    }

    fn set_flags(&mut self, ordinal: u32, flags: u32) -> Result<(), Self::Error> {
        let row = self.stage.owner.resolve_provider(ordinal)?;
        self.stage.owner.write_provider(row, Field::Flags, flags)
    }

    fn update(
        &mut self,
        ordinal: u32,
        effects: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        self.stage
            .update_node_stage(ordinal, effects, stack, self.errno)
            .map(|_| ())
    }

    fn apply_delta(
        &mut self,
        ordinal: u32,
        delta: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        self.stage
            .apply_node_delta(ordinal, delta, 0, stack, self.errno)
    }
}

#[test]
fn cascade_uses_the_same_owner_for_parent_and_child() {
    let mut rows = Vec::new();
    for ordinal in 0..2 {
        let mut row = synthetic_node_provider_row(0, ordinal, 1.0_f32.to_bits());
        row.source_row.max_volume = 4.0;
        let flags = if ordinal == 0 { 0x12 } else { 2 };
        row.current_amount_bits = if ordinal == 0 { 0 } else { 4.0_f32.to_bits() };
        row.current_type1_value_bits = if ordinal == 0 { 0 } else { 1.0_f32.to_bits() };
        row.current_stage = if ordinal == 0 { 2 } else { 0 };
        row.current_flags = Some(flags);
        row.initial_mesh_state = Some(MissionControlNodeInitialMeshState {
            parent_index: if ordinal == 0 { -1 } else { 0 },
            flags,
            stage_count: 2,
        });
        rows.push(row);
    }
    let mut table = synthetic_control_device_table_with_providers(
        MissionControlDeviceTableStatus::Available(Vec::new()),
        MissionControlNodeProviderTableStatus::Available(rows),
    );
    table.node_provider_amount_bits = Some(4.0_f32.to_bits());
    let assets = MissionAssets::default();
    let mut mesh = OwnerMesh::default();
    let model = synthetic_model_asset(&[
        synthetic_node38(0, u16::MAX, [true; 3]),
        synthetic_node38(0, 0, [true; 3]),
    ]);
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
    let scale_product = ONE;
    {
        let owner = OwnerStageData {
            table: &mut table,
            mesh: &mut mesh,
            scale_product: Some(&scale_product),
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
                sample_scale: 1.0_f32.to_bits(),
            },
        );
        let mut cascade = Cascade {
            stage: &mut stage,
            errno: &mut errno,
        };
        propagate_node_stage_11130(&mut cascade, 0, 1, &mut stack).unwrap();
    }
    let MissionControlNodeProviderTableStatus::Available(rows) = &table.node_provider_status else {
        panic!("missing live provider rows")
    };
    assert_eq!(services.effect_lookups, 1);
    assert_eq!(services.cleanup_calls, 1);
    assert_eq!(rows[0].current_flags, Some(0x12));
    assert_eq!(rows[1].current_flags, Some(0x312));
    assert_eq!(rows[1].current_stage, 2);
    assert_eq!(rows[1].current_amount_bits, 0);
    assert_eq!(rows[1].processed_amount_bits, 0);
    assert_eq!(rows[1].current_accumulated_delta_bits, 0);
    assert_eq!(rows[1].current_type1_value_bits, 0);
    assert_eq!(mesh.pose.view().properties[1].state.type1_value_bits, 0);
    assert_eq!(mesh.pose.view().properties[1].state.visible_stage, 1);
    assert_eq!(table.node_provider_amount_bits, Some(0));
    assert!(table.node_provider_dirty);
    assert_eq!(stack.fstp_m32(), 0.5_f32.to_bits());
    assert_eq!(errno, 0x1234_5678);
}
