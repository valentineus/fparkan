use super::*;
use crate::MissionControlDeviceTableStatus;
use fparkan_assets::PreparedModel;
use fparkan_msh::animesh_pose::{
    cache::{refresh_node_matrices_8b30, PoseMatrixNode},
    vector::initialize_key_scale_13030,
    NodePosePhase, PoseInterpolation, PoseNodeCache,
};
use fparkan_msh::RuntimeNodeProperties;

fn words(lines: &mut std::str::Lines<'_>, expected: &str) -> Vec<u32> {
    let mut row = lines.next().unwrap().split_ascii_whitespace();
    assert_eq!(row.next(), Some(expected));
    row.map(|value| u32::from_str_radix(value, 16).unwrap())
        .collect()
}

type Fields = (
    PoseMatrixNode,
    RuntimeNodeProperties,
    NodePosePhase,
    PoseNodeCache,
);

struct Snapshot {
    sw: u16,
    mxcsr: u32,
    scale: (u8, [u32; 3]),
    world: [u32; 16],
    dirty: u8,
    interpolation: PoseInterpolation,
    nodes: Vec<Fields>,
    order: Vec<usize>,
}

impl Snapshot {
    fn read(lines: &mut std::str::Lines<'_>, sequence: u32) -> Self {
        let head = words(lines, "SCENE");
        assert_eq!(head.len(), 33);
        assert_eq!((head[0], head[1], head[3]), (sequence, 0x7f, 0xffff));
        let order = words(lines, "ORDER")
            .into_iter()
            .map(|i| i as usize)
            .collect();
        let nodes = (0..33)
            .map(|_| {
                let n = words(lines, "NODE");
                assert_eq!(n.len(), 0x130 / 4);
                let matrix = |start: usize| n[start / 4..start / 4 + 16].try_into().unwrap();
                let [flags, a, b, c] = n[5].to_le_bytes();
                let [valid, hidden, own_phases, world_rotation] = n[0x110 / 4].to_le_bytes();
                (
                    PoseMatrixNode {
                        component: n[0],
                        authored_node: n[2],
                        sampled_phases: [n[71], n[72]],
                        local: matrix(0xa0),
                        model: matrix(0x60),
                        world: matrix(0x20),
                        world_quaternions: [
                            n[56..60].try_into().unwrap(),
                            n[60..64].try_into().unwrap(),
                        ],
                    },
                    RuntimeNodeProperties {
                        parent: n[6],
                        flags_upper: [a, b, c],
                        hidden,
                        own_phases,
                        world_rotation,
                        state: fparkan_msh::MeshNodeState {
                            visible_stage: n[0x1c / 4],
                            type1_value_bits: n[0x124 / 4],
                        },
                    },
                    NodePosePhase {
                        phase_words: [[n[64], n[65]], [n[66], n[67]]],
                        alpha: n[69],
                        weight: n[70],
                        metric_128: n[74],
                    },
                    PoseNodeCache { flags, valid },
                )
            })
            .collect();
        Self {
            sw: head[2] as u16,
            mxcsr: head[4],
            scale: (head[5] as u8, head[6..9].try_into().unwrap()),
            world: head[9..25].try_into().unwrap(),
            dirty: (head[31] >> 8) as u8,
            interpolation: PoseInterpolation {
                phase_words: [[head[25], head[26]], [head[27], head[28]]],
                alpha: head[29],
                weight: head[30],
                dirty: head[31] as u8,
            },
            nodes,
            order,
        }
    }

    // Earlier assemblies have already run the owner's motion callbacks.
    // Seed their mutable pose fields from the first recorded 0x8b30 entry.
    fn restore(&self, mesh: &mut OwnedPoseMesh) {
        assert_eq!(mesh.scale_words(), self.scale);
        let view = mesh.view();
        *view.interpolation = self.interpolation;
        *view.world_dirty = self.dirty;
        *view.root_world = self.world;
        for (i, (m, p, phase, cache)) in self.nodes.iter().enumerate() {
            let cold = &view.matrices[i];
            assert_eq!(
                (
                    cold.component,
                    cold.authored_node,
                    view.properties[i].parent
                ),
                (m.component, m.authored_node, p.parent),
                "node {i}"
            );
            assert_eq!(
                view.properties[i].node_flags_54e0(&view.caches[i]),
                p.node_flags_54e0(cache) & 0x01000001
            );
            if i != 32 {
                view.matrices[i] = m.clone();
                view.properties[i] = *p;
                view.phases[i] = *phase;
                view.caches[i] = *cache;
            }
        }
        self.check(mesh);
    }

    fn check(&self, mesh: &mut OwnedPoseMesh) {
        assert_eq!(mesh.scale_words(), self.scale);
        let view = mesh.view();
        assert_eq!(*view.interpolation, self.interpolation);
        assert_eq!(*view.world_dirty, self.dirty);
        assert_eq!(*view.root_world, self.world);
        assert_eq!(view.visible.active(), self.order);
        assert_eq!(view.matrices.len(), self.nodes.len());
        for (i, (matrix, props, phase, cache)) in self.nodes.iter().enumerate() {
            assert_eq!(view.properties[i], *props, "node {i} properties");
            assert_eq!(view.phases[i], *phase, "node {i} phase");
            assert_eq!(view.caches[i], *cache, "node {i} cache");
            assert_eq!(view.matrices[i], *matrix, "node {i} matrix");
        }
    }
}

