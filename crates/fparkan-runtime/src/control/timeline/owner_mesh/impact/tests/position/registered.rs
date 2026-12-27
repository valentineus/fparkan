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
    control::timeline::tracking_options::prepare_whole_position_291e0,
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
    assert_eq!(
        mission
            .control_device_tables
            .iter()
            .find(|t| t.original_id == Some(id))
            .unwrap()
            .handle,
        handle
    );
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
    // The native GetIGObject rejects zero. This test exercises the TMA handle
    // lookup and geometry independently; it does not establish a packed ID.
    assert_eq!(handle_by_original_id(host.world, id), Some(handle));
    drop(host);
    fparkan_world::request_delete(&mut engine.world, handle).unwrap();
    assert_eq!(handle_by_original_id(&engine.world, id), None);
    assert!(transform_state(&engine.world, handle).is_err());
}
