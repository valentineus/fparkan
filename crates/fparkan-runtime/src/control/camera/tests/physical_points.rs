//! Replay the two camera point queries on uniquely matched physical owners.

use super::*;
use crate::control::timeline::owner_mesh::matrix::{MatrixAccess, PoseEvents};
use crate::{
    create, load_gameplay_mission, EngineServices, MissionControlDeviceTableStatus, MissionMode,
    MissionRequest, MissionStartupInput,
};
use fparkan_msh::{
    animesh_pose::{cache::PoseMatrixMesh, vector::initialize_key_scale_13030},
    animesh_scene::{bounds::MeshBounds, setter::SceneArithmetic},
    MshError,
};
use fparkan_vfs::DirectoryVfs;
use fparkan_x87::{
    control::{
        camera::{
            evaluation::{evaluate_camera_234c0, CameraEvaluationHost},
            points::PointArithmetic,
        },
        camera_motion::CameraMotion,
    },
    X87Stack,
};
use std::{collections::BTreeSet, sync::Arc};

fn bytes(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len() % 2, 0);
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn words(data: &[u8]) -> Vec<u32> {
    assert_eq!(data.len() % 4, 0);
    data.chunks_exact(4)
        .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
        .collect()
}

fn put_words(data: &mut Vec<u8>, words: &[u32]) {
    for word in words {
        data.extend_from_slice(&word.to_le_bytes());
    }
}

fn motion(words: &[u32]) -> CameraMotion {
    CameraMotion {
        time_origin: words[0],
        power: words[1],
        frequency: words[2],
        transition_seconds: words[3],
        target: words[4..7].try_into().unwrap(),
        offset: words[7..10].try_into().unwrap(),
        previous: words[10..13].try_into().unwrap(),
        transitioning: words[13] as u8,
    }
}

fn motion_words(motion: &CameraMotion, last: u32) -> Vec<u32> {
    let mut words = vec![
        motion.time_origin,
        motion.power,
        motion.frequency,
        motion.transition_seconds,
    ];
    words.extend(motion.target);
    words.extend(motion.offset);
    words.extend(motion.previous);
    words.push((last & 0xffff_ff00) | u32::from(motion.transitioning));
    words
}

fn point(words: &[u32]) -> CameraPoint {
    CameraPoint {
        node: words[0],
        position: words[1..4].try_into().unwrap(),
        direction: words[4..7].try_into().unwrap(),
    }
}

struct Case {
    sequence: usize,
    device: u32,
    request: Vec<u8>,
    response: Vec<u8>,
    captured_motion: Vec<u8>,
    published: Vec<u8>,
    captured_fp: Vec<u8>,
    points: [CameraPoint; 2],
}

impl Case {
    fn read(line: &str) -> Self {
        let fields: Vec<_> = line.split_ascii_whitespace().collect();
        let [sequence, device, clock, request, response, captured_motion, _, published, captured_fp] =
            fields.as_slice()
        else {
            panic!("invalid camera replay row");
        };
        let request = bytes(request);
        let response = bytes(response);
        assert_eq!(request.len(), 372);
        assert_eq!(response.len(), 340);
        let r = words(&request[..292]);
        assert_eq!(r[0], u32::from_str_radix(clock, 16).unwrap());
        Self {
            sequence: sequence.parse().unwrap(),
            device: u32::from_str_radix(device, 16).unwrap(),
            points: [point(&r[27..34]), point(&r[34..41])],
            request,
            response,
            captured_motion: bytes(captured_motion),
            published: bytes(published),
            captured_fp: bytes(captured_fp),
        }
    }
}

// These packets contain the matrices at the camera boundary, but no pose
// inputs for reconstructing them. The selected matrices are installed as
// replay inputs in the loaded mesh, and other nodes remain untouched.
struct CleanPose;

