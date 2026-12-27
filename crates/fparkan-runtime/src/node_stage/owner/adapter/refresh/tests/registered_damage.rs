//! The registered recipient shares its provider and mesh with +0x10f30.

use super::*;
use fparkan_x87::control::{
    damage_ingress::{damage_ingress_ebc0, DamageIngressHost},
    shield_absorb::ShieldAbsorbHost,
};

const SOURCE: u32 = 0x7100_0000;
const SCENE: u32 = 0x0200_0000;

// The caller's record is separate from the target's queue and coefficients.
struct TestWorld {
    source: [u8; 0x48],
    world: World,
}

impl PhysicalRefreshHost for TestWorld {
    type Error = OwnerStageError;

    fn read_word(&mut self, image: &ControlInitImage, address: u32) -> Result<u32, Self::Error> {
        if let Some(offset) = address.checked_sub(SOURCE) {
            let offset = offset as usize;
            if offset + 4 <= self.source.len() {
                return Ok(u32::from_le_bytes(
                    self.source[offset..offset + 4].try_into().unwrap(),
                ));
            }
        }
        self.world.read_word(image, address)
    }

    unexpected_calls! {
        write_word(&mut ControlInitImage, u32, u32) -> Result<(), OwnerStageError>;
        collect(&mut ControlInitImage, u32, &mut [u32; 4], &mut u32, &mut X87Stack) -> Result<(u32, u32), OwnerStageError>;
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

struct Ingress<'a, 'b, 's> {
    refresh: &'a mut Refresh<'b, 's, Services, TestWorld>,
    image: &'a mut ControlInitImage,
    events: Vec<&'static str>,
}

impl Ingress<'_, '_, '_> {
    fn word(&mut self, address: u32) -> Result<u32, OwnerStageError> {
        if let Some(offset) = address.checked_sub(OWNER) {
            let offset = offset as usize;
            if offset + 4 <= std::mem::size_of::<ControlInitImage>() && offset % 4 == 0 {
                return Ok(self.image[offset / 4]);
            }
        }
        self.refresh.read_word(self.image, address)
    }
}

impl ShieldAbsorbHost for Ingress<'_, '_, '_> {
    type Error = OwnerStageError;

    fn read_word(&mut self, address: u32) -> Result<u32, Self::Error> {
        self.word(address)
    }
    fn write_word(&mut self, _: u32, _: u32) -> Result<(), Self::Error> {
        panic!("unexpected shield write")
    }
    fn scene_id(&mut self, receiver: u32, _: &mut X87Stack) -> Result<u32, Self::Error> {
        assert_eq!(receiver, SCENE);
        Ok(*self.refresh.stage.scene.as_ref().unwrap().registered_id)
    }
    unexpected_calls! {
        position(u32, u32, &mut [u32; 4], &mut X87Stack) -> Result<(), OwnerStageError>;
        sector(u32, u32, &mut X87Stack) -> Result<u32, OwnerStageError>;
        capacity(u32, u32, &mut X87Stack) -> Result<(), OwnerStageError>;
        adjust(u32, u32, u32, &mut X87Stack) -> Result<(), OwnerStageError>;
    }
}

impl DamageIngressHost for Ingress<'_, '_, '_> {
    fn read_byte(&mut self, address: u32) -> Result<u8, Self::Error> {
        Ok((self.word(address & !3)? >> ((address & 3) * 8)) as u8)
    }
    fn reverse_scratch(&mut self) -> u32 {
        panic!("unexpected reverse shield")
    }
    fn open_record(&mut self, _: [u32; 18]) -> Result<u32, Self::Error> {
        panic!("unexpected copied record")
    }
    fn close_record(&mut self, _: u32) {
        panic!("unexpected copied record")
    }
    fn notify_scene(
        &mut self,
        scene: u32,
        first: u32,
        second: u32,
        source_id: u32,
        _: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        assert_eq!(
            (scene, first, second, source_id),
            (SCENE, 0x10, 0x19, 0x5678)
        );
        self.events.push("notify");
        Ok(())
    }
    fn prepare_recipient(
        &mut self,
        owner: u32,
        ordinal: u32,
        record: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        assert_eq!((owner, record), (OWNER, SOURCE));
        self.events.push("prepare");
        self.refresh.owner_call(
            self.image,
            PhysicalOwnerCall::ApplyRecord { ordinal, record },
            stack,
        )
    }
    fn enable_recipient(
        &mut self,
        owner: u32,
        ordinal: u32,
        flag: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        assert_eq!((owner, flag), (OWNER, 1));
        self.events.push("enable");
        self.refresh
            .owner_call(self.image, PhysicalOwnerCall::Cascade { ordinal }, stack)
    }
    fn reset_recipient(
        &mut self,
        owner: u32,
        ordinal: u32,
        flag: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        assert_eq!((owner, flag), (OWNER, 1));
        self.events.push("reset");
        self.refresh.sync_in(self.image)?;
        let result = self
            .refresh
            .stage
            .update_node_stage(ordinal, flag, stack, self.refresh.errno);
        self.refresh.sync_out(self.image)?;
        result.map(|_| ())
    }
    unexpected_calls! {
        reverse_count(u32, &mut X87Stack) -> Result<u32, OwnerStageError>;
        reverse_kind(u32, u32, &mut X87Stack) -> Result<u32, OwnerStageError>;
        reverse_query(u32, u32, u32, &mut u32, &mut X87Stack) -> Result<u8, OwnerStageError>;
        query_owner(u32, u32, &mut u32, &mut X87Stack) -> Result<u32, OwnerStageError>;
        reverse_commit(u32, u32, &mut X87Stack) -> Result<(), OwnerStageError>;
        dispatch_recipient(u32, u32, u32, &mut X87Stack) -> Result<(), OwnerStageError>;
    }
}

