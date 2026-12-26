use super::*;
use crate::{
    control::timeline::owner_mesh::{bounds::initial_bounds, loaded_owner_mesh},
    create, load_mission_with_init_stubs, EngineServices, MissionMode, MissionRequest,
    MissionStartupInput, OriginalObjectId,
};
use fparkan_msh::{
    animesh_pose::{
        assembly::OwnedPoseMesh, cache::PoseMatrixMesh, vector::initialize_key_scale_13030,
    },
    animesh_scene::bounds::MeshBounds,
};
use fparkan_vfs::DirectoryVfs;
use fparkan_x87::control::pose::supports::{update_supports_with_trace_19df0, SupportScratch};
use std::{str::Lines, sync::Arc};

fn words(lines: &mut Lines<'_>, name: &str) -> Vec<u32> {
    let mut words = lines.next().unwrap().split_ascii_whitespace();
    assert_eq!(words.next(), Some(name));
    words
        .map(|word| u32::from_str_radix(word, 16).unwrap())
        .collect()
}

#[derive(Default)]
struct PoseNotifications {
    pending: Option<Vec<u32>>,
}

impl PoseEvents for PoseNotifications {
    fn notify(
        &mut self,
        _mesh: &mut PoseMatrixMesh<'_>,
        _bounds: &mut MeshBounds,
        kind: u32,
        changed: &[u32],
        _arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        // This capture observes the support calculation after refresh. It
        // does not include the external listeners' inputs or return values.
        match kind {
            4 => assert!(self.pending.replace(changed.to_vec()).is_none()),
            5 => assert_eq!(self.pending.take().as_deref(), Some(changed)),
            value => panic!("unexpected pose notification {value}"),
        }
        Ok(())
    }
}

fn mesh_words(mesh: &PoseMatrixMesh<'_>) -> [u32; 7] {
    let [[a, b], [c, d]] = mesh.interpolation.phase_words;
    [
        a,
        b,
        c,
        d,
        mesh.interpolation.alpha,
        mesh.interpolation.weight,
        u32::from(mesh.interpolation.dirty) | u32::from(*mesh.world_dirty) << 8,
    ]
}