impl PoseEvents for CleanPose {
    fn notify(
        &mut self,
        _: &mut PoseMatrixMesh<'_>,
        _: &mut MeshBounds,
        kind: u32,
        _: &[u32],
        _: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        Err(MshError::InvalidGeometry(format!(
            "AniMesh.dll RVA 0x8b30: unexpected clean-pose notification {kind}"
        )))
    }
}

struct Host<'a, 'mesh> {
    access: &'a mut MatrixAccess<'mesh, CleanPose>,
    binding: u32,
    points: [CameraPoint; 2],
    scale: [u32; 3],
    clock: u32,
    flags: u32,
    mode: u32,
    phase: [u32; 2],
    matrices: [[u32; 16]; 2],
    calls: Vec<u32>,
    events: Vec<[u32; 6]>,
    published: [u32; 16],
}

impl Host<'_, '_> {
    fn event(&mut self, kind: u32, argument: u32, motion: &CameraMotion, stack: &X87Stack) {
        self.events.push([
            kind,
            argument,
            u32::from(stack.status),
            motion.offset[0],
            motion.offset[1],
            motion.offset[2],
        ]);
    }
}

impl CameraEvaluationHost for Host<'_, '_> {
    type MeshError = MshError;

    fn query_receiver(
        &mut self,
        iid: u32,
        motion: &mut CameraMotion,
        stack: &mut X87Stack,
        _: &mut u32,
    ) {
        self.event(1, iid, motion, stack);
    }

    fn receiver_flags(
        &mut self,
        slot: u32,
        motion: &mut CameraMotion,
        stack: &mut X87Stack,
        _: &mut u32,
    ) -> u32 {
        assert_eq!(slot, 0x50);
        self.event(2, self.flags, motion, stack);
        self.flags
    }

    fn clock(&mut self) -> u32 {
        self.clock
    }

    fn binding(&mut self) -> Option<u32> {
        Some(self.binding)
    }

    fn point(&mut self, binding: u32, slot: u32) -> Option<(CameraPoint, [u32; 3])> {
        assert_eq!(binding, self.binding);
        self.points
            .get(slot as usize)
            .copied()
            .map(|p| (p, self.scale))
    }

    fn mesh(
        &mut self,
        node: u32,
        mode: u32,
        motion: &mut CameraMotion,
        arithmetic: PointArithmetic<'_>,
        cell: &mut u32,
    ) -> Result<Option<[u32; 16]>, MshError> {
        assert_eq!(mode, 0);
        let index = self.calls.len();
        assert_eq!(node, self.points[index].node, "camera query order");
        self.calls.push(node);
        self.event(3, node, motion, arithmetic.stack);
        let address = self.access.node_matrix_address_5320(
            node,
            mode,
            &mut SceneArithmetic {
                stack: arithmetic.stack,
                mxcsr: arithmetic.mxcsr,
                cell,
            },
        )?;
        let address = address.expect("selector 0 must return a matrix address");
        assert_eq!(address, node.wrapping_mul(0x130).wrapping_add(0x60));
        let matrix = self.access.matrix(address).copied();
        assert_eq!(
            matrix,
            Some(self.matrices[index]),
            "node {node} model matrix"
        );
        Ok(matrix)
    }

    fn camera_parameters(&mut self) -> (u32, [u32; 2]) {
        (self.mode, self.phase)
    }

    fn publish(
        &mut self,
        selector: u32,
        matrix: &[u32; 16],
        motion: &mut CameraMotion,
        stack: &mut X87Stack,
        _: &mut u32,
    ) {
        self.event(4, selector, motion, stack);
        self.published = *matrix;
    }
}

