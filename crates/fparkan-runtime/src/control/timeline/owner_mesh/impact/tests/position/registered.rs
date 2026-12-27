//! Runtime identity and position queries on one loaded owner. The TMA identity
//! and native World3D packed ID have separate lookup contracts.

use super::{whole::WholeEvents, *};
use crate::control::timeline::owner_mesh::bounds::BoundsAccess;
use fparkan_msh::{
    animesh_agent::{loader::AgentLoadImage, name_rows::AgentNameRows},
    animesh_scene::{
        geometry::{mesh_sphere_f3b0, GeometrySphereEax},
        initialize_scene_image_1000,
        query::{query_interface_1320, query_mesh_6e50},
    },
};
use fparkan_world::{
    handle_by_original_id, transform_state, ObjectHandle, OriginalObjectId, World,
};
use fparkan_x87::{
    control::damage_selector::{read_damage_selector_87f0, write_damage_selector_8810},
    control::node_value::node_value_dc40,
    control::timeline::tracking_options::prepare_whole_position_291e0,
    control::timeline::tracking_target::track_28640,
    ngi32::point::transform_point_23fc0,
};

const AGENT: u32 = 0x6000_0000;
const MESH: u32 = 0x6100_0000;

/// Project the loader's +0x144 -> +0x218 copy using the actual query routines.
/// These addresses identify the test's scene and mesh, independently of TMA IDs.
fn position_image() -> AgentLoadImage {
    let mut image = AgentLoadImage {
        words: [0; 0x7bc / 4],
        names: AgentNameRows {
            storage: None,
            length: 0,
            capacity: 0,
        },
    };
    initialize_scene_image_1000(
        &mut image,
        &mut X87Stack::EMPTY.clone(),
        AGENT,
        0x1000_0000,
        0,
        0,
        |_, _, size| {
            assert_eq!(size, 0x28);
            Ok::<_, ()>(0x6200_0000)
        },
    )
    .unwrap();
    let mut position = 0;
    assert_eq!(query_mesh_6e50(MESH + 0x14, 0x20, &mut position), 1);
    assert_eq!(position, MESH + 8);
    image.words[0x144 / 4] = position;
    image.words[0x218 / 4] = image.words[0x144 / 4];
    image
}

struct LivePosition<'a> {
    world: &'a World,
    handle: ObjectHandle,
    image: AgentLoadImage,
    owner: &'a mut OwnerMesh,
    assets: &'a MissionAssets,
    events: WholeEvents,
    sample_scale: u32,
    mxcsr: u32,
    cell: u32,
}

impl LivePosition<'_> {
    fn query(&self, handle: ObjectHandle) -> Result<u32, MshError> {
        if handle != self.handle || transform_state(self.world, handle).is_err() {
            return Err(MshError::InvalidGeometry(
                "retired or different owner generation".into(),
            ));
        }
        let mut position = 0;
        let status = query_interface_1320(
            self.image.words[1],
            0x20,
            &mut position,
            |offset| {
                assert_eq!(offset, 0x218);
                Ok::<_, MshError>(self.image.words[offset as usize / 4])
            },
            |_, _, _| panic!("unexpected outer scene"),
        )?;
        assert_eq!(status, 1);
        assert_eq!(position, MESH + 8);
        Ok(position)
    }

    fn read(
        &mut self,
        handle: ObjectHandle,
        key: [u32; 2],
        descriptor: PositionDescriptor,
        options: [u32; 4],
        stack: &mut X87Stack,
    ) -> Result<([u32; 4], GeometrySphereEax), MshError> {
        self.query(handle)?;
        self.read_after_query(key, descriptor, options, stack)
    }

    fn read_after_query(
        &mut self,
        key: [u32; 2],
        descriptor: PositionDescriptor,
        options: [u32; 4],
        stack: &mut X87Stack,
    ) -> Result<([u32; 4], GeometrySphereEax), MshError> {
        let mut output = [0; 4];
        let mut arithmetic = SceneArithmetic {
            stack,
            mxcsr: &mut self.mxcsr,
            cell: &mut self.cell,
        };
        let eax = match descriptor {
            PositionDescriptor::Part => self.owner.node_sphere_f3b0(
                self.assets,
                self.sample_scale,
                &mut self.events,
                key[0],
                key[1],
                2,
                &options,
                &mut output,
                &mut arithmetic,
            )?,
            PositionDescriptor::Whole => {
                let mut access =
                    self.owner
                        .access(self.assets, self.sample_scale, &mut self.events)?;
                let mut bounds =
                    BoundsAccess::new(&mut access.matrix, access.parts, access.filtered_ready);
                mesh_sphere_f3b0(&mut bounds, key, 2, options, &mut output, &mut arithmetic)?
            }
        };
        Ok((output, eax))
    }
}

