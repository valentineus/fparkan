//! Whole queries consume the filtered sphere produced by the owner's 0x9510.

use super::*;
use crate::control::timeline::owner_mesh::bounds::{BoundsAccess, BoundsEvents};
use fparkan_msh::animesh_scene::{
    geometry::{mesh_sphere_f3b0, GeometrySphereEax},
    scene_matrix_2470, SceneMatrixSlot, SceneTransform,
};
use fparkan_x87::control::timeline::tracking_options::prepare_whole_position_291e0;

pub(super) struct WholeEvents {
    child: RecordedCameraChild,
    pub(super) scene: SceneTransform,
    pub(super) matrix_calls: Vec<u32>,
}

impl WholeEvents {
    pub(super) fn from_replay(child: RecordedCameraChild) -> Self {
        let path = std::env::var_os("FPARKAN_ANIMESH_OWNER_PLACEMENT_REPLAY").unwrap();
        let replay = std::fs::read_to_string(path).unwrap();
        let mut rows = replay.lines();
        let keys: Vec<_> = rows.next().unwrap().split('\t').collect();
        let values: Vec<_> = rows.next().unwrap().split('\t').collect();
        assert_eq!(keys.len(), values.len());
        assert!(rows.next().is_none());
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
        let ready = word("ready_after").to_le_bytes();
        let scene = SceneTransform {
            parent: Some(word("scene_parent")),
            joint: word("scene_joint") as i32,
            provider: None,
            local: matrix("local_matrix"),
            relative: matrix("grounded_matrix"),
            world: matrix("world_matrix"),
            local_ready: ready[0],
            relative_ready: ready[1],
            world_ready: ready[2],
        };
        assert_eq!(scene.world_ready, 1);
        assert_eq!(scene.world, matrix("mesh_root_world"));
        assert_eq!(scene.world, child.root_world);
        Self {
            child,
            scene,
            matrix_calls: Vec::new(),
        }
    }
}

impl PoseEvents for WholeEvents {
    fn notify(
        &mut self,
        mesh: &mut PoseMatrixMesh<'_>,
        bounds: &mut MeshBounds,
        kind: u32,
        changed: &[u32],
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        self.child.notify(mesh, bounds, kind, changed, arithmetic)
    }
}

impl BoundsEvents for WholeEvents {
    fn bounds_event(
        &mut self,
        event: BoundsEvent<'_>,
        _: &mut PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<Option<u32>, MshError> {
        match event {
            BoundsEvent::SceneMatrix { selector, output } => {
                self.matrix_calls.push(selector);
                let mut slot = None;
                scene_matrix_2470(
                    &mut self.scene,
                    selector,
                    &mut slot,
                    arithmetic.mxcsr,
                    arithmetic.stack,
                    |_, _, _, _, _| panic!("unexpected unready scene matrix"),
                )?;
                assert_eq!(slot, Some(SceneMatrixSlot::World));
                *output = Some(*self.scene.matrix(slot.unwrap()));
                Ok(None)
            }
            _ => panic!("unexpected bounds callback after the recorded startup"),
        }
    }
}

struct WholeHost<'a> {
    owner: &'a mut OwnerMesh,
    assets: &'a MissionAssets,
    events: WholeEvents,
    sample_scale: u32,
    options: [u32; 4],
    mxcsr: u32,
    cell: u32,
    calls: Vec<Call>,
}

impl TrackingTargetHost for WholeHost<'_> {
    type Object = u32;
    type Position = u32;
    type Parts = ();
    type Motion = ();
    type Error = MshError;

    fn owner_identity(&mut self, _: &mut X87Stack) -> Result<u32, MshError> {
        unreachable!()
    }

    fn lookup(&mut self, id: u32, _: &mut X87Stack) -> Result<Option<u32>, MshError> {
        self.calls.push(Call::Lookup(id));
        Ok((id == TARGET_ID).then_some(id))
    }

    fn query_position(
        &mut self,
        object: u32,
        _: &mut X87Stack,
    ) -> Result<InterfaceReply<u32>, MshError> {
        assert_eq!(object, TARGET_ID);
        self.calls.push(Call::Query(object));
        Ok(InterfaceReply {
            reported: true,
            pointer: Some(object),
        })
    }

    fn read_position(
        &mut self,
        position: u32,
        key: [u32; 2],
        descriptor: PositionDescriptor,
        stack: &mut X87Stack,
    ) -> Result<[u32; 3], MshError> {
        assert_eq!(position, TARGET_ID);
        assert_eq!(descriptor, PositionDescriptor::Whole);
        assert_eq!(key, [TARGET_ID, 0]);
        self.calls.push(Call::Sphere(key));
        let mut access = self
            .owner
            .access(self.assets, self.sample_scale, &mut self.events)?;
        let mut bounds = BoundsAccess::new(&mut access.matrix, access.parts, access.filtered_ready);
        let mut sphere = [0; 4];
        let eax = mesh_sphere_f3b0(
            &mut bounds,
            key,
            2,
            self.options,
            &mut sphere,
            &mut SceneArithmetic {
                stack,
                mxcsr: &mut self.mxcsr,
                cell: &mut self.cell,
            },
        )?;
        assert_eq!(eax, GeometrySphereEax::Word(sphere[3]));
        Ok(sphere[..3].try_into().unwrap())
    }

    fn world_translation(
        &mut self,
        _: u32,
        _: u32,
        _: &mut X87Stack,
    ) -> Result<[u32; 3], MshError> {
        unreachable!()
    }
    fn query_parts(&mut self, _: u32, _: &mut X87Stack) -> Result<InterfaceReply<()>, MshError> {
        unreachable!()
    }
    fn part_kind(&mut self, _: (), _: &mut X87Stack) -> Result<u32, MshError> {
        unreachable!()
    }
    fn part_sample(&mut self, _: (), _: u32, _: u32, _: &mut X87Stack) -> Result<u32, MshError> {
        unreachable!()
    }
    fn query_motion(&mut self, _: u32, _: &mut X87Stack) -> Result<InterfaceReply<()>, MshError> {
        unreachable!()
    }
    fn velocity(&mut self, _: (), _: u32, _: &mut X87Stack) -> Result<[u32; 3], MshError> {
        unreachable!()
    }
    fn cpt_origin(&mut self, _: u32, _: u32, _: &mut X87Stack) -> Result<[u32; 3], MshError> {
        unreachable!()
    }
}