fn replay(
    case: &Case,
    access: &mut MatrixAccess<'_, CleanPose>,
    binding: u32,
    points: [CameraPoint; 2],
) {
    let r = words(&case.request[..292]);
    let mut motion = motion(&r[10..24]);
    let mut stack = X87Stack {
        status: r[8] as u16,
        tags: r[9] as u16,
        ..X87Stack::EMPTY
    };
    for (slot, raw) in stack
        .st
        .iter_mut()
        .zip(case.request[292..].chunks_exact(10))
    {
        slot.copy_from_slice(raw);
    }
    let mut mxcsr = r[6];
    let mut cell = r[7];
    let mut host = Host {
        access,
        binding,
        points,
        scale: r[24..27].try_into().unwrap(),
        clock: r[0],
        flags: r[5],
        mode: r[1],
        phase: r[2..4].try_into().unwrap(),
        matrices: [r[41..57].try_into().unwrap(), r[57..73].try_into().unwrap()],
        calls: Vec::new(),
        events: Vec::new(),
        published: [0; 16],
    };
    evaluate_camera_234c0(
        &mut motion,
        Some(&mut host),
        PointArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
        },
        &mut cell,
    )
    .unwrap();
    assert_eq!(
        host.calls,
        points.map(|p| p.node),
        "case {} calls",
        case.sequence
    );
    let mut actual = Vec::new();
    put_words(&mut actual, &motion_words(&motion, r[23]));
    put_words(&mut actual, &[host.events.len() as u32]);
    for event in &host.events {
        put_words(&mut actual, event);
    }
    actual.resize(15 * 4 + 5 * 6 * 4, 0);
    put_words(
        &mut actual,
        &[mxcsr, cell, u32::from(stack.status), u32::from(stack.tags)],
    );
    put_words(&mut actual, &host.published);
    actual.extend_from_slice(stack.st.as_flattened());
    assert_eq!(
        &actual[..56],
        case.captured_motion,
        "case {} captured motion",
        case.sequence
    );
    assert_eq!(
        &actual[180..196],
        case.captured_fp,
        "case {} captured FP and length cell",
        case.sequence
    );
    assert_eq!(
        &actual[196..260],
        case.published,
        "case {} Terrain publication",
        case.sequence
    );
    assert_eq!(
        actual, case.response,
        "case {} isolated native response, device {:08x} clock {:08x}",
        case.sequence, case.device, r[0]
    );
}

