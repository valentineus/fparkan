use super::{short, word, words};
use crate::animesh_pose::{
    pivot::root_node_pivot_5df0,
    sample::{NodeSampleAuthor, NodeSampleKey, NodeSampleSource},
    PoseInterpolation,
};
use fparkan_x87::{
    animesh::pose::set_pose_sample_5890,
    control::pose::{
        interpolation::PoseInterpolationState,
        transition::{update_owner_phase_59a0, OwnerPhaseState, PhaseDevice, PosePhaseHost},
    },
    X87Stack,
};

struct CaptureHost<'a> {
    label: &'a str,
    mesh: PoseInterpolation,
    source: NodeSampleSource<'a>,
    expected_mesh_after: [u32; 7],
    expected_matrix: [u32; 16],
    expected_args: [u32; 2],
    expected_pivot_entry: [u32; 5],
    expected_pivot_return: [u32; 8],
    scale_enabled: u8,
    scale: [u32; 3],
    device_flags: u32,
    divisor: u32,
    linked: bool,
    rate: u32,
    phase: u32,
    order: Vec<u32>,
}

impl PosePhaseHost for CaptureHost<'_> {
    type Error = crate::MshError;

    fn update_mesh_sample(
        &mut self,
        alpha: u32,
        weight: u32,
        stack: &mut X87Stack,
        _mxcsr: &mut u32,
        _cell: &mut u32,
    ) -> Result<(), Self::Error> {
        self.order.push(1);
        compare(
            self.label,
            "sample alpha/weight",
            &[alpha, weight],
            &self.expected_args,
        );
        set_pose_sample_5890(&mut self.mesh, &mut [], stack, alpha, weight);
        self.check_mesh();
        Ok(())
    }

    fn query_pivot(
        &mut self,
        out: &mut [u32; 3],
        stack: &mut X87Stack,
        mxcsr: &mut u32,
        cell: &mut u32,
    ) -> Result<(), Self::Error> {
        self.order.push(2);
        self.check_mesh();
        compare(
            self.label,
            "pivot entry x87/SSE/cell",
            &fp_words(stack, *cell, *mxcsr),
            &self.expected_pivot_entry,
        );
        *out = root_node_pivot_5df0(
            self.source,
            0,
            self.mesh,
            self.scale_enabled,
            self.scale,
            stack,
            cell,
            mxcsr,
        )?;
        compare(
            self.label,
            "pivot vector",
            out,
            &self.expected_pivot_return[..3],
        );
        compare(
            self.label,
            "pivot return x87/SSE/cell",
            &fp_words(stack, *cell, *mxcsr),
            &self.expected_pivot_return[3..],
        );
        Ok(())
    }

    fn submit_scene(
        &mut self,
        selector: u32,
        matrix: &[u32; 16],
        _stack: &mut X87Stack,
        _mxcsr: &mut u32,
        _cell: &mut u32,
    ) -> Result<(), Self::Error> {
        self.order.push(3);
        assert_eq!(selector, 2);
        compare(
            self.label,
            "scene selector2 matrix",
            matrix,
            &self.expected_matrix,
        );
        Ok(())
    }

    fn device_after_publish(&mut self) -> Result<Option<PhaseDevice<'_>>, Self::Error> {
        self.order.push(4);
        Ok(self.linked.then_some(PhaseDevice {
            flags: self.device_flags,
            divisor: self.divisor,
            rate: &mut self.rate,
            phase: &mut self.phase,
        }))
    }
}

impl CaptureHost<'_> {
    fn check_mesh(&self) {
        let mesh = &self.mesh;
        let mut expected = self.expected_mesh_after;
        expected[6] &= 0xff;
        compare(
            self.label,
            "mesh phase fields",
            &[
                mesh.phase_words[0][0],
                mesh.phase_words[0][1],
                mesh.phase_words[1][0],
                mesh.phase_words[1][1],
                mesh.alpha,
                mesh.weight,
                u32::from(mesh.dirty),
            ],
            &expected,
        );
    }
}

