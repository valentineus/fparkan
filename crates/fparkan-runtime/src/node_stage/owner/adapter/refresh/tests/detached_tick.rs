//! Exercise the published +0x102a0 motion through the live node sphere.
//! The root extent and node sphere share the live mesh. World is unbound.

use super::*;
use crate::node_stage::update::StageProviderField;
use crate::{
    control::{
        globals::ControlGlobals,
        timeline::owner_mesh::events::{
            notify_pose_children_ae10, BoundsEvent, PoseChildSelection, PoseEvents, SceneEventSlots,
        },
    },
    node_amount::{NodeAmountContext, NodeAmountOwnerField},
    node_stage::owner::OwnerStageArithmetic,
    MissionControlOwnerProfile, MissionControlOwnerProfileLoadProjection,
};
use fparkan_x87::control::{
    detached::{
        impulse::{
            advance_detached_13180, DetachedArithmetic, DetachedTickError, DetachedTickHost,
        },
        queue::DetachedQueue,
    },
    support::SupportReply,
};

#[derive(Default)]
struct Children {
    calls: Vec<(u32, u32, [u32; 16])>,
    pose_notifications: Vec<(u32, Vec<u32>)>,
}

impl PoseEvents for Children {
    fn notify(
        &mut self,
        mesh: &mut PoseMatrixMesh<'_>,
        bounds: &mut MeshBounds,
        kind: u32,
        changed: &[u32],
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        self.pose_notifications.push((kind, changed.to_vec()));
        notify_pose_children_ae10(
            self,
            PoseChildSelection::Changed(changed),
            kind,
            mesh,
            bounds,
            arithmetic,
        )
    }
}

impl SceneEventSlots for Children {
    type Backing = ();