#[test]
fn registered_damage_updates_the_same_owner() {
    let mut row = synthetic_node_provider_row(0, 0, ONE);
    row.source_row.max_volume = 4.0;
    row.current_amount_bits = 4.0_f32.to_bits();
    row.processed_amount_bits = 4.0_f32.to_bits();
    row.current_accumulated_delta_bits = 7.0_f32.to_bits();
    row.current_flags = Some(2);
    row.initial_mesh_state = Some(crate::MissionControlNodeInitialMeshState {
        parent_index: -1,
        flags: 2,
        stage_count: 2,
    });
    let mut table = synthetic_control_device_table_with_providers(
        MissionControlDeviceTableStatus::Available(Vec::new()),
        MissionControlNodeProviderTableStatus::Available(vec![row]),
    );
    table.node_provider_amount_bits = Some(4.0_f32.to_bits());
    table.projectile_resistance = Ok(None);
    let model = synthetic_model_asset(&[synthetic_node38(0, u16::MAX, [true; 3])]);
    let mut mesh = OwnerMesh::default();
    mesh.pose.append_pose_0a460(&model, 0, 0, None).unwrap();
    {
        let view = mesh.pose.view();
        view.caches[0].valid = 1;
        view.interpolation.dirty = 0;
        *view.world_dirty = 0;
    }
    let assets = MissionAssets::default();
    let mut scratch = NodePropertyScratch::default();
    let mut damage = OwnerDamageState::new();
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
        skip_effects: true,
        ..Services::default()
    };
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0.5_f32.to_bits());
    let mut errno = 0x1234_5678;
    let mut cell = 0;
    let mut mxcsr = 0x1f80;
    let globals = crate::control::globals::ControlGlobals::new();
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
    let mut source = [0; 0x48];
    for (offset, value) in [
        (0, DESCRIPTOR),
        (4, 0x5678),
        (8, 1),
        (0x0c, 1),
        (0x18, 0x5678),
        (0x34, ONE),
    ] {
        source[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    let mut world = TestWorld {
        source,
        world: World {
            descriptor_kind: Some(2),
            ..World::default()
        },
    };
    let mut image = [0; std::mem::size_of::<ControlInitImage>() / 4];
    image[0x1c / 4] = SCENE;
    image[0x55c / 4] = PROVIDERS;
    image[0x560 / 4] = 1;
    let allocation = stage.damage.damage.allocation_identity();
    let provider_allocation = stage.provider_allocation().unwrap();
    let mut refresh = Refresh {
        stage: &mut stage,
        world: &mut world,
        errno: &mut errno,
        queue_base: 0,
        allocation,
        provider_base: PROVIDERS,
        provider_allocation,
        globals: &globals,
    };
    let mut ingress = Ingress {
        refresh: &mut refresh,
        image: &mut image,
        events: Vec::new(),
    };
    damage_ingress_ebc0(&mut ingress, OWNER + 4, SOURCE, &mut stack).unwrap();
    assert_eq!(ingress.events, ["notify", "prepare", "reset"]);
    let MissionControlNodeProviderTableStatus::Available(rows) =
        &ingress.refresh.stage.owner.table.node_provider_status
    else {
        panic!("missing provider rows")
    };
    assert_eq!(rows[0].current_amount_bits, 3.0_f32.to_bits());
    assert_eq!(rows[0].current_accumulated_delta_bits, 6.0_f32.to_bits());
    assert_eq!(rows[0].current_type1_value_bits, 0.75_f32.to_bits());
    assert_eq!(rows[0].processed_amount_bits, 3.0_f32.to_bits());
    assert_eq!(rows[0].current_stage, 0);
    assert_eq!(rows[0].current_flags, Some(2));
    assert_eq!(
        ingress.refresh.stage.owner.table.node_provider_amount_bits,
        Some(3.0_f32.to_bits())
    );
    assert!(ingress.refresh.stage.owner.table.node_provider_dirty);
    assert_eq!(
        ingress.refresh.stage.owner.mesh.pose.view().properties[0]
            .state
            .type1_value_bits,
        0.75_f32.to_bits()
    );
    assert_eq!(
        ingress.refresh.stage.damage.damage.allocation_identity(),
        allocation
    );
    assert_eq!(
        ingress.refresh.stage.provider_allocation().unwrap(),
        provider_allocation
    );
    assert_eq!(*ingress.refresh.errno, 0x1234_5678);
    assert_eq!(stack.fstp_m32(), 0.5_f32.to_bits());
}