fn check_owner(
    lines: &mut std::str::Lines<'_>,
    timeline: &OwnerTimeline,
    controls: &[Option<PreparedComponentControl>],
    devices: &[EffectiveControlDevice],
) {
    let bindings = timeline.bindings().unwrap();
    assert_eq!(words(lines, "BINDINGS"), [bindings.len() as u32]);
    for (i, b) in bindings.iter().enumerate() {
        let source = timeline.source(i as u32).unwrap();
        let row = source.resolve(controls).unwrap();
        let [a, bp] = source.points;
        let [p, q, rate, limit] = row.raw_parameters;
        assert_eq!(
            (b.initial, b.rate, b.authored_flags),
            (row.initial_blend.to_bits(), rate, row.flags)
        );
        assert_eq!(
            words(lines, "BIND"),
            [
                b.node,
                a,
                bp,
                b.binding_flags,
                row.node_index as u32,
                row.frame_a.to_bits(),
                row.frame_b.to_bits(),
                b.initial,
                p,
                q,
                b.rate,
                limit,
                b.authored_flags
            ],
            "binding {i}"
        );
    }
    assert_eq!(words(lines, "DEVICES"), [devices.len() as u32]);
    for (i, device) in devices.iter().enumerate() {
        let native = words(lines, "DEVICE");
        let tracks = &device.timeline_tracks;
        assert_eq!(native.len(), 1 + tracks.len() * 5, "device {i}");
        assert_eq!(native[0] as usize, tracks.len());
        for (j, (row, track)) in native[1..].chunks_exact(5).zip(tracks).enumerate() {
            assert_eq!(
                row[..4],
                [track.binding, track.current, track.previous, track.target],
                "device {i} track {j}"
            );
            assert_eq!(row[4] as u8, track.wrap);
        }
    }
}

fn assemble<'a>(
    mission: &'a crate::LoadedMissionState,
    object: usize,
) -> (OwnedPoseMesh, Vec<Option<&'a PreparedModel>>) {
    let draft = &mission.object_drafts[object];
    let tree = crate::unit_component_tree(&draft.unit_components).unwrap();
    let order = crate::active_unit_component_order(&draft.unit_components, &tree);
    let assets = &mission.mission_assets;
    let mut mesh = OwnedPoseMesh::new();
    let mut models: Vec<Option<&PreparedModel>> = vec![None; order.len()];
    let mut ids = vec![None; draft.unit_components.len()];
    let mut starts = vec![None; draft.unit_components.len()];
    for id in [0usize, 7, 10, 12, 14, 16] {
        let index = order[id];
        let visual = assets
            .visual_by_id(assets.object_visuals[object][index])
            .unwrap();
        let model = assets.model_by_id(visual.model_id.unwrap()).unwrap();
        ids[index] = Some(id as u32);
        starts[index] = Some(mesh.view().matrices.len() as u32);
        let (mount, name) = if id == 0 {
            (0, None)
        } else {
            let mount = crate::native_component_mount_node(
                &tree,
                &ids,
                &starts,
                index,
                draft.unit_components[index].parent_or_link,
            )
            .unwrap();
            let node = &mesh.view().matrices[mount as usize];
            let parent = &models[node.component as usize].unwrap().validated;
            (
                mount,
                parent
                    .node_names
                    .as_ref()
                    .and_then(|names| names[node.authored_node as usize].as_deref()),
            )
        };
        mesh.append_pose_0a460(&model.validated, id as u32, mount, name)
            .unwrap();
        models[id] = Some(model);
    }
    (mesh, models)
}

