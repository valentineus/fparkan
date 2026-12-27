use super::*;
use crate::{
    control::timeline::owner_mesh::OwnerMesh,
    node_stage::{
        cleanup::NodeCleanupHost,
        owner::{OwnerDamageState, OwnerStageData, OwnerStageRow, StageScene},
        update::StageEffectServices,
    },
    tests::{
        synthetic_control_device_table_with_providers, synthetic_model_asset, synthetic_node38,
        synthetic_node_provider_row,
    },
    MissionAssets, MissionControlDeviceTableState, MissionControlDeviceTableStatus,
    MissionControlNodeProviderRow, MissionControlNodeProviderTableStatus,
};
use fparkan_assets::{AssetId, PreparedModel, PreparedVisual};
use fparkan_msh::{
    animesh_pose::cache::PoseMatrixMesh,
    animesh_scene::{
        bounds::{MeshBounds, Res2BoundsHeader},
        setter::SceneArithmetic,
        SceneMatrixRequest, SceneMatrixSlot, SceneMatrixSource, SceneTransform,
    },
    node_property::NodePropertyScratch,
    MshError,
};

mod detached_tick;
mod dispatch;
mod impact;
mod physical_impact;

const ONE: u32 = 0x3f80_0000;
const DESCRIPTOR: u32 = 0x00c0_ffee;

macro_rules! unexpected_calls {
    ($($name:ident($($arg:ty),* $(,)?) -> $result:ty;)+) => {
        $(fn $name(&mut self, $(_: $arg),*) -> $result {
            panic!("unexpected {}", stringify!($name))
        })+
    };
}

mod registered_damage;

#[derive(Default)]
struct Services {
    created: u32,
    published: u32,
    skip_effects: bool,
    effect_lookups: u32,
    cleanups: u32,
}

impl NodeCleanupHost for Services {
    type List = ();
    type Listener = ();
    type Interface = ();
    type Error = OwnerStageError;

