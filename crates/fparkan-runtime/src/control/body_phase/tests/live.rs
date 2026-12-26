use super::*;
use crate::landscape_event::tests::live::{load_pairs, GridFixture, GridPair};
use fparkan_msh::animesh_scene::{scene_notify_1ba0, SceneNotifications, SceneSubscriberSlot};
use fparkan_x87::control::pose::transition::{update_owner_phase_59a0, PosePhaseHost};

fn bytes(text: &str) -> Vec<u8> {
    assert_eq!(text.len() % 2, 0);
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn words(text: &str) -> Vec<u32> {
    let data = bytes(text);
    assert_eq!(data.len() % 4, 0);
    data.chunks_exact(4)
        .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
        .collect()
}

fn array<const N: usize>(text: &str) -> [u32; N] {
    words(text).try_into().unwrap()
}

fn optional(text: &str) -> Option<Vec<u32>> {
    (text != "-").then(|| words(text))
}

struct Model {
    author: u32,
    frames: u32,
    row: Vec<u8>,
    map: Vec<u8>,
    keys: Vec<u8>,
}

impl Model {
    fn parse(line: &str) -> Self {
        let fields: Vec<_> = line.split('\t').collect();
        assert_eq!(fields.len(), 6);
        assert_eq!(fields[0], "model");
        Self {
            author: u32::from_str_radix(fields[1], 16).unwrap(),
            frames: u32::from_str_radix(fields[2], 16).unwrap(),
            row: bytes(fields[3]),
            map: bytes(fields[4]),
            keys: bytes(fields[5]),
        }
    }

    fn prepared(&self) -> PreparedModel {
        assert_eq!(self.row.len(), 8);
        let mut nodes = vec![0; (self.author as usize + 1) * 38];
        let start = self.author as usize * 38;
        nodes[start..start + 8].copy_from_slice(&self.row);
        let map_start = u16::from_le_bytes(self.row[4..6].try_into().unwrap());
        let mut map = Vec::new();
        if map_start != u16::MAX {
            map.resize(usize::from(map_start) * 2, 0);
            map.extend_from_slice(&self.map);
        } else {
            assert!(self.map.is_empty());
        }
        prepared_model_from_streams(&nodes, &self.keys, &map, self.frames)
    }
}

struct Case {
    seq: u32,
    id: [u32; 5],
    phase: [u32; 80],
    mesh: [u32; 11],
    mesh_pivot: [u32; 7],
    nodes_before: [u32; 33],
    nodes_pivot: [u32; 33],
    nodes_after: [u32; 33],
    pivot: [u32; 6],
    state_in: [u32; 5],
    pivot_in: [u32; 5],
    pivot_out: [u32; 5],
    set_in: [u32; 5],
    set_out: [u32; 5],
    phase_out: [u32; 5],
    request: [u32; 16],
    scene_in: Vec<u32>,
    scene_out: Vec<u32>,
    device_in: [u32; 9],
    device_mid: [u32; 9],
    device_out: [u32; 9],
    query: Option<Vec<u32>>,
    copy: Option<Vec<u32>>,
}

impl Case {
    fn parse(line: &str) -> Self {
        let f: Vec<_> = line.split('\t').collect();
        assert_eq!(f.len(), 24);
        assert_eq!(f[0], "case");
        Self {
            seq: f[1].parse().unwrap(),
            id: array(f[2]),
            phase: array(f[3]),
            mesh: array(f[4]),
            mesh_pivot: array(f[5]),
            nodes_before: array(f[6]),
            nodes_pivot: array(f[7]),
            nodes_after: array(f[8]),
            pivot: array(f[9]),
            state_in: array(f[10]),
            pivot_in: array(f[11]),
            pivot_out: array(f[12]),
            set_in: array(f[13]),
            set_out: array(f[14]),
            phase_out: array(f[15]),
            request: array(f[16]),
            scene_in: words(f[17]),
            scene_out: words(f[18]),
            device_in: array(f[19]),
            device_mid: array(f[20]),
            device_out: array(f[21]),
            query: optional(f[22]),
            copy: optional(f[23]),
        }
    }

    fn owner(&self) -> OwnerPhaseState {
        let p = &self.phase;
        OwnerPhaseState {
            mesh_attached: self.id[2] != 0,
            start: p[0],
            duration: p[2],
            old_weight: p[3],
            new_weight: p[4],
            phase_base: p[6],
            phase_scale: p[7],
            phase_enabled: self.device_in[2] as u8,
            phase_blocked: self.device_in[3] as u8,
            last_offset: p[14..17].try_into().unwrap(),
            cached_delta: p[17..20].try_into().unwrap(),
            pose: fparkan_x87::control::pose::interpolation::PoseInterpolationState {
                flags: p[5],
                old_pivot: p[8..11].try_into().unwrap(),
                new_pivot: p[11..14].try_into().unwrap(),
                relative: p[20..24].try_into().unwrap(),
                previous: p[24..28].try_into().unwrap(),
                current: p[28..32].try_into().unwrap(),
                prior: p[32..48].try_into().unwrap(),
                base: p[48..64].try_into().unwrap(),
                published: p[64..80].try_into().unwrap(),
            },
        }
    }
}

fn check_fp(seq: u32, stage: &str, expected: &[u32], stack: &X87Stack, mxcsr: u32, cell: u32) {
    assert_eq!(expected.len(), 5);
    assert_eq!(expected[0], 0x007f, "case {seq} {stage} control word");
    assert_eq!(expected[2], 0xffff, "case {seq} {stage} captured tags");
    assert_eq!(
        [u32::from(stack.status), u32::from(stack.tags), mxcsr, cell],
        expected[1..],
        "case {seq} {stage} arithmetic"
    );
}

fn node_words(mesh: &mut OwnedPoseMesh) -> Vec<u32> {
    mesh.view()
        .caches
        .iter()
        .map(|node| u32::from(node.flags) | (u32::from(node.valid) << 8))
        .collect()
}

fn pose_words(mesh: &mut OwnedPoseMesh) -> [u32; 7] {
    let p = *mesh.view().interpolation;
    [
        p.phase_words[0][0],
        p.phase_words[0][1],
        p.phase_words[1][0],
        p.phase_words[1][1],
        p.alpha,
        p.weight,
        u32::from(p.dirty),
    ]
}

fn scene_from(words: &[u32]) -> SceneTransform {
    let ready = words[9].to_le_bytes();
    SceneTransform {
        parent: (words[0] != 0).then_some(words[0]),
        joint: words[1] as i32,
        provider: (words[2] != 0).then_some(words[2]),
        local_ready: ready[0],
        relative_ready: ready[1],
        world_ready: ready[2],
        local: words[10..26].try_into().unwrap(),
        relative: words[26..42].try_into().unwrap(),
        world: words[42..58].try_into().unwrap(),
    }
}

fn check_scene(seq: u32, scene: &SceneTransform, mesh: &mut OwnedPoseMesh, expected: &[u32]) {
    assert_eq!(scene, &scene_from(expected), "case {seq} scene");
    let view = mesh.view();
    assert_eq!(*view.root_world, expected[58..74], "case {seq} root world");
    assert_eq!(
        u32::from(*view.world_dirty),
        (expected[74] >> 8) & 0xff,
        "case {seq} world dirty"
    );
    assert_eq!(
        u32::from(view.interpolation.dirty),
        expected[74] & 0xff,
        "case {seq} pose dirty"
    );
}

struct LiveHost<'a> {
    case: &'a Case,
    mesh: OwnedPoseMesh,
    model: PreparedModel,
    scene: SceneTransform,
    rate: u32,
    phase: u32,
    queries: u32,
    copies: u32,
    devices: u32,
    grid: GridFixture,
}