/// The two interfaces project the same loaded physical owner. The test token
/// identifies the target independently of both the TMA ID and owner identity.
struct PhysicalTracking<'a> {
    position: LivePosition<'a>,
    damage: &'a mut crate::node_stage::update::OwnerDamageState,
    row: &'a crate::MissionControlNodeProviderRow,
    options: [u32; 4],
    calls: Vec<&'static str>,
    last_position: Option<[u32; 3]>,
    last_sample: Option<u32>,
}

impl TrackingTargetHost for PhysicalTracking<'_> {
    type Object = ObjectHandle;
    type Position = ObjectHandle;
    type Parts = ObjectHandle;
    type Motion = ();
    type Error = MshError;

    fn owner_identity(&mut self, _: &mut X87Stack) -> Result<u32, MshError> {
        self.calls.push("identity");
        Ok(0x1400_0000)
    }

    fn lookup(&mut self, id: u32, _: &mut X87Stack) -> Result<Option<ObjectHandle>, MshError> {
        self.calls.push("lookup");
        if id == TARGET_ID && transform_state(self.position.world, self.position.handle).is_ok() {
            Ok(Some(self.position.handle))
        } else {
            Ok(None)
        }
    }

    fn query_position(
        &mut self,
        object: ObjectHandle,
        _: &mut X87Stack,
    ) -> Result<InterfaceReply<ObjectHandle>, MshError> {
        self.calls.push("position interface");
        self.position.query(object)?;
        Ok(InterfaceReply {
            reported: true,
            pointer: Some(object),
        })
    }

    fn read_position(
        &mut self,
        position: ObjectHandle,
        key: [u32; 2],
        descriptor: PositionDescriptor,
        stack: &mut X87Stack,
    ) -> Result<[u32; 3], MshError> {
        self.calls.push("part position");
        assert_eq!(position, self.position.handle);
        let (sphere, _) = self
            .position
            .read_after_query(key, descriptor, self.options, stack)?;
        let result = sphere[..3].try_into().unwrap();
        self.last_position = Some(result);
        Ok(result)
    }

    fn world_translation(
        &mut self,
        _: ObjectHandle,
        _: u32,
        _: &mut X87Stack,
    ) -> Result<[u32; 3], MshError> {
        panic!("unexpected fallback translation")
    }

    fn query_parts(
        &mut self,
        object: ObjectHandle,
        _: &mut X87Stack,
    ) -> Result<InterfaceReply<ObjectHandle>, MshError> {
        self.calls.push("parts interface");
        assert_eq!(object, self.position.handle);
        Ok(InterfaceReply {
            reported: true,
            pointer: Some(object),
        })
    }

    fn part_kind(&mut self, parts: ObjectHandle, _: &mut X87Stack) -> Result<u32, MshError> {
        self.calls.push("selector 87f0");
        assert_eq!(parts, self.position.handle);
        Ok(read_damage_selector_87f0(self.damage))
    }

    fn part_sample(
        &mut self,
        parts: ObjectHandle,
        part: u32,
        selector: u32,
        stack: &mut X87Stack,
    ) -> Result<u32, MshError> {
        self.calls.push("sample dc40");
        assert_eq!(parts, self.position.handle);
        assert_eq!((part, selector), (5, 1));
        let mut source = crate::node_stage::maximum::ProviderValue {
            row: self.row,
            ordinal: 5,
            multiplier: None,
            product: None,
        };
        let mut value = 0;
        let reported = node_value_dc40(&mut source, part, selector, &mut value, stack)
            .map_err(|field| MshError::InvalidGeometry(field.into()))?;
        assert!(reported);
        self.last_sample = Some(value);
        Ok(value)
    }

    fn query_motion(
        &mut self,
        _: ObjectHandle,
        _: &mut X87Stack,
    ) -> Result<InterfaceReply<()>, MshError> {
        panic!("unexpected motion query after selector rejection")
    }

    fn velocity(&mut self, _: (), _: u32, _: &mut X87Stack) -> Result<[u32; 3], MshError> {
        panic!("unexpected velocity after selector rejection")
    }

    fn cpt_origin(&mut self, _: u32, _: u32, _: &mut X87Stack) -> Result<[u32; 3], MshError> {
        panic!("unexpected intercept after selector rejection")
    }
}

