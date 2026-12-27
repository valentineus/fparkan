//! Route Control's Part query through the loaded and unattached AniMesh boundaries.

use super::*;
use crate::control::timeline::owner_mesh::events::{
    notify_pose_children_ae10, BoundsEvent, OwnerMeshEvents, PoseChildSelection, SceneEventSlots,
};
use crate::control::timeline::owner_mesh::matrix::PoseEvents;
use fparkan_x87::control::timeline::{
    tracking_options::{
        initialize_position_mask_29140, prepare_part_position_291b0, POSITION_FLAGS,
    },
    tracking_target::{
        locate_28c40, InterfaceReply, PositionDescriptor, TrackingTargetError, TrackingTargetHost,
        TrackingTargetState,
    },
};
use fparkan_x87::terrain::{
    camera::notify_55370,
    scene::{joint_55380, SceneNode},
};

const TARGET_ID: u32 = 0x1300_0000;

mod fallback;
mod registered;
mod whole;

#[derive(Default)]
struct DetachedScene {
    latches: u32,
}

impl SceneEventSlots for DetachedScene {
    type Backing = ();

    fn latch_children_17760(
        &mut self,
        _: &mut PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<(Option<()>, u32), MshError> {
        self.latches += 1;
        Ok((Some(()), 0))
    }

    fn child_at(&self, _: (), _: u32) -> Option<u32> {
        unreachable!()
    }

    fn child_joint(
        &mut self,
        _: u32,
        _: &mut PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        unreachable!()
    }

    fn notify_child(
        &mut self,
        _: u32,
        _: u32,
        _: u32,
        _: &mut PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        unreachable!()
    }

    fn bounds_event(
        &mut self,
        _: BoundsEvent<'_>,
        _: &mut PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<Option<u32>, MshError> {
        unreachable!()
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Call {
    Lookup(u32),
    Query(u32),
    Sphere([u32; 2]),
}

struct DetachedEvents(DetachedScene);

impl PoseEvents for DetachedEvents {
    fn notify(
        &mut self,
        mesh: &mut PoseMatrixMesh<'_>,
        bounds: &mut MeshBounds,
        kind: u32,
        changed: &[u32],
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        OwnerMeshEvents { scene: &mut self.0 }.notify(mesh, bounds, kind, changed, arithmetic)
    }
}

#[derive(Default)]
struct StopAtScene(Vec<(u32, Vec<u32>)>);

impl PoseEvents for StopAtScene {
    fn notify(
        &mut self,
        _: &mut PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        kind: u32,
        changed: &[u32],
        _: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        self.0.push((kind, changed.to_vec()));
        Err(MshError::InvalidGeometry(
            "Part replay requires the loaded owner's scene receiver".into(),
        ))
    }
}

/// The camera child recorded by the original pose replay. Only its joint word
/// is read by 0x55380, and its 0x55370 notification leaves memory unchanged.
struct RecordedCameraChild {
    id: u32,
    node: SceneNode,
    root_world: [u32; 16],
    first_world: [u32; 16],
    last_world: [u32; 16],
    notifications: Vec<(u32, Vec<u32>)>,
    joints: Vec<u32>,
    deliveries: Vec<(u32, u32, u32)>,
}

impl RecordedCameraChild {
    fn from_pose_replay() -> (Self, usize) {
        let replay = std::fs::read_to_string(
            std::env::var_os("FPARKAN_ANIMESH_POSE_EVENTS_REPLAY").unwrap(),
        )
        .unwrap();
        let mut rows = replay.lines();
        let keys: Vec<_> = rows.next().unwrap().split('\t').collect();
        let rows: Vec<Vec<_>> = rows.map(|row| row.split('\t').collect()).collect();
        assert_eq!(rows.len(), 6);
        assert!(rows.iter().all(|row| row.len() == keys.len()));
        let column = |name: &str| keys.iter().position(|key| *key == name).unwrap();
        let values = rows.iter().find(|row| row[column("part")] == "6").unwrap();
        let field = |name: &str| values[keys.iter().position(|key| *key == name).unwrap()];
        let word = |name| u32::from_str_radix(field(name), 16).unwrap();
        let matrix = |name| -> [u32; 16] {
            field(name)
                .split(',')
                .map(|value| u32::from_str_radix(value, 16).unwrap())
                .collect::<Vec<_>>()
                .try_into()
                .unwrap()
        };
        for row in &rows {
            assert_eq!(row[column("mesh")], field("mesh"));
            assert_eq!(row[column("scene")], field("scene"));
        }
        assert_eq!(field("child_count_before"), "1");
        let id = word("child");
        let joint = word("raw_joint");
        assert_ne!(id, 0);
        assert_eq!(joint, u32::MAX);
        let mut node = [0; 0x130 / 4];
        node[0xc / 4] = joint;
        (
            Self {
                id,
                node,
                root_world: matrix("root_after"),
                first_world: matrix("node0_world"),
                last_world: matrix("last_node_world"),
                notifications: Vec::new(),
                joints: Vec::new(),
                deliveries: Vec::new(),
            },
            field("nodes").parse().unwrap(),
        )
    }
}

impl PoseEvents for RecordedCameraChild {
    fn notify(
        &mut self,
        mesh: &mut PoseMatrixMesh<'_>,
        bounds: &mut MeshBounds,
        kind: u32,
        changed: &[u32],
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        self.notifications.push((kind, changed.to_vec()));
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

impl SceneEventSlots for RecordedCameraChild {
    type Backing = ();

    fn latch_children_17760(
        &mut self,
        _: &mut PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<(Option<()>, u32), MshError> {
        Ok((Some(()), 1))
    }

    fn child_at(&self, _: (), index: u32) -> Option<u32> {
        (index == 0).then_some(self.id)
    }

    fn child_joint(
        &mut self,
        child: u32,
        _: &mut PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        assert_eq!(child, self.id);
        let joint = joint_55380(&self.node);
        self.joints.push(joint);
        Ok(joint)
    }

    fn notify_child(
        &mut self,
        receiver: u32,
        source: u32,
        kind: u32,
        _: &mut PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        assert_eq!((receiver, source), (self.id, self.id));
        self.deliveries.push((receiver, source, kind));
        let _ = notify_55370(0, receiver, source, kind);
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

struct PositionHost<'a, N> {
    owner: &'a mut OwnerMesh,
    assets: &'a MissionAssets,
    events: N,
    sample_scale: u32,
    options: [u32; 4],
    mxcsr: u32,
    cell: u32,
    calls: Vec<Call>,
}

impl<N: PoseEvents> TrackingTargetHost for PositionHost<'_, N> {
    type Object = u32;
    type Position = u32;
    type Parts = ();
    type Motion = ();
    type Error = MshError;

    fn owner_identity(&mut self, _: &mut X87Stack) -> Result<u32, Self::Error> {
        unreachable!()
    }

    fn lookup(&mut self, id: u32, _: &mut X87Stack) -> Result<Option<Self::Object>, Self::Error> {
        self.calls.push(Call::Lookup(id));
        Ok((id == TARGET_ID).then_some(id))
    }

    fn query_position(
        &mut self,
        object: Self::Object,
        _: &mut X87Stack,
    ) -> Result<InterfaceReply<Self::Position>, Self::Error> {
        assert_eq!(object, TARGET_ID);
        self.calls.push(Call::Query(TARGET_ID));
        Ok(InterfaceReply {
            reported: true,
            pointer: Some(object),
        })
    }

    fn read_position(
        &mut self,
        position: Self::Position,
        key: [u32; 2],
        descriptor: PositionDescriptor,
        stack: &mut X87Stack,
    ) -> Result<[u32; 3], Self::Error> {
        assert_eq!(position, TARGET_ID);
        assert_eq!(descriptor, PositionDescriptor::Part);
        assert_eq!(key[0], TARGET_ID);
        self.calls.push(Call::Sphere(key));
        let mut sphere = [0; 4];
        self.owner.node_sphere_f3b0(
            self.assets,
            self.sample_scale,
            &mut self.events,
            key[0],
            key[1],
            2,
            &self.options,
            &mut sphere,
            &mut SceneArithmetic {
                stack,
                mxcsr: &mut self.mxcsr,
                cell: &mut self.cell,
            },
        )?;
        Ok(sphere[..3].try_into().unwrap())
    }

    fn world_translation(
        &mut self,
        _: Self::Object,
        _: u32,
        _: &mut X87Stack,
    ) -> Result<[u32; 3], Self::Error> {
        unreachable!()
    }
    fn query_parts(
        &mut self,
        _: Self::Object,
        _: &mut X87Stack,
    ) -> Result<InterfaceReply<()>, Self::Error> {
        unreachable!()
    }
    fn part_kind(&mut self, _: (), _: &mut X87Stack) -> Result<u32, Self::Error> {
        unreachable!()
    }
    fn part_sample(&mut self, _: (), _: u32, _: u32, _: &mut X87Stack) -> Result<u32, Self::Error> {
        unreachable!()
    }
    fn query_motion(
        &mut self,
        _: Self::Object,
        _: &mut X87Stack,
    ) -> Result<InterfaceReply<()>, Self::Error> {
        unreachable!()
    }
    fn velocity(&mut self, _: (), _: u32, _: &mut X87Stack) -> Result<[u32; 3], Self::Error> {
        unreachable!()
    }
    fn cpt_origin(&mut self, _: u32, _: u32, _: &mut X87Stack) -> Result<[u32; 3], Self::Error> {
        unreachable!()
    }
}

#[test]
#[ignore = "requires AutoDemo and the existing first-owner scene and attachment replays"]
fn loaded_owner_stops_at_scene_and_detached_mesh_supplies_part() {
    use crate::control::timeline::owner_mesh::startup::replay::load_first_owner;
    use fparkan_msh::animesh_pose::vector::initialize_key_scale_13030;

    let mut engine = load_first_owner();
    let mission = engine.loaded.as_mut().unwrap();
    let handle = mission
        .control_device_tables
        .iter()
        .find(|table| table.original_id == Some(crate::OriginalObjectId(0)))
        .unwrap()
        .handle;
    assert!(fparkan_world::transform_state(&engine.world, handle).is_ok());
    let mut sample_scale = 0;
    initialize_key_scale_13030(&mut sample_scale, 0, 0x027f, &mut X87Stack::EMPTY.clone()).unwrap();
    let mut mask = 0;
    initialize_position_mask_29140(&POSITION_FLAGS, &mut mask);
    let mut options = [u32::MAX; 4];
    prepare_part_position_291b0(mask, &mut options);
    assert_eq!(options, [0xfff, 0, 0, 1]);

    let model_index;
    {
        let source = &mut mission
            .control_meshes
            .get_mut(&handle)
            .unwrap()
            .as_mut()
            .unwrap()
            .mesh;
        model_index = source.model_indices()[0].unwrap();
        let mut host = PositionHost {
            owner: source,
            assets: &mission.mission_assets,
            events: StopAtScene::default(),
            sample_scale,
            options,
            mxcsr: 0x1f80,
            cell: 0,
            calls: Vec::new(),
        };
        let mut destination = [0x1234_5678; 3];
        let state = TrackingTargetState {
            target_id: TARGET_ID,
            part: 0,
            position: [0; 3],
            speed: 0,
            validity: 2,
        };
        let result = locate_28c40(
            &state,
            &mut destination,
            &mut host,
            &mut X87Stack::EMPTY.clone(),
        );
        assert!(matches!(
            result,
            Err(TrackingTargetError::Host(MshError::InvalidGeometry(_)))
        ));
        assert_eq!(
            host.calls,
            [
                Call::Lookup(TARGET_ID),
                Call::Query(TARGET_ID),
                Call::Sphere([TARGET_ID, 0])
            ]
        );
        assert_eq!(host.events.0.len(), 1);
        assert_eq!(host.events.0[0].0, 4);
        assert!(!host.events.0[0].1.is_empty());
        assert_eq!(destination, [0x1234_5678; 3]);
    }
    // A separate unattached mesh from the same loaded root visual has no children.
    let model_id = mission.mission_assets.models[model_index].id;
    let visual = mission
        .mission_assets
        .visuals
        .iter()
        .find(|visual| visual.model_id == Some(model_id))
        .unwrap();
    let mut owner = OwnerMesh::default();
    owner
        .append(&mission.mission_assets, Some(visual), 0, None)
        .unwrap();
    assert_eq!(owner.model_indices(), [Some(model_index)]);
    let node_count = owner.pose.view().matrices.len() as u32;
    assert!(node_count > 1);
    let mut host = PositionHost {
        owner: &mut owner,
        assets: &mission.mission_assets,
        events: DetachedEvents(DetachedScene::default()),
        sample_scale,
        options,
        mxcsr: 0x1f80,
        cell: 0,
        calls: Vec::new(),
    };
    // Refresh the detached pose once through the native child traversal.
    let mut prime_stack = X87Stack::EMPTY;
    let mut prime_mxcsr = 0x1f80;
    let mut prime_cell = 0;
    host.owner
        .node_sphere_f3b0(
            host.assets,
            sample_scale,
            &mut host.events,
            TARGET_ID,
            0,
            2,
            &options,
            &mut [0; 4],
            &mut SceneArithmetic {
                stack: &mut prime_stack,
                mxcsr: &mut prime_mxcsr,
                cell: &mut prime_cell,
            },
        )
        .unwrap();
    let latches = host.events.0.latches;
    let mut positions = Vec::new();
    for part in 0..node_count {
        let mut expected = [0; 4];
        let mut direct_stack = X87Stack::EMPTY;
        let mut direct_mxcsr = 0x1f80;
        let mut direct_cell = 0;
        host.owner
            .node_sphere_f3b0(
                host.assets,
                sample_scale,
                &mut host.events,
                TARGET_ID,
                part,
                2,
                &options,
                &mut expected,
                &mut SceneArithmetic {
                    stack: &mut direct_stack,
                    mxcsr: &mut direct_mxcsr,
                    cell: &mut direct_cell,
                },
            )
            .unwrap();
        host.calls.clear();
        host.mxcsr = 0x1f80;
        host.cell = 0;
        let mut stack = X87Stack::EMPTY;
        let mut destination = [0x1234_5678; 3];
        let state = TrackingTargetState {
            target_id: TARGET_ID,
            part,
            position: [0; 3],
            speed: 0,
            validity: 2,
        };
        assert_eq!(
            locate_28c40(&state, &mut destination, &mut host, &mut stack).unwrap(),
            Some(TARGET_ID)
        );
        assert_eq!(
            host.calls,
            [
                Call::Lookup(TARGET_ID),
                Call::Query(TARGET_ID),
                Call::Sphere([TARGET_ID, part])
            ]
        );
        assert_eq!(destination, expected[..3]);
        positions.push(destination);
        assert_eq!(stack, direct_stack);
        assert_eq!((host.mxcsr, host.cell), (direct_mxcsr, direct_cell));
        assert_eq!(host.events.0.latches, latches);
    }
    assert!(positions.iter().any(|position| position != &positions[0]));
    eprintln!("detached root: {node_count} Part positions, {latches} pose traversals");
}

#[test]
#[ignore = "requires AutoDemo and the existing first-owner scene and attachment replays"]
fn loaded_owner_routes_part_through_the_recorded_camera_child() {
    use crate::control::timeline::owner_mesh::startup::replay::load_first_owner;
    use fparkan_msh::animesh_pose::vector::initialize_key_scale_13030;

    let (scene, recorded_nodes) = RecordedCameraChild::from_pose_replay();
    let mut engine = load_first_owner();
    let mission = engine.loaded.as_mut().unwrap();
    let handle = mission
        .control_device_tables
        .iter()
        .find(|table| table.original_id == Some(crate::OriginalObjectId(0)))
        .unwrap()
        .handle;
    assert!(fparkan_world::transform_state(&engine.world, handle).is_ok());
    let owner = &mut mission
        .control_meshes
        .get_mut(&handle)
        .unwrap()
        .as_mut()
        .unwrap()
        .mesh;
    assert_eq!(owner.pose.view().matrices.len(), recorded_nodes);
    let pose = owner.pose.view();
    assert_eq!(*pose.root_world, scene.root_world);
    assert_eq!(pose.matrices[0].world, scene.first_world);
    assert_eq!(pose.matrices[recorded_nodes - 1].world, scene.last_world);

    let mut sample_scale = 0;
    initialize_key_scale_13030(&mut sample_scale, 0, 0x027f, &mut X87Stack::EMPTY.clone()).unwrap();
    let mut mask = 0;
    initialize_position_mask_29140(&POSITION_FLAGS, &mut mask);
    let mut options = [u32::MAX; 4];
    prepare_part_position_291b0(mask, &mut options);
    let mut host = PositionHost {
        owner,
        assets: &mission.mission_assets,
        events: scene,
        sample_scale,
        options,
        mxcsr: 0x1f80,
        cell: 0,
        calls: Vec::new(),
    };

    let mut positions = Vec::new();
    for part in 0..recorded_nodes as u32 {
        let mut destination = [0x1234_5678; 3];
        let state = TrackingTargetState {
            target_id: TARGET_ID,
            part,
            position: [0; 3],
            speed: 0,
            validity: 2,
        };
        host.calls.clear();
        let mut stack = X87Stack::EMPTY;
        let mut direct_stack = X87Stack::EMPTY;
        let mut direct_mxcsr = host.mxcsr;
        let mut direct_cell = host.cell;
        assert_eq!(
            locate_28c40(&state, &mut destination, &mut host, &mut stack).unwrap(),
            Some(TARGET_ID)
        );
        assert_eq!(
            host.calls,
            [
                Call::Lookup(TARGET_ID),
                Call::Query(TARGET_ID),
                Call::Sphere([TARGET_ID, part])
            ]
        );
        // Once the pose has been refreshed, direct and Control queries must
        // read the same live node. Lookup and QI remain supplied by the host.
        let mut expected = [0; 4];
        host.owner
            .node_sphere_f3b0(
                host.assets,
                sample_scale,
                &mut host.events,
                TARGET_ID,
                part,
                2,
                &options,
                &mut expected,
                &mut SceneArithmetic {
                    stack: &mut direct_stack,
                    mxcsr: &mut direct_mxcsr,
                    cell: &mut direct_cell,
                },
            )
            .unwrap();
        assert_eq!(destination, expected[..3], "part {part}");
        if part != 0 {
            assert_eq!(stack, direct_stack, "part {part} x87");
            assert_eq!((host.mxcsr, host.cell), (direct_mxcsr, direct_cell));
        }
        positions.push(destination);
    }
    assert!(positions.iter().any(|position| position != &positions[0]));
    assert_eq!(
        host.events
            .notifications
            .iter()
            .map(|(kind, _)| *kind)
            .collect::<Vec<_>>(),
        [4, 5]
    );
    assert!(host
        .events
        .notifications
        .iter()
        .all(|(_, changed)| !changed.contains(&u32::MAX)));
    assert_eq!(host.events.joints, [u32::MAX, u32::MAX]);
    assert!(host.events.deliveries.is_empty());

    // Exercise slot +0x50 on the same recorded child with an explicit joint
    // selector. The game's Changed selection above does not match this -1 joint.
    let (mut mesh, _) = host.owner.pose.view_with_extent();
    let bounds = host.owner.bounds.as_mut().unwrap();
    notify_pose_children_ae10(
        &mut host.events,
        PoseChildSelection::Joint(u32::MAX),
        5,
        &mut mesh,
        bounds,
        &mut SceneArithmetic {
            stack: &mut X87Stack::EMPTY.clone(),
            mxcsr: &mut host.mxcsr,
            cell: &mut host.cell,
        },
    )
    .unwrap();
    assert_eq!(host.events.joints, [u32::MAX; 3]);
    assert_eq!(
        host.events.deliveries,
        [(host.events.id, host.events.id, 5)]
    );
    eprintln!(
        "recorded camera child: {recorded_nodes} Part positions, two filtered pose notifications"
    );
}