impl<'a> LiveHost<'a> {
    fn new(case: &'a Case, model: &Model, grid_pair: &GridPair) -> Self {
        let model_asset = model.prepared();
        let mut allocation = model_asset.validated.clone();
        allocation.node_count = 33;
        allocation.nodes_raw = vec![0; 33 * 38];
        allocation.node_names = None;
        let mut mesh = OwnedPoseMesh::new();
        mesh.append_pose_0a460(&allocation, 0, 0, None).unwrap();
        let (enabled, scale) = mesh.scale_parts_mut();
        *enabled = case.mesh[0] as u8;
        *scale = case.mesh[1..4].try_into().unwrap();
        let view = mesh.view();
        view.matrices[0].authored_node = model.author;
        view.interpolation.phase_words = [
            case.mesh[4..6].try_into().unwrap(),
            case.mesh[6..8].try_into().unwrap(),
        ];
        view.interpolation.alpha = case.mesh[8];
        view.interpolation.weight = case.mesh[9];
        view.interpolation.dirty = case.mesh[10] as u8;
        for (cache, &word) in view.caches.iter_mut().zip(&case.nodes_before) {
            cache.flags = word as u8;
            cache.valid = (word >> 8) as u8;
        }
        *view.root_world = case.scene_in[58..74].try_into().unwrap();
        *view.world_dirty = (case.scene_in[74] >> 8) as u8;
        Self {
            case,
            mesh,
            model: model_asset,
            scene: scene_from(&case.scene_in),
            rate: case.device_in[7],
            phase: case.device_in[8],
            queries: 0,
            copies: 0,
            devices: 0,
            grid: GridFixture::new(
                grid_pair,
                NonZeroU32::new(case.scene_in[0]).unwrap(),
                NonZeroU32::new(case.scene_in[3]).unwrap(),
                NonZeroU32::new(case.id[2] + 4).unwrap(),
            ),
        }
    }