#[test]
#[ignore = "requires AutoDemo mesh setup, pose events and first attachment recordings"]
fn loaded_bindings_and_existing_tracks_match_the_last_component_setup() {
    let replay =
        std::fs::read_to_string(std::env::var_os("FPARKAN_CONTROL_MESH_SETUP_REPLAY").unwrap())
            .unwrap();
    let mut lines = replay.lines();
    let mut engine = crate::control::timeline::owner_mesh::startup::replay::load_first_owner();
    let handle = engine
        .loaded
        .as_ref()
        .unwrap()
        .control_device_tables
        .iter()
        .find(|t| t.original_id == Some(crate::OriginalObjectId(0)))
        .unwrap()
        .handle;
    let owner = crate::control::timeline::owner_mesh::loaded_owner_mesh(&engine, handle)
        .expect("class-4 owner")
        .unwrap();
    assert_eq!(
        owner
            .model_indices()
            .iter()
            .enumerate()
            .filter_map(|(i, id)| id.map(|_| i))
            .collect::<Vec<_>>(),
        [0, 7, 10, 12, 14, 16]
    );
    let mut stale = handle;
    stale.generation = stale.generation.wrapping_add(1);
    assert!(crate::control::timeline::owner_mesh::loaded_owner_mesh(&engine, stale).is_none());
    let mission = engine.loaded.as_mut().unwrap();
    for (key, mesh) in &mission.control_meshes {
        assert!(mesh.is_ok(), "mesh for {key:?}: {:?}", mesh.as_ref().err());
    }
    let object = 0;
    let (mut mesh, models) = assemble(mission, object);
    let input = Snapshot::read(&mut lines, 0);
    input.restore(&mut mesh);
    {
        let sources: Vec<_> = models
            .iter()
            .map(|m| m.and_then(PreparedModel::pose_source))
            .collect();
        let mut scale = 0;
        let mut startup = X87Stack::EMPTY;
        initialize_key_scale_13030(&mut scale, 0, 0x027f, &mut startup).unwrap();
        let mut stack = X87Stack {
            status: input.sw,
            ..X87Stack::EMPTY
        };
        let mut mxcsr = input.mxcsr;
        let mut cell = 0;
        let mut events = Vec::new();
        refresh_node_matrices_8b30(
            &mut mesh.view(),
            &sources,
            scale,
            &mut [0; 33],
            &mut stack,
            &mut cell,
            &mut mxcsr,
            |_, event, indices, _, _, _| {
                events.push((event, indices.to_vec()));
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(events, [(4, vec![31, 32]), (5, vec![31, 32])]);
        // These are later entries, not the immediate 0x8b30 return. Arithmetic
        // status outside the observed boundary is not carried into 0x9950.
        for i in 1..=3 {
            let native = Snapshot::read(&mut lines, i);
            native.check(&mut mesh);
            assert_eq!(mxcsr, native.mxcsr);
        }
    }
    let controls = &mission.mission_assets.object_component_controls[object];
    let table = mission
        .control_device_tables
        .iter_mut()
        .find(|t| t.original_id == Some(crate::OriginalObjectId(object as u32)))
        .unwrap();
    let MissionControlDeviceTableStatus::Available(rows) = &mut table.status else {
        panic!("missing owner devices")
    };
    // 0x903c sees the new bindings before 0x905f appends the last gun and
    // 0x9103 appends its auxiliary turret track. Retain the earlier prefix.
    let first = rows.iter().position(|d| d.component_id == 16).unwrap();
    // A subsequent INTO replaces the current descriptor, not the component
    // that created the physical device or the sources of its CTL records.
    let records = &mission.object_drafts[object].unit_components;
    let order =
        crate::active_unit_component_order(records, &crate::unit_component_tree(records).unwrap());
    let last_component = order[rows[first].component_id as usize] as u32;
    assert_ne!(
        last_component as usize,
        rows[first].descriptor_provenance.unit_component_index
    );
    let devices = &mut rows[..first];
    let timeline = &mut table.timeline;
    for device in devices.iter_mut() {
        if device.factory_tag == 1 {
            let track = device.timeline_tracks.pop().unwrap();
            assert_eq!(
                timeline.source(track.binding).unwrap().component_index,
                last_component
            );
            assert_eq!(
                timeline.bindings().unwrap()[track.binding as usize].binding_flags & 8,
                8
            );
        }
    }
    check_owner(&mut lines, timeline, controls, devices);
    let before = Snapshot::read(&mut lines, 4);
    before.check(&mut mesh);
    let mut stack = X87Stack {
        status: before.sw,
        ..X87Stack::EMPTY
    };
    let count = timeline
        .setup_mesh_9950(devices, controls, mesh.view(), &mut stack)
        .unwrap();
    check_owner(&mut lines, timeline, controls, devices);
    let after = Snapshot::read(&mut lines, 5);
    after.check(&mut mesh);
    let loaded = &mut mission
        .control_meshes
        .get_mut(&handle)
        .unwrap()
        .as_mut()
        .unwrap()
        .mesh
        .pose;
    after.check(loaded);
    let live = loaded.view();
    assert_eq!(live.matrices.len(), after.nodes.len());
    for (i, (expected, property, phase, cache)) in after.nodes.iter().enumerate() {
        let node = &live.matrices[i];
        assert_eq!(
            (
                node.component,
                node.authored_node,
                live.properties[i].parent
            ),
            (expected.component, expected.authored_node, property.parent),
            "node {i} identity"
        );
        assert_eq!(
            live.properties[i], *property,
            "node {i} properties after load"
        );
        assert_eq!(live.phases[i], *phase, "node {i} phase after load");
        assert_eq!(
            live.caches[i].flags, cache.flags,
            "node {i} flags after load"
        );
    }
    assert_eq!(live.visible.active(), after.order);
    assert_eq!(words(&mut lines, "SETUP_EAX"), [count]);
    assert_eq!((stack.status, stack.tags), (after.sw, 0xffff));
    assert_eq!(before.mxcsr, after.mxcsr);
    assert!(lines.next().is_none());
}
