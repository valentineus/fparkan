use super::*;
use fparkan_msh::animesh_pose::assembly::OwnedPoseMesh;
use fparkan_x87::X87Stack;

struct Scene {
    tables: [[Option<u32>; 3]; 2],
    current: Option<usize>,
    count: u32,
    latches: usize,
    joints: Vec<u32>,
    notifications: Vec<(u32, u32, u32)>,
    mutations: u32,
    joint_words: [u32; 6],
    trace: Vec<[u32; 4]>,
    clear_on_joint: bool,
    state: SceneStateWord,
    bounds_events: usize,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            tables: [
                [Some(11), Some(12), Some(13)],
                [Some(31), Some(12), Some(13)],
            ],
            current: Some(0),
            count: 3,
            latches: 0,
            joints: Vec::new(),
            notifications: Vec::new(),
            mutations: 0,
            joint_words: [7, 8, 7, 9, 7, 7],
            trace: Vec::new(),
            clear_on_joint: false,
            state: SceneStateWord::default(),
            bounds_events: 0,
        }
    }
}

impl SceneEventSlots for Scene {
    type Backing = usize;

    fn latch_children_17760(
        &mut self,
        _mesh: &mut PoseMatrixMesh<'_>,
        _bounds: &mut MeshBounds,
        _arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(Option<usize>, u32), MshError> {
        self.latches += 1;
        Ok((self.current, self.count))
    }

    fn child_at(&self, backing: usize, index: u32) -> Option<u32> {
        self.tables
            .get(backing)?
            .get(index as usize)
            .map(|child| child.unwrap_or(0))
    }

    fn child_joint(
        &mut self,
        child: u32,
        _mesh: &mut PoseMatrixMesh<'_>,
        _bounds: &mut MeshBounds,
        _arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        self.joints.push(child);
        let index = [11, 12, 13, 21, 22, 31]
            .iter()
            .position(|&id| id == child)
            .expect("unknown child");
        let joint = self.joint_words[index];
        self.trace.push([1, child, joint, 0]);
        if child == 11 && (self.mutations & 1 != 0 || self.clear_on_joint) {
            self.current = Some(1);
            self.count = 1;
            self.tables[0][0] = if self.clear_on_joint { None } else { Some(21) };
        }
        Ok(joint)
    }

    fn notify_child(
        &mut self,
        receiver: u32,
        source: u32,
        kind: u32,
        _mesh: &mut PoseMatrixMesh<'_>,
        _bounds: &mut MeshBounds,
        _arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        self.notifications.push((receiver, source, kind));
        self.trace.push([2, receiver, source, kind]);
        if self.mutations & 2 != 0 && receiver == 21 {
            self.tables[0][1] = Some(22);
        }
        if self.mutations & 4 != 0 && receiver == 11 {
            self.current = Some(1);
            self.count = 1;
            self.tables[0][1] = Some(22);
        }
        Ok(())
    }

    fn bounds_event(
        &mut self,
        event: BoundsEvent<'_>,
        _mesh: &mut PoseMatrixMesh<'_>,
        _bounds: &mut MeshBounds,
        _arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<Option<u32>, MshError> {
        self.bounds_events += 1;
        match event {
            BoundsEvent::SceneState => self.state.get_17d60().map(Some),
            BoundsEvent::QueryIid17 => Ok(Some(9)),
            BoundsEvent::SupportSphere {
                provider,
                mode,
                output,
            } => {
                assert_eq!((provider, mode), (9, 0));
                *output = [1, 2, 3, 4];
                Ok(None)
            }
            BoundsEvent::SceneMatrix { selector, output } => {
                assert_eq!(selector, 2);
                *output = Some([0x7fc1_2345; 16]);
                Ok(None)
            }
        }
    }
}

fn bounds() -> MeshBounds {
    MeshBounds {
        corners: [[0; 3]; 8],
        filtered_corners: [[0; 3]; 8],
        sphere: [0; 4],
        filtered_sphere: [0; 4],
        extents: [0; 7],
        dirty: 0,
    }
}

fn notify(scene: &mut Scene, selection: PoseChildSelection<'_>) -> Result<(), MshError> {
    notify_kind(scene, selection, 0x15)
}

fn notify_kind(
    scene: &mut Scene,
    selection: PoseChildSelection<'_>,
    kind: u32,
) -> Result<(), MshError> {
    let mut pose = OwnedPoseMesh::new();
    let mut bounds = bounds();
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    notify_pose_children_ae10(
        scene,
        selection,
        kind,
        &mut pose.view(),
        &mut bounds,
        &mut SceneArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            cell: &mut cell,
        },
    )
}

#[test]
fn changed_empty_still_queries_each_joint_and_all_skips_queries() {
    let mut scene = Scene::default();
    notify(&mut scene, PoseChildSelection::Changed(&[])).unwrap();
    assert_eq!(scene.joints, [11, 12, 13]);
    assert!(scene.notifications.is_empty());
    assert_eq!(scene.latches, 1);
    scene.joints.clear();
    notify(&mut scene, PoseChildSelection::All).unwrap();
    assert!(scene.joints.is_empty());
    assert_eq!(
        scene.notifications,
        [(11, 11, 0x15), (12, 12, 0x15), (13, 13, 0x15)]
    );
    assert_eq!(scene.latches, 2);
}

#[test]
fn changed_and_joint_reread_the_latched_backing_after_callbacks() {
    for selection in [
        PoseChildSelection::Changed(&[7]),
        PoseChildSelection::Joint(7),
    ] {
        let mut scene = Scene {
            mutations: 3,
            ..Scene::default()
        };
        notify(&mut scene, selection).unwrap();
        assert_eq!(scene.latches, 1);
        assert_eq!(scene.joints, [11, 22, 13]);
        assert_eq!(
            scene.notifications,
            [(21, 21, 0x15), (22, 22, 0x15), (13, 13, 0x15)]
        );
    }
}

#[test]
fn null_backing_and_reread_fail_only_when_accessed() {
    for (selection, rva) in [
        (PoseChildSelection::Changed(&[]), "0xae3b"),
        (PoseChildSelection::Joint(7), "0xaec0"),
        (PoseChildSelection::All, "0xae9b"),
    ] {
        let mut scene = Scene {
            current: None,
            count: 0,
            ..Scene::default()
        };
        notify(&mut scene, selection).unwrap();
        scene.count = 1;
        let error = notify(&mut scene, selection).unwrap_err();
        assert!(error.to_string().contains(rva), "{error}");
    }
    let mut scene = Scene {
        clear_on_joint: true,
        ..Scene::default()
    };
    let error = notify(&mut scene, PoseChildSelection::Changed(&[7])).unwrap_err();
    assert!(error.to_string().contains("0xae70"), "{error}");
    assert_eq!(scene.joints, [11]);
    assert!(scene.notifications.is_empty());
}

#[test]
fn state_word_and_bounds_events_share_the_same_scene() {
    let mut scene = Scene::default();
    assert!(scene
        .state
        .get_17d60()
        .unwrap_err()
        .to_string()
        .contains("0x17d60"));
    for word in [0x8000_0000, 0x7fc1_2345, 0x7f81_2345, 0xffff_ffff] {
        scene.state.set_17d70(word);
        assert_eq!(scene.state.get_17d60().unwrap(), word);
    }
    let mut pose = OwnedPoseMesh::new();
    let mut mesh = pose.view();
    let mut bounds = bounds();
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    let mut arithmetic = SceneArithmetic {
        stack: &mut stack,
        mxcsr: &mut mxcsr,
        cell: &mut cell,
    };
    let mut events = OwnerMeshEvents { scene: &mut scene };
    events
        .notify(&mut mesh, &mut bounds, 4, &[8], &mut arithmetic)
        .unwrap();
    assert_eq!(
        events
            .bounds_event(
                BoundsEvent::SceneState,
                &mut mesh,
                &mut bounds,
                &mut arithmetic
            )
            .unwrap(),
        Some(0xffff_ffff)
    );
    assert_eq!(
        events
            .bounds_event(
                BoundsEvent::QueryIid17,
                &mut mesh,
                &mut bounds,
                &mut arithmetic
            )
            .unwrap(),
        Some(9)
    );
    let mut sphere = [0; 4];
    events
        .bounds_event(
            BoundsEvent::SupportSphere {
                provider: 9,
                mode: 0,
                output: &mut sphere,
            },
            &mut mesh,
            &mut bounds,
            &mut arithmetic,
        )
        .unwrap();
    assert_eq!(sphere, [1, 2, 3, 4]);
    let mut matrix = None;
    events
        .bounds_event(
            BoundsEvent::SceneMatrix {
                selector: 2,
                output: &mut matrix,
            },
            &mut mesh,
            &mut bounds,
            &mut arithmetic,
        )
        .unwrap();
    assert_eq!(matrix, Some([0x7fc1_2345; 16]));
    assert_eq!(scene.joints, [11, 12, 13]);
    assert_eq!(scene.notifications, [(12, 12, 4)]);
    assert_eq!(scene.bounds_events, 4);
}

// The native packet contains 16 request words and 36 reply words. The reply
// records six interleaved calls, both backing arrays, and the scene state.
const REQUEST: usize = 16;
const RESPONSE: usize = 36;

fn packet(q: [u32; REQUEST]) -> Vec<u8> {
    let mut packet: Vec<_> = q.into_iter().flat_map(u32::to_le_bytes).collect();
    packet.resize((REQUEST + RESPONSE) * 4, 0);
    packet
}

fn run_packet(packet: &mut [u8]) -> u32 {
    let q: [u32; REQUEST] =
        std::array::from_fn(|i| u32::from_le_bytes(packet[i * 4..i * 4 + 4].try_into().unwrap()));
    assert!(q[0] <= 2 && q[1] <= 3 && q[4] <= 7 && q[5] <= 3);
    assert!(q[0] != 1 || q[2] != u32::MAX);
    let mut scene = Scene {
        count: q[1],
        mutations: q[4],
        joint_words: q[9..15].try_into().unwrap(),
        ..Scene::default()
    };
    scene.state.set_17d70(0xa5a5_a5a5);
    let initial = scene.state.get_17d60().unwrap();
    scene.state.set_17d70(q[15]);
    let selection = match q[0] {
        0 => PoseChildSelection::Changed(&q[6..6 + q[5] as usize]),
        1 => PoseChildSelection::Joint(q[2]),
        _ => PoseChildSelection::All,
    };
    notify_kind(&mut scene, selection, q[3]).unwrap();
    let mut out = [0; RESPONSE];
    assert!(scene.trace.len() <= 6);
    out[0] = scene.trace.len() as u32;
    for (i, call) in scene.trace.iter().enumerate() {
        out[1 + i * 4..5 + i * 4].copy_from_slice(call);
    }
    out[25] = scene.current.unwrap() as u32;
    out[26] = scene.count;
    for (i, child) in scene.tables.iter().flatten().enumerate() {
        out[27 + i] = child.unwrap();
    }
    out[33] = scene.state.get_17d60().unwrap();
    out[34] = initial;
    out[35] = scene.latches as u32;
    for (bytes, word) in packet[REQUEST * 4..].chunks_exact_mut(4).zip(out) {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    0
}

fn vectors() -> Vec<[u32; REQUEST]> {
    let mut q = [0; REQUEST];
    q[0] = 0;
    q[1] = 3;
    q[2] = u32::MAX;
    q[3] = 0x15;
    q[9..15].copy_from_slice(&[7, 8, 7, 9, 7, 7]);
    let mut cases = vec![q; 4];
    cases[1][0] = 2;
    cases[2][4] = 3;
    cases[2][5] = 1;
    cases[2][6] = 7;
    cases[3] = cases[2];
    cases[3][0] = 1;
    cases[3][2] = 7;
    cases
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = std::process::Command::new(
        std::env::var_os("FPARKAN_ANIMESH_SCENE_EVENTS_ORACLE")
            .expect("set FPARKAN_ANIMESH_SCENE_EVENTS_ORACLE to the x86 oracle"),
    );
    command
        .arg(std::path::Path::new(&root).join("AniMesh.dll"))
        .arg("--stdio");
    crate::oracle::standalone_results(command, REQUEST * 4, RESPONSE * 4, inputs)
}

#[test]
#[ignore = "requires the x86 GOG animesh_scene_events oracle"]
fn native_vectors() {
    let inputs: Vec<_> = vectors().into_iter().map(packet).collect();
    for (case, (input, (expected_ret, expected))) in
        inputs.iter().zip(original(&inputs)).enumerate()
    {
        let mut actual = input.clone();
        assert_eq!(run_packet(&mut actual), expected_ret);
        let first = actual.iter().zip(&expected).position(|(a, b)| a != b);
        assert_eq!(first, None, "case {case}, first differing byte {first:?}");
    }
}

fn cases_strategy() -> impl proptest::strategy::Strategy<Value = [u32; REQUEST]> {
    use proptest::prelude::*;
    let word = prop_oneof![
        5 => any::<u32>(),
        1 => proptest::sample::select(vec![0, 1, 7, 8, 0x8000_0000, 0x7fc1_2345, u32::MAX]),
    ];
    (
        0u32..3,
        0u32..4,
        0u32..8,
        0u32..4,
        0u32..8,
        word.clone(),
        word.clone(),
        prop::array::uniform3(word.clone()),
        prop::array::uniform6(word.clone()),
        word,
    )
        .prop_map(
            |(mode, count, mutations, len, links, kind, target, mut changed, joints, state)| {
                // Link some selectors to actual child joints to exercise both outcomes.
                let mut target = if links & 1 != 0 { joints[0] } else { target };
                if mode == 1 && target == u32::MAX {
                    target = u32::MAX - 1;
                }
                if links & 2 != 0 {
                    changed[0] = joints[0];
                }
                if links & 4 != 0 {
                    changed[1] = joints[1];
                    changed[2] = joints[2];
                }
                let mut q = [0; REQUEST];
                q[..6].copy_from_slice(&[mode, count, target, kind, mutations, len]);
                q[6..9].copy_from_slice(&changed);
                q[9..15].copy_from_slice(&joints);
                q[15] = state;
                q
            },
        )
}

#[test]
#[ignore = "requires the x86 GOG animesh_scene_events oracle"]
fn native_properties() {
    crate::property::compare(
        "AniMesh.dll RVA 0xae10 / 0x17760 / 0x17d60 / 0x17d70",
        crate::property::seed(0xae10),
        256,
        cases_strategy(),
        packet,
        original,
        run_packet,
    );
}