    fn device_words(&self) -> [u32; 9] {
        let mut words = self.case.device_in;
        words[7] = self.rate;
        words[8] = self.phase;
        words
    }
}

struct LiveCalls<'a> {
    case: &'a Case,
    mesh: &'a mut OwnedPoseMesh,
    matrix: &'a [u32; 16],
    queries: &'a mut u32,
    copies: &'a mut u32,
    grid: &'a mut GridFixture,
}

struct Broker<'a, 'b, 'c> {
    calls: &'a mut LiveCalls<'b>,
    scene: &'a mut SceneTransform,
    arithmetic: &'a mut SceneArithmetic<'c>,
}

impl SceneNotifications for Broker<'_, '_, '_> {
    fn invalidate(&mut self, _: u32) -> Result<(), MshError> {
        panic!("unexpected scene invalidation")
    }

    fn subscriber(&self, scene: u32, slot: SceneSubscriberSlot) -> Option<u32> {
        assert_eq!(scene, self.calls.case.scene_in[3]);
        let index = match slot {
            SceneSubscriberSlot::First => 6,
            SceneSubscriberSlot::Second => 7,
            SceneSubscriberSlot::Third => 8,
        };
        Some(self.calls.case.scene_in[index])
    }

    fn notify(
        &mut self,
        subscriber: u32,
        code: u32,
        packet: &mut [u32; 2],
    ) -> Result<(), MshError> {
        let case = self.calls.case;
        if subscriber != case.scene_in[6] {
            return Ok(());
        }
        assert_eq!(subscriber, case.id[2] + 4);
        assert_eq!(code, 0x15);
        let [kind, source] = *packet;
        let view = self.calls.mesh.view();
        let scene = &mut *self.scene;
        let arithmetic = &mut *self.arithmetic;
        mesh_scene_changed_72bd(
            kind,
            Some(case.scene_in[3]),
            &mut *view.root_world,
            &mut *view.world_dirty,
            |id, selector| {
                assert_eq!(id, case.scene_in[3]);
                let mut output = None;
                scene_matrix_2470(
                    scene,
                    selector,
                    &mut output,
                    arithmetic.mxcsr,
                    arithmetic.stack,
                    |_, _, _, _, _| panic!("uncaptured query in mesh world copy"),
                )?;
                Ok(*scene.matrix(output.unwrap()))
            },
        )?;
        if kind == 9 {
            let copy = case.copy.as_ref().expect("uncaptured mesh copy");
            assert_eq!(copy.len(), 37);
            assert_eq!(&copy[..4], &[kind, source, case.id[2], case.scene_in[3]]);
            assert_eq!(scene.world, copy[4..20], "case {} copy scene", case.seq);
            assert_eq!(
                *view.root_world,
                copy[20..36],
                "case {} copy root",
                case.seq
            );
            assert_eq!(u32::from(*view.world_dirty), (copy[36] >> 8) & 0xff);
            *self.calls.copies += 1;
        }
        Ok(())
    }
}