    fn latch_children_17760(
        &mut self,
        _: &mut PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<(Option<()>, u32), MshError> {
        Ok((Some(()), 2))
    }

    fn child_at(&self, _: (), index: u32) -> Option<u32> {
        [10, 11].get(index as usize).copied()
    }

    fn child_joint(
        &mut self,
        child: u32,
        _: &mut PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        Ok(child - 10)
    }

    fn notify_child(
        &mut self,
        receiver: u32,
        source: u32,
        kind: u32,
        mesh: &mut PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        assert_eq!(receiver, source);
        self.calls.push((receiver, kind, mesh.matrices[1].world));
        Ok(())
    }

    fn bounds_event(
        &mut self,
        _: BoundsEvent<'_>,
        _: &mut PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<Option<u32>, MshError> {
        panic!("unexpected bounds callback")
    }
}

#[test]
fn detached_motion_queries_the_published_node_before_unbound_world() {
    detached_motion_fixture(false, 0, 0, false);
}

#[test]
fn detached_expiry_compacts_and_cascades_on_the_same_owner() {
    detached_motion_fixture(true, 0, 0, false);
}

#[test]
fn detached_deadline_uses_the_same_owner_word_as_node_amount() {
    for (initial, expected, written) in [
        (0x4248_0000, 0x4361_0000, true), // 50 < 200 + 25
        (0, 0, false),
        (0x8000_0000, 0x8000_0000, false),
        (0xbf80_0000, 0xbf80_0000, false),
        (0x7fc1_2345, 0x7fc1_2345, false),
    ] {
        detached_motion_fixture(true, initial, expected, written);
    }
}

fn detached_motion_fixture(expire: bool, initial: u32, expected: u32, written: bool) {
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
    model.bounding_sphere_center = [4.0, 5.0, 6.0];
    model.bounding_sphere_radius = 7.0;
    model.slots[0].aabb_max = [1.0; 3];
    model.slots[0].sphere_center = [1.0, 2.0, 3.0];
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
    let body = crate::node_stage::owner::tests::body_with_clock(0x42c8_0000);
    let matrix = [
        ONE,
        0,
        0,
        0x4120_0000,
        0,
        ONE,
        0,
        0x41a0_0000,
        0,
        0,
        ONE,
        0x41f0_0000,
        0,
        0,
        0,
        ONE,
    ];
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
    mesh.scene_changed(5, Some(0x1234), |scene, selector| {
        assert_eq!((scene, selector), (0x1234, 2));
        Ok(transform.world)
    })
    .unwrap();
    {
        let view = mesh.pose.view();
        for cache in view.caches.iter_mut() {
            cache.valid = 1;
        }
        view.interpolation.dirty = 0;
        *view.world_dirty = 0;
    }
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
    let owner = OwnerStageData {
        table: &mut table,
        mesh: &mut mesh,
        scale_product: Some(&body.scale.product),
        body_clock: Some(&body.clock),
        assets: &assets,
        scratch: &mut scratch,
    };
    let mut services = Services {
        skip_effects: expire,
        ..Services::default()
    };
    let mut world = World::default();
    let mut stack = X87Stack::EMPTY;
    let mut errno = 0x1234_5678;
    let mut cell = 0;
    let mut mxcsr = 0x1f80;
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
    stage
        .refresh_physical(
            RefreshInterfaces {
                scene: 1,
                queue: 2,
                terrain: 3,
            },
            &ControlGlobals::new(),
            &mut world,
            &mut stack,
            &mut errno,
        )
        .unwrap();
    assert_eq!(
        (stage.damage.damage.count(), stage.damage.motion.count()),
        (0, 1)
    );
    assert_eq!(
        stage
            .read_owner(NodeAmountOwnerField::ScheduledClock)
            .unwrap(),
        0
    );
    stage
        .write_owner(NodeAmountOwnerField::ScheduledClock, initial)
        .unwrap();
    assert_eq!(
        stage
            .read_owner(NodeAmountOwnerField::ScheduledClock)
            .unwrap(),
        initial
    );
    if expire {
        let MissionControlNodeProviderTableStatus::Available(rows) =
            &mut stage.owner.table.node_provider_status
        else {
            panic!("missing live provider rows")
        };
        rows[0].source_row.max_volume = 4.0;
        rows[0].current_flags = Some(0x12);
        rows[0].current_stage = 2;
        rows[0].current_amount_bits = 0;
        rows[0].processed_amount_bits = 0;
        rows[0].current_type1_value_bits = 0;
        rows[0].initial_mesh_state.as_mut().unwrap().stage_count = 2;
        rows[1].source_row.max_volume = 4.0;
        rows[1].current_flags = Some(0x42);
        rows[1].current_amount_bits = 4.0_f32.to_bits();
        rows[1].processed_amount_bits = 4.0_f32.to_bits();
        rows[1].current_type1_value_bits = ONE;
        rows[1].current_stage = 0;
        rows[1].initial_mesh_state.as_mut().unwrap().stage_count = 2;
        stage.owner.table.node_provider_amount_bits = Some(4.0_f32.to_bits());
        stage.damage.motion.active_row_mut(0).unwrap()[0x6c..0x70]
            .copy_from_slice(&0x42dc_0000_u32.to_le_bytes());
        let first = *stage.damage.motion.active_row(0).unwrap();
        let mut retained = first;
        // Both records refer to the same node. Their deadlines and padding
        // distinguish the expired row from the retained one.
        retained[0x6c..0x70].copy_from_slice(&0x4348_0000_u32.to_le_bytes());
        retained[0x69..0x6c].copy_from_slice(&[0xa1, 0xa2, 0xa3]);
        fparkan_x87::control::detached::queue::append_11b50(&mut stage.damage.motion, &retained)
            .unwrap();
    }
    let mut tick = Tick {
        owner: &mut stage.owner,
        damage: &mut *stage.damage,
        scene: &mut stage.scene,
        children: Children::default(),
        calls: Vec::new(),
        published: None,
        sphere: None,
        extent: None,
        extent_stack: None,
        expire,
        services: &mut *stage.services,
        errno: &mut errno,
        deadline_writes: Vec::new(),
        flag_events: Vec::new(),
        retained_after_query: None,
        gravity: 0x4120_0000,
        sample_scale: stage.arithmetic.sample_scale,
    };
    let now = 0x42dc_0000;
    stack.fld_m32(0x3f00_0000);
    let saved_stack = (stack.tags, stack.st[0]);
    let saved_errno = *tick.errno;
    let result = advance_detached_13180(
        &mut tick,
        now,
        &mut DetachedArithmetic {
            stack: &mut stack,
            mxcsr: stage.arithmetic.mxcsr,
            length_cell: stage.arithmetic.cell,
        },
    );
    if expire {
        result.unwrap();
    } else {
        assert!(matches!(
            result,
            Err(DetachedTickError::Callback(OwnerStageError::Missing {
                rva: 0x134c1,
                field: "detached world surface query",
            }))
        ));
    }
    if expire {
        assert_eq!(tick.damage.motion.count(), 1);
        assert_eq!(
            tick.damage.motion.active_row(0).copied(),
            tick.retained_after_query
        );
        assert_eq!(
            &tick.damage.motion.active_row(0).unwrap()[0x69..0x6c],
            &[0xa1, 0xa2, 0xa3]
        );
        assert_eq!(tick.damage.scheduled_clock, expected);
        assert_eq!(
            tick.deadline_writes,
            if written { vec![expected] } else { vec![] }
        );
        let mut expected_calls = vec![
            "extent",
            "gravity",
            "publish",
            "scene",
            "sphere",
            "world query",
            "publish",
            "scene",
            "sphere",
            "read flags",
            "write flags",
            "read flags",
            "write flags",
            "cascade",
            "owner deadline",
        ];
        if written {
            expected_calls.push("owner deadline");
        }
        assert_eq!(tick.calls, expected_calls);
        assert_eq!((stack.tags, stack.st[0]), saved_stack);
        assert_eq!(*tick.errno, saved_errno);
        assert_eq!(tick.flag_events, [(1, 0x42), (1, 2), (1, 2), (1, 0x102)]);
        assert_eq!(tick.services.cleanups, 1);
        let MissionControlNodeProviderTableStatus::Available(rows) =
            &tick.owner.table.node_provider_status
        else {
            panic!("missing live provider rows")
        };
        assert_eq!(
            (
                rows[1].current_stage,
                rows[1].current_amount_bits,
                rows[1].processed_amount_bits
            ),
            (2, 0, 0)
        );
        assert_eq!(rows[1].current_flags, Some(0x312));
        assert_eq!(tick.owner.table.node_provider_amount_bits, Some(0));
        assert!(tick.owner.table.node_provider_dirty);
        assert_eq!(
            stage
                .read_owner(NodeAmountOwnerField::ScheduledClock)
                .unwrap(),
            expected
        );
        return;
    }
    assert_eq!(
        tick.calls,
        [
            "extent",
            "gravity",
            "publish",
            "scene",
            "sphere",
            "world query"
        ]
    );
    assert_eq!(
        tick.children
            .calls
            .iter()
            .map(|c| (c.0, c.1))
            .collect::<Vec<_>>(),
        [(11, 4), (11, 5)]
    );
    let published = tick.published.unwrap();
    assert_eq!(tick.children.calls[1].2, published);
    let sphere = tick.sphere.unwrap();
    assert_eq!(
        tick.extent.unwrap(),
        [0x4160_0000, 0x41c8_0000, 0x4210_0000, 0x40e0_0000]
    );
    let (before, after) = tick.extent_stack.unwrap();
    let mut expected_extent_stack = before;
    let mut root_center = [0x4080_0000, 0x40a0_0000, 0x40c0_0000];
    fparkan_x87::ngi32::point::transform_point_23fc0(
        matrix[..12].try_into().unwrap(),
        &mut root_center,
        &mut expected_extent_stack,
    );
    assert_eq!(root_center, tick.extent.unwrap()[..3]);
    assert_eq!(after, expected_extent_stack);
    assert_eq!(
        tick.children
            .pose_notifications
            .iter()
            .map(|n| n.0)
            .collect::<Vec<_>>(),
        [4, 5]
    );
    let mut center = [ONE, 0x4000_0000, 0x4040_0000];
    let mut expected_stack = stack;
    fparkan_x87::ngi32::point::transform_point_23fc0(
        published[..12].try_into().unwrap(),
        &mut center,
        &mut expected_stack,
    );
    assert_eq!(sphere[..3], center);
    assert_eq!(sphere[3], 0x4000_0000);
    assert_ne!(&sphere[..3], &[0x3f80_0000, 0x4000_0000, 0x4040_0000]);
    assert_eq!((stack.tags, stack.st[0]), saved_stack);
    let motion = tick.damage.motion.active_row(0).unwrap();
    assert_eq!(&motion[..4], &now.to_le_bytes());
    let (pose, extent) = tick.owner.mesh.pose.view_with_extent();
    assert_eq!(pose.matrices[1].world, published);
    assert_eq!(pose.matrices[1].model, published);
    assert_eq!(pose.caches[1].valid, 0);
    assert_ne!(*extent, 0);
}

struct Tick<'a, 's> {
    owner: &'a mut OwnerStageData<'s>,
    damage: &'a mut OwnerDamageState,
    scene: &'a mut Option<StageScene<'s>>,
    children: Children,
    calls: Vec<&'static str>,
    published: Option<[u32; 16]>,
    sphere: Option<[u32; 4]>,
    extent: Option<[u32; 4]>,
    extent_stack: Option<(X87Stack, X87Stack)>,
    expire: bool,
    services: &'a mut Services,
    errno: &'a mut u32,
    deadline_writes: Vec<u32>,
    flag_events: Vec<(u32, u32)>,
    retained_after_query: Option<[u8; 0x88]>,
    gravity: u32,
    sample_scale: u32,
}

impl DetachedTickHost for Tick<'_, '_> {
    type Error = OwnerStageError;

    fn queue(&mut self) -> &mut DetachedQueue<0x88> {
        &mut self.damage.motion
    }

    fn extent(
        &mut self,
        mode: u32,
        out: &mut [u32; 4],
        fp: &mut DetachedArithmetic<'_>,
    ) -> Result<(), Self::Error> {
        self.calls.push("extent");
        assert_eq!((mode, *out), (2, [0; 4]));
        let before = *fp.stack;
        let eax = self
            .owner
            .mesh
            .root_sphere_14580_for_test(mode, out, fp.stack)
            .map_err(|source| OwnerStageError::Mesh {
                rva: 0x14580,
                source,
            })?;
        assert_eq!(eax, out[3]);
        self.extent = Some(*out);
        self.extent_stack = Some((before, *fp.stack));
        Ok(())
    }

    fn gravity_ptr(&mut self, _: &mut DetachedArithmetic<'_>) -> Result<u32, Self::Error> {
        self.calls.push("gravity");
        Ok(7)
    }

    fn read_scalar(&mut self, address: u32) -> Result<u32, Self::Error> {
        assert_eq!(address, 7);
        Ok(self.gravity)
    }

    fn publish(
        &mut self,
        node: u32,
        mode: u32,
        matrix: &[u32; 16],
        fp: &mut DetachedArithmetic<'_>,
    ) -> Result<(), Self::Error> {
        self.calls.push("publish");
        self.published = Some(*matrix);
        self.owner
            .mesh
            .publish_detached_53b0(
                &mut self.children,
                node,
                mode,
                matrix,
                &mut SceneArithmetic {
                    stack: fp.stack,
                    cell: fp.length_cell,
                    mxcsr: fp.mxcsr,
                },
            )
            .map_err(|source| OwnerStageError::Mesh {
                rva: 0x53b0,
                source,
            })
    }

    fn scene(&mut self, _: &mut DetachedArithmetic<'_>) -> Result<u32, Self::Error> {
        self.calls.push("scene");
        self.scene
            .as_ref()
            .map(|scene| *scene.registered_id)
            .ok_or(OwnerStageError::Missing {
                rva: 0x13426,
                field: "registered scene",
            })
    }

    fn collider(
        &mut self,
        scene: u32,
        node: u32,
        mode: u32,
        out: &mut [u32; 4],
        options: &[u32; 4],
        fp: &mut DetachedArithmetic<'_>,
    ) -> Result<(), Self::Error> {
        self.calls.push("sphere");
        assert_eq!(
            (scene, node, mode, *out, *options),
            (0x1234, 1, 2, [0; 4], [0xfff, 0, 0, 1])
        );
        self.owner
            .mesh
            .node_sphere_f3b0(
                self.owner.assets,
                self.sample_scale,
                &mut self.children,
                scene,
                node,
                mode,
                options,
                out,
                &mut SceneArithmetic {
                    stack: fp.stack,
                    cell: fp.length_cell,
                    mxcsr: fp.mxcsr,
                },
            )
            .map_err(|source| OwnerStageError::Mesh {
                rva: 0xf3b0,
                source,
            })?;
        self.sphere = Some(*out);
        Ok(())
    }

    fn query(
        &mut self,
        selector: u32,
        point: &[u32; 4],
        request: &[u32; 8],
        _: &mut SupportReply,
        _: &mut DetachedArithmetic<'_>,
    ) -> Result<u32, Self::Error> {
        self.calls.push("world query");
        assert_eq!(selector, 2);
        assert_eq!(Some(*point), self.sphere);
        assert_eq!(*request, [0xa, 0, 0, 0, 0, 8, 0, 0]);
        if self.expire {
            assert_eq!(self.damage.motion.count(), 2);
            self.retained_after_query = self.damage.motion.active_row(1).copied();
            return Ok(0);
        }
        Err(OwnerStageError::Missing {
            rva: 0x134c1,
            field: "detached world surface query",
        })
    }

    fn provider_flags(&mut self, node: u32) -> Result<u32, Self::Error> {
        assert!(self.expire);
        assert_eq!(self.damage.motion.count(), 1);
        self.calls.push("read flags");
        let row = self.owner.resolve_provider(node)?;
        let flags = self.owner.read_provider(row, StageProviderField::Flags)?;
        self.flag_events.push((node, flags));
        Ok(flags)
    }

    fn set_provider_flags(&mut self, node: u32, flags: u32) -> Result<(), Self::Error> {
        assert!(self.expire);
        self.calls.push("write flags");
        let row = self.owner.resolve_provider(node)?;
        self.owner
            .write_provider(row, StageProviderField::Flags, flags)?;
        self.flag_events.push((node, flags));
        Ok(())
    }

    fn cascade(
        &mut self,
        first: u32,
        second: u32,
        fp: &mut DetachedArithmetic<'_>,
    ) -> Result<(), Self::Error> {
        assert!(self.expire);
        self.calls.push("cascade");
        let owner = OwnerStageData {
            table: &mut *self.owner.table,
            mesh: &mut *self.owner.mesh,
            scale_product: self.owner.scale_product,
            body_clock: self.owner.body_clock,
            assets: self.owner.assets,
            scratch: &mut *self.owner.scratch,
        };
        let scene = self.scene.as_mut().map(|scene| StageScene {
            registered_id: &mut *scene.registered_id,
            transform: &mut *scene.transform,
        });
        let mut stage = OwnerStage::new(
            owner,
            &mut *self.damage,
            scene,
            &mut *self.services,
            OwnerStageArithmetic {
                cell: fp.length_cell,
                mxcsr: fp.mxcsr,
                sample_scale: self.sample_scale,
            },
        );
        stage.cascade_physical(first, second, fp.stack, self.errno)
    }

    fn owner_deadline(&mut self) -> u32 {
        assert!(self.expire);
        self.calls.push("owner deadline");
        self.damage.scheduled_clock
    }

    fn set_owner_deadline(&mut self, value: u32) {
        assert!(self.expire);
        self.damage.scheduled_clock = value;
        self.deadline_writes.push(value);
    }

    fn extension(&mut self) -> u32 {
        assert!(self.expire);
        25
    }
}