#[test]
#[ignore = "requires FPARKAN_CONTROL_OWNER_PHASE_LIVE_REPLAY from a local capture"]
fn owner_phase_and_pivot_match_live_update() {
    let path = std::env::var_os("FPARKAN_CONTROL_OWNER_PHASE_LIVE_REPLAY")
        .expect("path to an owner phase and pivot replay");
    let data = std::fs::read_to_string(path).unwrap();
    let mut count = 0;
    for line in data
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        let mut columns = line.split('\t');
        let label = columns.next().unwrap();
        let input = words::<98>(&hex(columns.next().unwrap()), 0);
        let pivot_in = hex(columns.next().unwrap());
        let expected_pivot_return = words::<8>(&hex(columns.next().unwrap()), 0);
        let observed = words::<32>(&hex(columns.next().unwrap()), 0);
        assert!(columns.next().is_none());
        let header = words::<21>(&pivot_in, 0);
        assert_eq!(header[0], 0, "{label}");
        assert_eq!(header[1], 0x3800_0100, "{label}");
        assert_eq!(header[6] & 0xff, 0, "{label}");
        let (keys, frame_map) = read_model(&pivot_in, header[3], header[5]);
        let author = [NodeSampleAuthor {
            map_start: if header[2] == 0xffff { 0xffff } else { 0 },
            last_key: header[3] as u16,
        }];
        let mut stack = X87Stack {
            status: input[15] as u16,
            tags: input[16] as u16,
            ..X87Stack::EMPTY
        };
        assert_eq!((input[14], stack.tags), (0x007f, 0xffff));
        let (mut cell, mut mxcsr) = (input[12], input[13]);
        let mut state = OwnerPhaseState {
            mesh_attached: true,
            start: input[1],
            duration: input[2],
            old_weight: input[3],
            new_weight: input[4],
            phase_base: input[6],
            phase_scale: input[7],
            phase_enabled: input[8] as u8,
            phase_blocked: input[9] as u8,
            last_offset: take(&input, 17),
            cached_delta: take(&input, 20),
            pose: PoseInterpolationState {
                flags: input[5],
                relative: take(&input, 23),
                previous: take(&input, 27),
                current: take(&input, 31),
                prior: take(&input, 35),
                base: take(&input, 51),
                published: take(&input, 67),
                old_pivot: take(&input, 83),
                new_pivot: take(&input, 86),
            },
        };
        let mut host = CaptureHost {
            label,
            mesh: PoseInterpolation {
                phase_words: [take(&input, 89), take(&input, 91)],
                alpha: input[93],
                weight: input[94],
                dirty: input[95] as u8,
            },
            source: NodeSampleSource {
                authors: &author,
                frame_map: &frame_map,
                keys: &keys,
                frame_count: header[4],
            },
            expected_mesh_after: take(&observed, 2),
            expected_matrix: take(&observed, 9),
            expected_args: take(&observed, 0),
            expected_pivot_entry: take(&header, 16),
            expected_pivot_return,
            scale_enabled: header[6] as u8,
            scale: take(&header, 7),
            device_flags: input[96],
            divisor: input[97],
            linked: input[10] != 0 && input[11] != 0,
            rate: 0x7fc0_3333,
            phase: 0x7fc0_7777,
            order: Vec::new(),
        };
        update_owner_phase_59a0(
            &mut state, input[0], &mut stack, &mut mxcsr, &mut cell, &mut host,
        )
        .unwrap();
        compare(
            label,
            "owner published",
            &state.pose.published,
            &observed[9..25],
        );
        assert_eq!(host.order, [1, 2, 3, 4]);
        assert_eq!(host.rate, observed[25], "{label} device rate");
        let expected_phase = if state.phase_enabled != 0 && state.phase_blocked == 0 {
            observed[26]
        } else {
            0x7fc0_7777
        };
        assert_eq!(host.phase, expected_phase, "{label} phase gate");
        compare(
            label,
            "final x87/SSE/cell",
            &fp_words(&stack, cell, mxcsr),
            &observed[27..32],
        );
        count += 1;
    }
    assert_ne!(count, 0, "empty owner phase replay");
}

fn read_model(bytes: &[u8], last: u32, map_size: u32) -> (Vec<NodeSampleKey>, Vec<u16>) {
    let map_len = map_size as usize;
    let frame_map = (0..map_len).map(|i| short(bytes, 84 + 2 * i)).collect();
    let start = 84 + map_len * 2;
    let keys = (0..=last as usize)
        .map(|i| {
            let at = start + i * 24;
            NodeSampleKey {
                position: words(bytes, at),
                frame: word(bytes, at + 12),
                rotation: std::array::from_fn(|axis| short(bytes, at + 16 + axis * 2) as i16),
            }
        })
        .collect();
    assert_eq!(bytes.len(), start + 24 * (last as usize + 1));
    (keys, frame_map)
}

fn fp_words(stack: &X87Stack, cell: u32, mxcsr: u32) -> [u32; 5] {
    [
        cell,
        mxcsr,
        0x007f,
        u32::from(stack.status),
        u32::from(stack.tags),
    ]
}
fn compare(label: &str, stage: &str, actual: &[u32], expected: &[u32]) {
    assert_eq!(actual.len(), expected.len(), "{label} {stage}");
    for (i, (actual, expected)) in actual.iter().zip(expected).enumerate() {
        assert_eq!(
            actual, expected,
            "{label} {stage} {i}: {actual:08x} != {expected:08x}"
        );
    }
}
fn take<const N: usize>(words: &[u32], at: usize) -> [u32; N] {
    words[at..at + N].try_into().unwrap()
}
fn hex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}