impl SceneSetHost for LiveCalls<'_> {
    fn input_matrix(&self, id: u32) -> Option<&[u32; 16]> {
        assert_eq!(id, self.case.id[0] + 0x2e4);
        Some(self.matrix)
    }

    fn source_138(&self) -> Option<u32> {
        Some(self.case.scene_in[3])
    }

    fn child_count_14(&self) -> i32 {
        self.case.scene_in[5] as i32
    }

    fn child_at_10(&self, index: usize) -> Option<u32> {
        self.case.scene_in.get(75 + index).copied()
    }

    fn notify(
        &mut self,
        receiver: u32,
        source: u32,
        kind: u32,
        scene: &mut SceneTransform,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        if receiver == self.case.scene_in[0] {
            assert_eq!(source, self.case.scene_in[3]);
            assert!(matches!(kind, 0 | 1));
            // This grid came from a separate capture. The old setter's actual
            // live mesh supplies the root on each side of the scene copy.
            self.grid
                .event(kind, self.mesh, arithmetic.stack, *arithmetic.mxcsr, false);
            return Ok(());
        }
        if receiver == self.case.scene_in[3] {
            scene_notify_1ba0(
                receiver,
                source,
                kind,
                &mut Broker {
                    calls: self,
                    scene,
                    arithmetic,
                },
            )?;
        }
        Ok(())
    }

    fn invalidate_child(
        &mut self,
        child: u32,
        _: &mut SceneTransform,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<(), MshError> {
        assert!(self.case.scene_in[75..].contains(&child));
        Ok(())
    }

    fn query(
        &mut self,
        request: SceneMatrixRequest,
        _: &mut SceneTransform,
        arithmetic: &mut SceneArithmetic<'_>,
    ) -> Result<SceneMatrixSource, MshError> {
        *self.queries += 1;
        let Some(query) = self.case.query.as_ref() else {
            return Err(MshError::InvalidGeometry(
                "AniMesh.dll RVA 0x2174: missing captured parent query".into(),
            ));
        };
        assert_eq!(query.len(), 24);
        assert_eq!(
            request,
            SceneMatrixRequest::Parent {
                parent: query[0],
                selector: 2
            }
        );
        assert_eq!(query[1], u32::MAX);
        assert_eq!(query[2], self.case.scene_in[2]);
        assert_eq!(
            query[3..8],
            self.case.set_in,
            "case {} query entry",
            self.case.seq
        );
        check_fp(
            self.case.seq,
            "parent query",
            &query[3..8],
            arithmetic.stack,
            *arithmetic.mxcsr,
            *arithmetic.cell,
        );
        Ok(SceneMatrixSource::Words(query[8..24].try_into().unwrap()))
    }
}

impl BodyPhaseHost for LiveHost<'_> {
    type SceneCalls<'a>
        = LiveCalls<'a>
    where
        Self: 'a;

    fn sample_mesh(&mut self) -> Result<&mut OwnedPoseMesh, MshError> {
        Ok(&mut self.mesh)
    }

    fn pivot_mesh(&mut self) -> Result<(&mut OwnedPoseMesh, &PreparedModel), MshError> {
        Ok((&mut self.mesh, &self.model))
    }

    fn scene_for_publication<'a>(
        &'a mut self,
        matrix: &'a [u32; 16],
    ) -> Result<BodyPhaseScene<'a, LiveCalls<'a>>, MshError> {
        assert_eq!(*matrix, self.case.request, "case {} request", self.case.seq);
        check_scene(
            self.case.seq,
            &self.scene,
            &mut self.mesh,
            &self.case.scene_in,
        );
        assert_eq!(
            self.device_words(),
            self.case.device_mid,
            "case {} device at setter",
            self.case.seq
        );
        Ok(BodyPhaseScene {
            scene: &mut self.scene,
            input_id: NonZeroU32::new(self.case.id[0] + 0x2e4).unwrap(),
            calls: LiveCalls {
                case: self.case,
                mesh: &mut self.mesh,
                matrix,
                queries: &mut self.queries,
                copies: &mut self.copies,
                grid: &mut self.grid,
            },
        })
    }

    fn device_after_publish(&mut self) -> Result<Option<PhaseDevice<'_>>, MshError> {
        self.devices += 1;
        let d = self.case.device_in;
        if d[0] == 0 || d[1] == 0 {
            return Ok(None);
        }
        Ok(Some(PhaseDevice {
            flags: d[5],
            divisor: d[6],
            rate: &mut self.rate,
            phase: &mut self.phase,
        }))
    }
}

struct TraceAdapter<'a, 'b> {
    inner: PhaseAdapter<'a, LiveHost<'b>>,
    case: &'b Case,
}

impl PosePhaseHost for TraceAdapter<'_, '_> {
    type Error = MshError;

