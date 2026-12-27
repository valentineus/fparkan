use super::super::{OwnerStageArithmetic, OwnerStageServices};
use crate::{
    control::timeline::owner_mesh::OwnerMesh,
    node_stage::{
        cleanup::NodeCleanupHost,
        owner::{OwnerDamageState, OwnerStage, OwnerStageData, OwnerStageError, OwnerStageRow},
        update::StageEffectServices,
    },
    tests::{
        synthetic_control_device_table_with_providers, synthetic_model_asset, synthetic_node38,
        synthetic_node_provider_row,
    },
    MissionAssets, MissionControlDeviceTableState, MissionControlDeviceTableStatus,
    MissionControlNodeProviderRow, MissionControlNodeProviderTableStatus,
};
use fparkan_msh::{
    animesh_pose::cache::PoseMatrixMesh,
    animesh_scene::{
        bounds::MeshBounds, setter::SceneArithmetic, SceneMatrixRequest, SceneMatrixSlot,
        SceneMatrixSource, SceneTransform,
    },
    node_property::NodePropertyScratch,
    MshError,
};
use fparkan_x87::X87Stack;

// Calls outside this test's non-depleting amount path must never occur.
macro_rules! unexpected_calls {
    ($($name:ident($($arg:ty),* $(,)?) -> $result:ty;)+) => {
        $(fn $name(&mut self, $(_: $arg),*) -> $result {
            panic!("unexpected {}", stringify!($name))
        })+
    };
}

#[derive(Default)]
struct Services {
    maximum_calls: u32,
    cascade_maximum: Option<u32>,
    cleanup_calls: u32,
    effect_lookups: u32,
}

impl NodeCleanupHost for Services {
    type List = ();
    type Listener = ();
    type Interface = ();
    type Error = OwnerStageError;

    fn scene_listener_list(&mut self, _: &mut X87Stack) -> Result<((), u32), OwnerStageError> {
        assert!(self.cascade_maximum.is_some());
        self.cleanup_calls += 1;
        Ok(((), 0))
    }

    unexpected_calls! {
        load_listener((), u32, &mut X87Stack) -> Result<(), OwnerStageError>;
        listener_ordinal((), &mut X87Stack) -> Result<u32, OwnerStageError>;
        query_interface((), u32, &mut X87Stack) -> Result<Option<()>, OwnerStageError>;
        release((), &mut X87Stack) -> Result<(), OwnerStageError>;
    }
}

impl StageEffectServices for Services {
    type Error = OwnerStageError;
    type Anchor = ();
    type Source = ();
    type Object = ();
    type VariantSource = ();
    type OriginCalls = ();
    type EffectCalls = ();