#[test]
#[ignore = "requires AutoDemo and the existing first-owner scene and attachment replays"]
fn whole_reads_the_filtered_sphere_from_the_loaded_owner() {
    use crate::control::timeline::owner_mesh::startup::replay::load_first_owner;
    use fparkan_msh::animesh_pose::vector::initialize_key_scale_13030;
    use fparkan_x87::ngi32::point::transform_point_23fc0;

    let (child, _) = RecordedCameraChild::from_pose_replay();
    let events = WholeEvents::from_replay(child);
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
    assert_eq!(*owner.pose.view().root_world, events.scene.world);
    assert!(owner.filtered_ready);
    assert_eq!(owner.bounds.as_ref().unwrap().dirty, 0);
    let mut sample_scale = 0;
    initialize_key_scale_13030(&mut sample_scale, 0, 0x027f, &mut X87Stack::EMPTY.clone()).unwrap();
    let mut mask = 0;
    initialize_position_mask_29140(&POSITION_FLAGS, &mut mask);
    let mut options = [u32::MAX; 4];
    assert_eq!(prepare_whole_position_291e0(mask, &mut options), mask);
    assert_eq!(options, [0xfff, 0, 1, 2]);

    let mut host = WholeHost {
        owner,
        assets: &mission.mission_assets,
        events,
        sample_scale,
        options,
        mxcsr: 0x1f80,
        cell: 0,
        calls: Vec::new(),
    };
    host.owner
        .update_bounds_9510(
            host.assets,
            sample_scale,
            &mut host.events,
            &mut SceneArithmetic {
                stack: &mut X87Stack::EMPTY.clone(),
                mxcsr: &mut host.mxcsr,
                cell: &mut host.cell,
            },
        )
        .unwrap();
    let filtered = host.owner.bounds.as_ref().unwrap().filtered_sphere;
    assert!(host.owner.filtered_ready);
    assert_eq!(host.owner.bounds.as_ref().unwrap().dirty, 0);
    assert_ne!(filtered, host.owner.bounds.as_ref().unwrap().sphere);

    for part in [u32::MAX, u32::MAX - 1] {
        host.calls.clear();
        let mut destination = [0x1234_5678; 3];
        let state = TrackingTargetState {
            target_id: TARGET_ID,
            part,
            position: [0; 3],
            speed: 0,
            validity: 2,
        };
        let mut stack = X87Stack::EMPTY;
        let mut expected_stack = X87Stack::EMPTY;
        let mut point = [filtered[0], filtered[1], filtered[2]];
        let matrix = host.events.scene.world[..12].try_into().unwrap();
        transform_point_23fc0(matrix, &mut point, &mut expected_stack);
        let matrices_before = host.events.matrix_calls.len();
        assert_eq!(
            locate_28c40(&state, &mut destination, &mut host, &mut stack).unwrap(),
            Some(TARGET_ID)
        );
        assert_eq!(destination, point);
        assert_eq!(stack, expected_stack);
        assert_eq!(
            host.calls,
            [
                Call::Lookup(TARGET_ID),
                Call::Query(TARGET_ID),
                Call::Sphere([TARGET_ID, 0])
            ]
        );
        assert_eq!(&host.events.matrix_calls[matrices_before..], [2]);
    }

    // World3D lookup rejects ID zero before the Whole descriptor is used.
    host.calls.clear();
    let zero = TrackingTargetState {
        target_id: 0,
        part: 7,
        position: [0; 3],
        speed: 0,
        validity: 2,
    };
    let mut destination = [0x1234_5678; 3];
    assert_eq!(
        locate_28c40(
            &zero,
            &mut destination,
            &mut host,
            &mut X87Stack::EMPTY.clone()
        )
        .unwrap(),
        None
    );
    assert_eq!(destination, [0x1234_5678; 3]);
    assert_eq!(host.calls, [Call::Lookup(0)]);
}