#[test]
#[ignore = "requires GOG AutoDemo and the checked native camera replay"]
fn physical_camera_queries_match_unique_loaded_owners() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT").expect("GOG root");
    let input = std::fs::read_to_string(
        std::env::var_os("FPARKAN_CAMERA_PUBLISH_REPLAY").expect("camera replay"),
    )
    .unwrap();
    let cases: Vec<_> = input
        .lines()
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
        .map(Case::read)
        .collect();
    assert_eq!(cases.len(), 36);
    let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).unwrap();
    load_gameplay_mission(
        &mut engine,
        MissionRequest {
            key: "MISSIONS/Autodemo.00/data.tma".into(),
            mode: MissionMode::AutoDemo,
        },
        MissionStartupInput {
            queue_time_ms: 0,
            research_creation_gate: false,
        },
        None,
    )
    .unwrap();
    let mission = engine.loaded.as_mut().unwrap();
    // A native device is eligible only when both complete CPT records match
    // the first physical tag-4 binding of exactly one loaded owner.
    let mut candidates = Vec::new();
    let mut native_devices = BTreeSet::new();
    let mut ambiguous = 0;
    let mut unmatched = 0;
    let mut missing_mesh = 0;
    for case in &cases {
        if !native_devices.insert(case.device) {
            continue;
        }
        assert!(cases
            .iter()
            .filter(|other| other.device == case.device)
            .all(|other| other.points == case.points));
        let matches: Vec<_> = mission
            .control_device_tables
            .iter()
            .enumerate()
            .filter_map(|(index, table)| {
                let components = mission
                    .mission_assets
                    .object_component_controls
                    .get(index)?;
                let camera = resolve_camera(table, components)?;
                (camera.mesh_points() == case.points).then_some(index)
            })
            .collect();
        if matches.is_empty() {
            unmatched += 1;
        } else if matches.len() > 1 {
            ambiguous += 1;
        } else {
            let index = matches[0];
            let table = &mission.control_device_tables[index];
            if table.original_id.is_some()
                && mission
                    .control_meshes
                    .get(&table.handle)
                    .is_some_and(Result::is_ok)
            {
                candidates.push((table.original_id.unwrap().0, case.device, index));
            } else {
                missing_mesh += 1;
            }
        }
    }
    candidates.sort_unstable();
    let mut reverse_ambiguous = 0;
    let mut repeated_node = 0;
    let mut groups = 0;
    let mut pairs = 0;
    let mut sample_scale = 0;
    // AniMesh+0x13030 initializes the key scale at startup. The clean replay
    // does not sample pose keys or consume this value during refresh.
    initialize_key_scale_13030(&mut sample_scale, 0, 0x027f, &mut X87Stack::EMPTY.clone()).unwrap();
    assert_eq!(sample_scale, 0x3800_0100);
    for &(_, device, index) in &candidates {
        let table = &mission.control_device_tables[index];
        let camera = resolve_camera(
            table,
            &mission.mission_assets.object_component_controls[index],
        )
        .unwrap();
        let points = camera.mesh_points();
        let binding = camera.binding_index;
        let components = camera.component_indices;
        let handle = table.handle;
        let MissionControlDeviceTableStatus::Available(devices) = &table.status else {
            panic!("camera table became unavailable");
        };
        let slot = search_devices(devices, 0, 4);
        assert!(std::ptr::eq(camera.device, &devices[slot as usize]));
        // Distinct native device addresses cannot both identify the same
        // physical slot. Exclude both if the reverse mapping is ambiguous.
        let reverse_count = candidates
            .iter()
            .filter(|(_, _, other_index)| {
                let other = &mission.control_device_tables[*other_index];
                if other.handle != handle {
                    return false;
                }
                let MissionControlDeviceTableStatus::Available(other_devices) = &other.status
                else {
                    return false;
                };
                search_devices(other_devices, 0, 4) == slot
            })
            .count();
        if reverse_count != 1 {
            reverse_ambiguous += 1;
            continue;
        }
        if points[0].node == points[1].node {
            repeated_node += 1;
            continue;
        }
        let selected: Vec<_> = cases.iter().filter(|case| case.device == device).collect();
        assert!(
            selected.len() >= 2,
            "device {device:08x}: need repeated publications"
        );
        assert!(selected.iter().all(|case| case.points == points));
        eprintln!(
            "owner {:?}, slot {slot}, device {device:08x}, nodes {}/{}, {} pairs",
            table.original_id,
            points[0].node,
            points[1].node,
            selected.len()
        );
        let owner = mission
            .control_meshes
            .get_mut(&handle)
            .unwrap()
            .as_mut()
            .unwrap();
        let view = owner.mesh.pose.view();
        for i in 0..2 {
            let node = &view.matrices[points[i].node as usize];
            assert_eq!(node.component as usize, components[i], "CPT component {i}");
        }
        *view.world_dirty = 0;
        view.interpolation.dirty = 0;
        let mut events = CleanPose;
        let mut access = owner
            .mesh
            .matrix_access(&mission.mission_assets, sample_scale, &mut events)
            .unwrap();
        for case in selected.iter().copied() {
            let r = words(&case.request[..292]);
            for (i, range) in [41..57, 57..73].into_iter().enumerate() {
                access.mesh.matrices[points[i].node as usize]
                    .model
                    .copy_from_slice(&r[range]);
            }
            let before = access.mesh.matrices.to_vec();
            replay(case, &mut access, binding, points);
            assert_eq!(
                access.mesh.matrices, before,
                "case {} clean mesh",
                case.sequence
            );
        }
        groups += 1;
        pairs += selected.len();
    }
    eprintln!(
        "{} native devices, {} unique forward matches, {ambiguous} ambiguous, {unmatched} unmatched, {missing_mesh} without mesh, {reverse_ambiguous} reverse ambiguous, {repeated_node} repeated-node groups; {groups} groups, {pairs} pairs replayed",
        native_devices.len(), candidates.len()
    );
    assert!(groups > 0, "no unique loaded camera groups");
}