#[test]
#[ignore = "requires AutoDemo and the recorded first-owner scene and attachment replays"]
fn runtime_handle_reads_part_and_whole_on_the_same_generation() {
    use crate::control::timeline::owner_mesh::startup::replay::load_first_owner;
    use fparkan_msh::animesh_pose::vector::initialize_key_scale_13030;

    let (child, _) = RecordedCameraChild::from_pose_replay();
    let events = WholeEvents::from_replay(child);
    let mut engine = load_first_owner();
    let id = OriginalObjectId(0);
    let handle = handle_by_original_id(&engine.world, id).unwrap();
    let mut stale = handle;
    stale.generation = stale.generation.wrapping_add(1);
    let mission = engine.loaded.as_mut().unwrap();
    let table = mission
        .control_device_tables
        .iter()
        .find(|t| t.original_id == Some(id))
        .unwrap();
    assert_eq!(table.handle, handle);
    assert_eq!(table.native_control_class.unwrap().class_id, 4);
    let crate::MissionControlNodeProviderTableStatus::Available(rows) = &table.node_provider_status
    else {
        panic!("loaded owner has no NDP provider table")
    };
    assert_eq!(rows.len(), 33);
    let row = &rows[5];
    assert_eq!((row.unit_component_index, row.source_row_index), (0, 5));
    assert_eq!(row.source, rows[0].source);
    let mesh_row = row.initial_mesh_state.expect("NDP row 5 has MSH metadata");
    assert_eq!(
        (mesh_row.parent_index, mesh_row.flags, mesh_row.stage_count),
        (4, 0, 1)
    );
    assert!(row.mesh_state.is_some());
    assert_eq!(row.current_amount_bits, 0x4409_8000);
    assert_eq!(row.current_type1_value_bits, 0x3f80_0000);
    let physical = mission
        .control_meshes
        .get_mut(&handle)
        .unwrap()
        .as_mut()
        .unwrap();
    let owner = &mut physical.mesh;
    let damage = &mut physical.damage;
    let root_model = owner.model(&mission.mission_assets, 0).expect("root MSH");
    let node = fparkan_msh::node38_metadata(&root_model.validated, fparkan_msh::NodeId(5))
        .expect("root MSH node 5");
    assert_eq!(node.parent_or_link_raw, 4);
    assert!(owner.pose.view().matrices.len() > 5);
    eprintln!(
        "owner {handle:?}, NDP {:?}, MSH {:?}",
        row.source, root_model.source
    );
    assert_eq!(*owner.pose.view().root_world, events.scene.world);
    assert!(owner.filtered_ready);
    assert_eq!(owner.bounds.as_ref().unwrap().dirty, 0);
    let mut sample_scale = 0;
    initialize_key_scale_13030(&mut sample_scale, 0, 0x027f, &mut X87Stack::EMPTY.clone()).unwrap();
    let mut host = LivePosition {
        world: &engine.world,
        handle,
        image: position_image(),
        owner,
        assets: &mission.mission_assets,
        events,
        sample_scale,
        mxcsr: 0x1f80,
        cell: 0,
    };
    assert!(transform_state(host.world, stale).is_err());
    assert!(host.query(stale).is_err());

    let mut mask = 0;
    initialize_position_mask_29140(&POSITION_FLAGS, &mut mask);
    let mut part_options = [0; 4];
    prepare_part_position_291b0(mask, &mut part_options);
    let mut whole_options = [0; 4];
    prepare_whole_position_291e0(mask, &mut whole_options);
    let nodes = host.owner.pose.view().matrices.len() as u32;
    assert!(nodes > 1);
    let mut positions = Vec::new();
    for part in 0..nodes {
        let mut stack = X87Stack::EMPTY;
        let output = host
            .read(
                handle,
                [id.0, part],
                PositionDescriptor::Part,
                part_options,
                &mut stack,
            )
            .unwrap();
        // The first query may refresh the pose. Check the now-current node
        // directly on the same owner without resetting its dirty state.
        let mut direct = [0; 4];
        let direct_eax = host
            .owner
            .node_sphere_f3b0(
                host.assets,
                host.sample_scale,
                &mut host.events,
                id.0,
                part,
                2,
                &part_options,
                &mut direct,
                &mut SceneArithmetic {
                    stack: &mut X87Stack::EMPTY.clone(),
                    mxcsr: &mut host.mxcsr,
                    cell: &mut host.cell,
                },
            )
            .unwrap();
        assert_eq!(output, (direct, direct_eax), "part {part}");
        positions.push(output.0);
    }
    assert!(positions.iter().any(|position| position != &positions[0]));
    let filtered = host.owner.bounds.as_ref().unwrap().filtered_sphere;
    let mut expected = [filtered[0], filtered[1], filtered[2]];
    let mut expected_stack = X87Stack::EMPTY;
    transform_point_23fc0(
        host.events.scene.world[..12].try_into().unwrap(),
        &mut expected,
        &mut expected_stack,
    );
    let mut stack = X87Stack::EMPTY;
    let result = host
        .read(
            handle,
            [id.0, 0],
            PositionDescriptor::Whole,
            whole_options,
            &mut stack,
        )
        .unwrap();
    assert_eq!(result.0[..3], expected);
    assert_eq!(result.0[3], filtered[3]);
    assert_eq!(result.1, GeometrySphereEax::Word(filtered[3]));
    assert_eq!(stack, expected_stack);
    assert_eq!(host.events.matrix_calls, [2]);
    // The target token, owner identity and TMA ID are separate namespaces.
    // The selector belongs to the very same PhysicalOwner as the queried mesh.
    assert_ne!(TARGET_ID, id.0);
    assert_ne!(TARGET_ID, 0x1400_0000);
    let initial_selector = read_damage_selector_87f0(damage);
    assert_eq!(initial_selector, 0x0000_ffff);
    write_damage_selector_8810(damage, 0x1234_fffe);
    assert_eq!(read_damage_selector_87f0(damage), 0x1234_fffe);
    let mut tracking = PhysicalTracking {
        position: host,
        damage,
        row,
        options: part_options,
        calls: Vec::new(),
        last_position: None,
        last_sample: None,
    };
    let part = nodes - 1;
    let mut state = TrackingTargetState {
        target_id: TARGET_ID,
        part,
        position: [0x1234_5678; 3],
        speed: 0x3f80_0000,
        validity: 1,
    };
    let mut stack = X87Stack::EMPTY;
    assert!(!track_28640(
        &mut state,
        &fparkan_x87::control::timeline::tracking_target::TrackingOwnerMotion {
            velocity: [0; 3],
            cpt_index: 0,
        },
        &mut tracking,
        &mut stack,
    )
    .unwrap());
    assert_eq!(
        state,
        TrackingTargetState {
            target_id: TARGET_ID,
            part,
            position: [0x1234_5678; 3],
            speed: 0x3f80_0000,
            validity: 2,
        }
    );
    assert_eq!(
        tracking.last_position,
        Some(positions[part as usize][..3].try_into().unwrap())
    );
    assert_eq!(
        tracking.calls,
        [
            "identity",
            "lookup",
            "position interface",
            "part position",
            "parts interface",
            "selector 87f0",
        ]
    );
    assert_eq!(read_damage_selector_87f0(tracking.damage), 0x1234_fffe);
    write_damage_selector_8810(tracking.damage, initial_selector);
    tracking.calls.clear();
    tracking.last_position = None;
    let mut state = TrackingTargetState {
        target_id: TARGET_ID,
        part: 5,
        position: [0x1234_5678; 3],
        speed: 0,
        validity: 2,
    };
    let mut stack = X87Stack::EMPTY;
    assert!(track_28640(
        &mut state,
        &fparkan_x87::control::timeline::tracking_target::TrackingOwnerMotion {
            velocity: [0; 3],
            cpt_index: 0,
        },
        &mut tracking,
        &mut stack,
    )
    .unwrap());
    let expected_position: [u32; 3] = positions[5][..3].try_into().unwrap();
    assert_eq!(tracking.last_position, Some(expected_position));
    assert_eq!(tracking.last_sample, Some(row.current_type1_value_bits));
    assert_eq!(
        state,
        TrackingTargetState {
            target_id: TARGET_ID,
            part: 5,
            position: expected_position,
            speed: 0,
            validity: 1,
        }
    );
    assert_eq!(
        tracking.calls,
        [
            "identity",
            "lookup",
            "position interface",
            "part position",
            "parts interface",
            "selector 87f0",
            "parts interface",
            "sample dc40",
        ]
    );
    let host = tracking.position;
    // The native GetIGObject rejects zero. This test exercises the TMA handle
    // lookup and geometry independently; it does not establish a packed ID.
    assert_eq!(handle_by_original_id(host.world, id), Some(handle));
    drop(host);
    fparkan_world::request_delete(&mut engine.world, handle).unwrap();
    assert_eq!(handle_by_original_id(&engine.world, id), None);
    assert!(transform_state(&engine.world, handle).is_err());
}