#[test]
#[ignore = "requires GOG AutoDemo and the local control_pose_support_live.py output"]
fn captured_first_attachment_updates_support_nodes_before_exto() {
    let path = std::env::var_os("FPARKAN_CONTROL_POSE_SUPPORT_REPLAY").unwrap();
    let replay = std::fs::read_to_string(path).unwrap();
    let mut lines = replay.lines();
    let fp = words(&mut lines, "FP");
    let samples = words(&mut lines, "MESH");
    let scale = words(&mut lines, "SCALE").try_into().unwrap();
    let key = words(&mut lines, "KEY");

    let root = std::env::var_os("FPARKAN_GOG_ROOT").expect("GOG root");
    let mut engine = create(EngineServices::new(Arc::new(DirectoryVfs::new(root)))).unwrap();
    load_mission_with_init_stubs(
        &mut engine,
        MissionRequest {
            key: "MISSIONS/Autodemo.00/data.tma".into(),
            mode: MissionMode::AutoDemo,
        },
        MissionStartupInput {
            queue_time_ms: 0,
            research_creation_gate: false,
        },
    )
    .unwrap();
    let mission = engine.loaded.as_ref().unwrap();
    let owner_table = mission
        .control_device_tables
        .iter()
        .find(|table| table.original_id == Some(OriginalObjectId(0)))
        .unwrap();
    let owner = loaded_owner_mesh(&engine, owner_table.handle)
        .unwrap()
        .unwrap();
    let assets = &mission.mission_assets;
    let controls = &assets.object_component_controls[0];
    let model = owner.model(assets, 0).unwrap();
    let mut mesh = OwnedPoseMesh::new();
    mesh.append_pose_0a460(&model.validated, 0, 0, None)
        .unwrap();
    assert_eq!(mesh.view().matrices.len(), 16);
    let mut state = SupportState {
        default_key: key[..5].try_into().unwrap(),
        contact_count: 0,
        group_count: 0,
        physical_group_count: 0,
        groups: Vec::new(),
        fallback: SupportGroup::fallback_01220(),
        references: Vec::new(),
        reference_count: 0,
        reference_capacity: 0,
        scale,
    };
    load_support_groups_8b10(&mut state, &controls[0].as_ref().unwrap().support);
    assert_eq!((state.group_count, state.contact_count), (53, 2));
    let group_results: Vec<_> = state
        .groups
        .iter()
        .enumerate()
        .map(|(i, group)| {
            let row = words(&mut lines, "STATE");
            assert_eq!(row.len(), 33);
            assert_eq!(row[0], i as u32);
            assert_eq!(group.endpoints().concat(), row[1..5]);
            assert_eq!(group.result().as_slice(), &row[5..19]);
            <[u32; 14]>::try_from(&row[19..]).unwrap()
        })
        .collect();
    let expected_points: Vec<_> = (0..106).map(|_| words(&mut lines, "POINT")).collect();
    assert!(lines.next().is_none());
    let first_ref = &expected_points[0][8..31];
    let scratch = SupportScratch {
        retained: first_ref[10..16].try_into().unwrap(),
        tail: first_ref[21],
    };

    let mut bounds = initial_bounds(model).unwrap();
    let mut changed = [0; 16];
    let mut notifications = PoseNotifications::default();
    let mut startup = X87Stack::EMPTY;
    let mut sample_scale = 0;
    initialize_key_scale_13030(&mut sample_scale, 0, 0x027f, &mut startup).unwrap();
    let mut matrix = MatrixAccess {
        mesh: mesh.view(),
        assets,
        models: &owner.model_indices()[..1],
        changed: &mut changed,
        bounds: &mut bounds,
        events: &mut notifications,
        sample_scale,
    };
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = fp[3];
    // The normalization cell was omitted from the capture, and the root
    // model-space matrices are rebuilt from the authored key streams.
    let mut cell = 0;
    let mut table = matrix.table();
    matrix
        .refresh(
            &mut table,
            &mut SceneArithmetic {
                stack: &mut stack,
                mxcsr: &mut mxcsr,
                cell: &mut cell,
            },
        )
        .unwrap();
    stack.status = fp[1] as u16;
    assert_eq!(fp[0], 0x007f);
    assert_eq!(stack.tags, fp[2] as u16);
    mxcsr = fp[3];
    for node in [5, 12] {
        assert_eq!(matrix.mesh.caches[node].flags, 0);
        assert_eq!(matrix.mesh.caches[node].valid, 1);
    }
    let actual_in = mesh_words(&matrix.mesh);
    assert_eq!(actual_in[..6], samples[..6]);
    assert_eq!(actual_in[6], samples[6] & 0xffff);
    let mut allocations = |capacity| Ok(Some(vec![SupportReference::default(); capacity as usize]));
    let mut host = PoseSupport {
        matrix: &mut matrix,
        timeline: &owner_table.timeline,
        controls,
        allocate_references: &mut allocations,
    };
    let mut checkpoints = 0;
    update_supports_with_trace_19df0(
        &mut state,
        &scratch,
        &mut stack,
        &mut mxcsr,
        &mut cell,
        &mut host,
        |actual| {
            let row = &expected_points[checkpoints];
            assert_eq!(
                [
                    actual.group,
                    actual.contact,
                    actual.pivot_z,
                    u32::from(actual.stack.status)
                ],
                row[..4],
                "contact {checkpoints} header"
            );
            assert_eq!(
                actual.member.words,
                row[4..8],
                "contact {checkpoints} source"
            );
            assert_eq!(
                actual.reference.words,
                row[8..31],
                "contact {checkpoints} reference"
            );
            assert_eq!(
                actual.direction,
                row[31..34],
                "contact {checkpoints} direction"
            );
            assert_eq!(
                actual.position,
                row[34..37],
                "contact {checkpoints} position"
            );
            assert!(matches!(row.len(), 37 | 42));
            checkpoints += 1;
        },
    )
    .unwrap();
    assert_eq!(checkpoints, 106);
    assert_eq!(state.default_key, key[5..]);
    assert_eq!(state.reference_count, 2);
    for (group, expected) in state.groups.iter().zip(group_results) {
        assert_eq!(*group.result(), expected);
    }
    for row in &expected_points {
        let member = state.groups[row[0] as usize].members[row[1] as usize];
        assert_eq!(member.words[1] & 2 != 0, row.len() == 42);
    }
    for node in [5, 12] {
        assert_eq!(matrix.mesh.caches[node].flags, 0x10);
        assert_eq!(matrix.mesh.properties[node].world_rotation, 1);
    }
    let actual_out = mesh_words(&matrix.mesh);
    assert_eq!(actual_out[..6], samples[8..14]);
    assert_eq!(actual_out[6], samples[14] & 0xffff);
    assert_eq!(
        [
            0x007f,
            u32::from(stack.status),
            u32::from(stack.tags),
            mxcsr
        ],
        fp[4..]
    );
    assert!(notifications.pending.is_none());
}