    unexpected_calls! {
        effect_catalog() -> Result<(&[u32], u32), OwnerStageError>;
        descriptor_word(u32, u32) -> Result<u32, OwnerStageError>;
        effect_anchor(&mut SceneArithmetic<'_>) -> Result<Option<()>, OwnerStageError>;
        anchor_words(()) -> Result<[u32; 5], OwnerStageError>;
        anchor_object(()) -> Result<u32, OwnerStageError>;
        anchor_direction(()) -> Result<[u32; 3], OwnerStageError>;
        resolve_effect_source(&mut SceneArithmetic<'_>, (), u32) -> Result<(), OwnerStageError>;
        source_direction(()) -> Result<[u32; 3], OwnerStageError>;
        source_variant_selector(()) -> Result<u32, OwnerStageError>;
        lookup_effect_object(&mut SceneArithmetic<'_>, u32) -> Result<Option<()>, OwnerStageError>;
        query_variant_source(&mut SceneArithmetic<'_>, (), u32) -> Result<Option<()>, OwnerStageError>;
        effect_variant(&mut SceneArithmetic<'_>, (), u32) -> Result<u32, OwnerStageError>;
        effect_origin_calls() -> Result<(), OwnerStageError>;
        effect_origin(&mut SceneArithmetic<'_>, (), &[u8; 8], u32) -> Result<[u32; 4], OwnerStageError>;
        effect_object_flags(&mut SceneArithmetic<'_>, ()) -> Result<u32, OwnerStageError>;
        open_effect_resource(&mut SceneArithmetic<'_>, u32, u32, u32) -> Result<u32, OwnerStageError>;
        effect_manager_calls() -> Result<(), OwnerStageError>;
        create_scene_effect(&mut SceneArithmetic<'_>, (), u32, &[u8; 8], u32) -> Result<(), OwnerStageError>;
        publish_effect_matrix(&mut SceneArithmetic<'_>, u32, u32, &[u32; 16]) -> Result<(), OwnerStageError>;
        publish_effect_scale(&mut SceneArithmetic<'_>, u32, &[u32; 3]) -> Result<(), OwnerStageError>;
    }
}

impl OwnerStageServices for Services {
    fn node_schedule_present(&self) -> bool {
        panic!("unexpected node_schedule_present")
    }

    fn node_maximum(
        &mut self,
        table: &mut MissionControlDeviceTableState,
        ordinal: u32,
        _: &mut X87Stack,
    ) -> Result<u32, OwnerStageError> {
        self.maximum_calls += 1;
        let MissionControlNodeProviderTableStatus::Available(rows) =
            &mut table.node_provider_status
        else {
            panic!("missing live provider rows")
        };
        if let Some(maximum) = self.cascade_maximum {
            assert_eq!(ordinal, 1);
            assert_eq!(rows[1].current_amount_bits, 0);
            return Ok(maximum);
        }
        assert_eq!(ordinal, 0);
        assert_eq!(rows[0].current_amount_bits, 3.0_f32.to_bits());
        rows[0].current_amount_bits = 1.0_f32.to_bits();
        Ok(2.0_f32.to_bits())
    }

    fn provider_effect_index(
        &mut self,
        row: OwnerStageRow,
        _: &MissionControlNodeProviderRow,
    ) -> Result<u32, OwnerStageError> {
        assert!(self.cascade_maximum.is_some());
        assert_eq!(row.index(), 1);
        self.effect_lookups += 1;
        Ok(u32::MAX)
    }

    unexpected_calls! {
        schedule_node_depletion(&mut MissionControlDeviceTableState, &mut OwnerDamageState, &mut X87Stack) -> Result<(), OwnerStageError>;
        recalculate_owner_profile(&mut MissionControlDeviceTableState, &mut X87Stack) -> Result<(), OwnerStageError>;
        notify_pose(&mut PoseMatrixMesh<'_>, &mut MeshBounds, u32, &[u32], &mut SceneArithmetic<'_>) -> Result<(), MshError>;
        scene_matrix_source(&mut SceneTransform, Option<SceneMatrixSlot>, SceneMatrixRequest, &mut SceneArithmetic<'_>) -> Result<SceneMatrixSource, MshError>;
    }
}

mod cascade;

#[test]
fn live_owner_delta_observes_callback_row_and_publishes_to_mesh() {
    let mut row = synthetic_node_provider_row(0, 0, 1.0_f32.to_bits());
    row.current_amount_bits = 4.0_f32.to_bits();
    row.current_flags = Some(0x10);
    let mut table = synthetic_control_device_table_with_providers(
        MissionControlDeviceTableStatus::Available(Vec::new()),
        MissionControlNodeProviderTableStatus::Available(vec![row]),
    );
    table.node_provider_amount_bits = Some(4.0_f32.to_bits());
    let assets = MissionAssets::default();
    let mut mesh = OwnerMesh::default();
    let model = synthetic_model_asset(&[synthetic_node38(0, u16::MAX, [true; 3])]);
    mesh.pose.append_pose_0a460(&model, 0, 0, None).unwrap();
    let mut scratch = NodePropertyScratch::default();
    let mut damage = OwnerDamageState::new();
    let mut services = Services::default();
    let mut cell = 0;
    let mut mxcsr = 0x1f80;
    let mut stack = X87Stack::EMPTY;
    let mut errno = 0x1234_5678;
    {
        let owner = OwnerStageData {
            table: &mut table,
            mesh: &mut mesh,
            assets: &assets,
            scratch: &mut scratch,
        };
        let mut stage = OwnerStage::new(
            owner,
            &mut damage,
            None,
            &mut services,
            OwnerStageArithmetic {
                cell: &mut cell,
                mxcsr: &mut mxcsr,
                sample_scale: 1.0_f32.to_bits(),
            },
        );
        stage
            .apply_node_delta(0, (-1.0_f32).to_bits(), 1, &mut stack, &mut errno)
            .unwrap();
    }
    let MissionControlNodeProviderTableStatus::Available(rows) = &table.node_provider_status else {
        panic!("missing live provider rows")
    };
    assert_eq!(services.maximum_calls, 1);
    assert_eq!(rows[0].current_amount_bits, 1.0_f32.to_bits());
    assert_eq!(rows[0].current_accumulated_delta_bits, (-3.0_f32).to_bits());
    assert_eq!(rows[0].current_type1_value_bits, 0.5_f32.to_bits());
    assert_eq!(rows[0].current_flags, Some(0));
    assert_eq!(table.node_provider_amount_bits, Some(1.0_f32.to_bits()));
    assert!(table.node_provider_dirty);
    assert_eq!(
        mesh.pose.view().properties[0].state.type1_value_bits,
        0.5_f32.to_bits()
    );
    assert_eq!(errno, 0x1234_5678);
}