    fn update_mesh_sample(
        &mut self,
        alpha: u32,
        weight: u32,
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<(), MshError> {
        assert_eq!(
            [alpha, weight],
            self.case.pivot[1..3],
            "case {} sample arguments",
            self.case.seq
        );
        self.inner
            .update_mesh_sample(alpha, weight, stack, mxcsr, cell)
    }

    fn query_pivot(
        &mut self,
        pivot: &mut [u32; 3],
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<(), MshError> {
        let case = self.case;
        check_fp(case.seq, "pivot in", &case.pivot_in, stack, *mxcsr, *cell);
        assert_eq!(case.pivot[0], 0);
        assert_eq!(
            pose_words(&mut self.inner.0.mesh),
            case.mesh_pivot,
            "case {} pivot pose",
            case.seq
        );
        assert_eq!(
            node_words(&mut self.inner.0.mesh),
            case.nodes_pivot,
            "case {} pivot nodes",
            case.seq
        );
        self.inner.query_pivot(pivot, stack, mxcsr, cell)?;
        assert_eq!(*pivot, case.pivot[3..6], "case {} pivot", case.seq);
        check_fp(case.seq, "pivot out", &case.pivot_out, stack, *mxcsr, *cell);
        Ok(())
    }

    fn submit_scene(
        &mut self,
        selector: u32,
        matrix: &[u32; 16],
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<(), MshError> {
        assert_eq!(selector, 2);
        check_fp(
            self.case.seq,
            "set in",
            &self.case.set_in,
            stack,
            *mxcsr,
            *cell,
        );
        self.inner
            .submit_scene(selector, matrix, stack, mxcsr, cell)?;
        check_scene(
            self.case.seq,
            &self.inner.0.scene,
            &mut self.inner.0.mesh,
            &self.case.scene_out,
        );
        check_fp(
            self.case.seq,
            "set out",
            &self.case.set_out,
            stack,
            *mxcsr,
            *cell,
        );
        Ok(())
    }

    fn device_after_publish(&mut self) -> Result<Option<PhaseDevice<'_>>, MshError> {
        self.inner.device_after_publish()
    }
}

#[test]
#[ignore = "set the body-phase and terrain-grid replay paths to local TSV files"]
fn body_phase_matches_live_scene_publication() {
    let path = std::env::var_os("FPARKAN_CONTROL_BODY_PHASE_SCENE_REPLAY").unwrap();
    let input = std::fs::read_to_string(path).unwrap();
    let mut lines = input
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    let model = Model::parse(lines.next().unwrap());
    let grid_pairs = load_pairs();
    let grid_pair = &grid_pairs[0];
    let mut count = 0;
    for line in lines {
        let case = Case::parse(line);
        assert_eq!(case.seq, count);
        if case.seq == 0 {
            // These independent sessions share the same raw roots at the
            // two notifications, including the signs of zero.
            assert_eq!(case.scene_in[58..74], grid_pair.events[0].header[30..46]);
            assert_eq!(
                case.copy.as_ref().unwrap()[20..36],
                grid_pair.events[1].header[30..46]
            );
        }
        // A fresh grid fixture per old case avoids inventing intervening
        // updates. Both notifications within this case share its live heap.
        let mut host = LiveHost::new(&case, &model, grid_pair);
        let mut state = case.owner();
        let mut stack = X87Stack {
            status: case.state_in[1] as u16,
            tags: case.state_in[2] as u16,
            ..X87Stack::EMPTY
        };
        let mut mxcsr = case.state_in[3];
        let mut cell = case.state_in[4];
        check_fp(case.seq, "state in", &case.state_in, &stack, mxcsr, cell);
        let result = update_owner_phase_59a0(
            &mut state,
            case.id[4],
            &mut stack,
            &mut mxcsr,
            &mut cell,
            &mut TraceAdapter {
                inner: PhaseAdapter(&mut host),
                case: &case,
            },
        );
        if result.is_err() {
            assert_eq!(host.grid.calls(), 1, "case {} parent events", case.seq);
        } else if case.copy.is_some() {
            assert_eq!(host.grid.calls(), 2, "case {} parent events", case.seq);
        }
        assert_eq!(
            state.pose.published, case.request,
            "case {} published",
            case.seq
        );
        if let Err(error) = result {
            assert!(
                case.query.is_none(),
                "case {} unexpected error {error}",
                case.seq
            );
            assert!(error.to_string().contains("missing captured parent query"));
            assert_eq!(host.queries, 1);
            assert_eq!((host.copies, host.devices), (0, 0));
            let mut partial = scene_from(&case.scene_in);
            partial.world = case.request;
            assert_eq!(host.scene, partial, "case {} partial scene", case.seq);
            assert_eq!(node_words(&mut host.mesh), case.nodes_pivot);
        } else {
            check_fp(case.seq, "phase out", &case.phase_out, &stack, mxcsr, cell);
            check_scene(case.seq, &host.scene, &mut host.mesh, &case.scene_out);
            assert_eq!(
                node_words(&mut host.mesh),
                case.nodes_after,
                "case {} final nodes",
                case.seq
            );
            assert_eq!(
                host.device_words(),
                case.device_out,
                "case {} final device",
                case.seq
            );
            assert_eq!(host.queries, u32::from(case.query.is_some()));
            assert_eq!(host.copies, u32::from(case.copy.is_some()));
            assert_eq!(host.devices, 1);
        }
        count += 1;
    }
    assert_eq!(count, 8, "expected eight paired calls");
}