    fn scene_listener_list(&mut self, _: &mut X87Stack) -> Result<((), u32), Self::Error> {
        self.cleanups += 1;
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

    fn effect_catalog(&mut self) -> Result<(&[u32], u32), Self::Error> {
        Ok((&[DESCRIPTOR], 1))
    }
    fn descriptor_word(&mut self, descriptor: u32, offset: u32) -> Result<u32, Self::Error> {
        assert_eq!(descriptor, DESCRIPTOR);
        Ok(match offset {
            8 => ONE,
            0x14 => 1,
            _ => 0,
        })
    }
    fn effect_anchor(&mut self, _: &mut SceneArithmetic<'_>) -> Result<Option<()>, Self::Error> {
        Ok(None)
    }
    fn lookup_effect_object(
        &mut self,
        _: &mut SceneArithmetic<'_>,
        _: u32,
    ) -> Result<Option<()>, Self::Error> {
        Ok(None)
    }
    fn effect_origin_calls(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
    fn effect_origin(
        &mut self,
        _: &mut SceneArithmetic<'_>,
        _: (),
        _: &[u8; 8],
        _: u32,
    ) -> Result<[u32; 4], Self::Error> {
        Ok([0, 0, 0, ONE])
    }
    fn open_effect_resource(
        &mut self,
        _: &mut SceneArithmetic<'_>,
        _: u32,
        _: u32,
        _: u32,
    ) -> Result<u32, OwnerStageError> {
        Ok(u32::MAX)
    }
    fn effect_manager_calls(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
    fn create_scene_effect(
        &mut self,
        _: &mut SceneArithmetic<'_>,
        _: (),
        _: u32,
        _: &[u8; 8],
        _: u32,
    ) -> Result<(), Self::Error> {
        self.created += 1;
        Ok(())
    }
    fn publish_effect_matrix(
        &mut self,
        _: &mut SceneArithmetic<'_>,
        _: u32,
        _: u32,
        _: &[u32; 16],
    ) -> Result<(), Self::Error> {
        self.published += 1;
        Ok(())
    }
    fn publish_effect_scale(
        &mut self,
        _: &mut SceneArithmetic<'_>,
        _: u32,
        _: &[u32; 3],
    ) -> Result<(), Self::Error> {
        Ok(())
    }

    unexpected_calls! {
        anchor_words(()) -> Result<[u32; 5], OwnerStageError>;
        anchor_object(()) -> Result<u32, OwnerStageError>;
        anchor_direction(()) -> Result<[u32; 3], OwnerStageError>;
        resolve_effect_source(&mut SceneArithmetic<'_>, (), u32) -> Result<(), OwnerStageError>;
        source_direction(()) -> Result<[u32; 3], OwnerStageError>;
        source_variant_selector(()) -> Result<u32, OwnerStageError>;
        query_variant_source(&mut SceneArithmetic<'_>, (), u32) -> Result<Option<()>, OwnerStageError>;
        effect_variant(&mut SceneArithmetic<'_>, (), u32) -> Result<u32, OwnerStageError>;
        effect_object_flags(&mut SceneArithmetic<'_>, ()) -> Result<u32, OwnerStageError>;
    }
}

impl OwnerStageServices for Services {
    fn node_schedule_present(&self) -> bool {
        false
    }
    fn provider_effect_index(
        &mut self,
        _: OwnerStageRow,
        _: &MissionControlNodeProviderRow,
    ) -> Result<u32, OwnerStageError> {
        self.effect_lookups += 1;
        Ok(if self.skip_effects { u32::MAX } else { 0 })
    }
    unexpected_calls! {
        schedule_node_depletion(&mut MissionControlDeviceTableState, &mut OwnerDamageState, &mut X87Stack) -> Result<(), OwnerStageError>;
        recalculate_owner_profile(&mut MissionControlDeviceTableState, &mut X87Stack) -> Result<(), OwnerStageError>;
        notify_pose(&mut PoseMatrixMesh<'_>, &mut MeshBounds, u32, &[u32], &mut SceneArithmetic<'_>) -> Result<(), MshError>;
        scene_matrix_source(&mut SceneTransform, Option<SceneMatrixSlot>, SceneMatrixRequest, &mut SceneArithmetic<'_>) -> Result<SceneMatrixSource, MshError>;
    }
}

#[derive(Default)]
struct World {
    descriptor_reads: u32,
    descriptor_kind: Option<u32>,
    collect_calls: u32,
}

impl PhysicalRefreshHost for World {
    type Error = OwnerStageError;

    fn read_word(&mut self, _: &ControlInitImage, address: u32) -> Result<u32, Self::Error> {
        assert_eq!(address, DESCRIPTOR);
        self.descriptor_reads += 1;
        Ok(self.descriptor_kind.unwrap_or(1))
    }

    fn collect(
        &mut self,
        _: &mut ControlInitImage,
        _: u32,
        _: &mut [u32; 4],
        _: &mut u32,
        _: &mut X87Stack,
    ) -> Result<(u32, u32), Self::Error> {
        assert!(matches!(self.descriptor_kind, Some(3 | 4)));
        self.collect_calls += 1;
        Ok((0, 0))
    }

    unexpected_calls! {
        write_word(&mut ControlInitImage, u32, u32) -> Result<(), OwnerStageError>;
        find(&mut ControlInitImage, u32, u32, &mut X87Stack) -> Result<u32, OwnerStageError>;
        identity(&mut ControlInitImage, u32, &mut X87Stack) -> Result<u32, OwnerStageError>;
        query_action(&mut ControlInitImage, u32, &mut X87Stack) -> Result<Option<u32>, OwnerStageError>;
        apply_action(&mut ControlInitImage, u32, u32, &mut X87Stack) -> Result<(), OwnerStageError>;
        owner_call(&mut ControlInitImage, PhysicalOwnerCall, &mut X87Stack) -> Result<(), OwnerStageError>;
        update_provider(&mut ControlInitImage, u32, u32, &mut X87Stack) -> Result<(), OwnerStageError>;
        allocate(&ControlInitImage, u32, &mut X87Stack) -> Result<u32, OwnerStageError>;
        release(&ControlInitImage, u32, &mut X87Stack) -> Result<(), OwnerStageError>;
    }
}

#[test]
fn stage_effect_record_is_consumed_by_the_same_owner() {
    physical_owner_dispatch(4);
    physical_owner_dispatch(9);
}

fn physical_owner_dispatch(owner_class: u32) {
    let mut row = synthetic_node_provider_row(0, 0, 0);
    row.current_amount_bits = 0;
    row.processed_amount_bits = ONE;
    row.current_flags = Some(2);
    row.initial_mesh_state = Some(crate::MissionControlNodeInitialMeshState {
        parent_index: -1,
        flags: 2,
        stage_count: 1,
    });
    let source = row.source.clone();
    let mut table = synthetic_control_device_table_with_providers(
        MissionControlDeviceTableStatus::Available(Vec::new()),
        MissionControlNodeProviderTableStatus::Available(vec![row]),
    );
    table.native_control_class = Some(crate::MissionControlClassProjection {
        class_id: owner_class,
        source: crate::MissionControlClassSource::RootPrototypeFourCc {
            source_type: match owner_class {
                4 => crate::CONTROL_CLASS_SOURCE_BTLU,
                9 => crate::CONTROL_CLASS_SOURCE_BULL,
                _ => panic!("unexpected owner class"),
            },
        },
    });
    let mut model = synthetic_model_asset(&[synthetic_node38(0, u16::MAX, [true; 3])]);
    model.res2_bounds = Some(Res2BoundsHeader {
        corners: [[0; 3]; 8],
        extents: [0; 7],
    });
    let model_id = AssetId::<PreparedModel>::new(1);
    let visual = PreparedVisual {
        id: AssetId::new(1),
        mesh: None,
        source_type: None,
        model_id: Some(model_id),
        wear_id: None,
        model_nodes: 1,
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
    let mut services = Services::default();
    let mut world = World::default();
    let globals = crate::control::globals::ControlGlobals::new();
    let mut stack = X87Stack::EMPTY;
    let mut errno = 0x1234_5678;
    let mut cell = 0;
    let mut mxcsr = 0x1f80;
    let owner = OwnerStageData {
        table: &mut table,
        mesh: &mut mesh,
        scale_product: None,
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
    if owner_class == 4 {
        assert!(stage
            .update_node_stage(0, 1, &mut stack, &mut errno)
            .unwrap());
        let queue = &stage.damage.damage;
        assert_eq!(queue.count(), 1);
        let allocation = queue.allocation_identity();
        let record = queue.active_row(0).unwrap();
        assert_eq!(&record[..4], &DESCRIPTOR.to_le_bytes());
        assert_eq!(&record[0x34..0x38], &[0; 4]);
        stage
            .refresh_physical(
                RefreshInterfaces {
                    scene: 1,
                    queue: 2,
                    terrain: 3,
                },
                &globals,
                &mut world,
                &mut stack,
                &mut errno,
            )
            .unwrap();
        assert_eq!(stage.damage.damage.count(), 0);
        assert_eq!(stage.damage.damage.allocation_identity(), allocation);
        assert_eq!(stage.owner.table.node_provider_dirty, false);
        assert_eq!(world.descriptor_reads, 1);
    }

    // The same physical record reaches the owner's +0x64 slot when +0x10
    // is set. The root provider has no parent, so +0x102a0 returns early.
    stage
        .owner
        .write_provider(0, StageProviderField::Flags, 0x10)
        .unwrap();
    let mut physical_record = [0; 0x48];
    physical_record[..4].copy_from_slice(&DESCRIPTOR.to_le_bytes());
    fparkan_x87::control::detached::queue::append_11c60(&mut stage.damage.damage, &physical_record)
        .unwrap();
    let allocation = stage.damage.damage.allocation_identity();
    let interfaces = || RefreshInterfaces {
        scene: 1,
        queue: 2,
        terrain: 3,
    };
    if owner_class == 4 {
        stage
            .refresh_physical(interfaces(), &globals, &mut world, &mut stack, &mut errno)
            .unwrap();
        assert_eq!(stage.damage.damage.count(), 0);
    } else {
        // The class-9 owner uses +0xbcd0, which only returns.
        stage
            .refresh_physical(interfaces(), &globals, &mut world, &mut stack, &mut errno)
            .unwrap();
        assert_eq!(stage.damage.damage.count(), 0);
    }
    assert_eq!(stage.damage.damage.allocation_identity(), allocation);
    assert_eq!(
        stage
            .owner
            .read_provider(0, StageProviderField::Flags)
            .unwrap(),
        0x10
    );
    assert_eq!(errno, 0x1234_5678);
    let expected = u32::from(owner_class == 4);
    assert_eq!((services.created, services.published), (expected, expected));
}
