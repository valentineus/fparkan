use super::ROTATION_DECODE_SCALE;
use crate::animesh_pose::{
    pivot::root_node_pivot_5df0,
    sample::{NodeSampleAuthor, NodeSampleKey, NodeSampleSource},
    PoseInterpolation,
};
use fparkan_x87::{
    animesh::pose::{set_pose_endpoints_58f0, set_pose_sample_5890},
    control::pose::{
        body_step::{
            update_body_step_with_trace_5370, BodyStepCheckpoint, BodyStepHost, BodyStepMotion,
            BodyStepStage, BodyStepState,
        },
        interpolation::PoseInterpolationState,
        transition::{OwnerPhaseState, PhaseDevice, PosePhaseHost},
        velocity::{BodyVelocityHost, BodyVelocityState},
    },
    X87Stack,
};

mod packet {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tools/oracle/control_body_step_packet.rs"
    ));
}

use packet::{body_words, clocks, read_owner, short, word, words, write_owner, OWNER_BYTES};

const STAGE_SIZES: [usize; 5] = [504, 464, 484, 144, 584];
const ENTRY_SIZE: usize = 1932;
const MODEL_HEADER_WORDS: usize = 17;
const FP_OFFSET: usize = 1876;

// Bytes for this fixture are exported from a local trace with
// tools/oracle/control_body_step_live.py.
struct RecordedStep {
    label: String,
    owner: Vec<u8>,
    model: Vec<u8>,
    stages: [Vec<u8>; 5],
}

fn decode_column(data: &str) -> Vec<u8> {
    assert_eq!(data.len() % 2, 0, "invalid hexadecimal column length");
    (0..data.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&data[i..i + 2], 16).expect("invalid hexadecimal column"))
        .collect()
}

fn read_replay() -> Vec<RecordedStep> {
    let path = std::env::var_os("FPARKAN_CONTROL_BODY_STEP_REPLAY")
        .expect("set FPARKAN_CONTROL_BODY_STEP_REPLAY to an exported capture");
    let text = std::fs::read_to_string(path).expect("read body step replay");
    let steps: Vec<_> = text
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .enumerate()
        .map(|(seq, line)| {
            let mut fields = line.split('\t');
            let label = fields.next().unwrap().to_owned();
            assert_eq!(
                label.split(':').next().unwrap().parse::<usize>().unwrap(),
                seq,
                "body step label {label}"
            );
            let owner = decode_column(fields.next().unwrap());
            assert_eq!(owner.len(), ENTRY_SIZE, "{label} entry size");
            let model = decode_column(fields.next().unwrap());
            let stages = STAGE_SIZES.map(|size| {
                let bytes = decode_column(fields.next().unwrap());
                assert_eq!(bytes.len(), size, "{label} checkpoint size");
                bytes
            });
            assert_eq!(fields.next(), None, "{label} extra column");
            RecordedStep {
                label,
                owner,
                model,
                stages,
            }
        })
        .collect();
    assert!(!steps.is_empty(), "empty body step replay");
    steps
}

struct MeshHost<'a> {
    source: NodeSampleSource<'a>,
    mesh: PoseInterpolation,
    enabled: u8,
    scale: [u32; 3],
    matrix: [u32; 16],
    device_present: bool,
    flags: u32,
    divisor: u32,
    rate: u32,
    phase: u32,
    scalar: Option<u32>,
    order: Vec<u32>,
    sampled_phase: [u32; 7],
}

impl PosePhaseHost for MeshHost<'_> {
    type Error = crate::MshError;

    fn update_mesh_sample(
        &mut self,
        alpha: u32,
        weight: u32,
        stack: &mut X87Stack,
        _: &mut u32,
        _: &mut u32,
    ) -> Result<(), Self::Error> {
        self.order.push(1);
        set_pose_sample_5890(&mut self.mesh, &mut [], stack, alpha, weight);
        self.sampled_phase = phase_words(&self.mesh);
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
        *out = root_node_pivot_5df0(
            self.source,
            0,
            self.mesh,
            self.enabled,
            self.scale,
            stack,
            cell,
            mxcsr,
        )?;
        Ok(())
    }

    fn submit_scene(
        &mut self,
        selector: u32,
        matrix: &[u32; 16],
        _: &mut X87Stack,
        _: &mut u32,
        _: &mut u32,
    ) -> Result<(), Self::Error> {
        self.order.push(3);
        assert_eq!(selector, 2);
        self.matrix = *matrix;
        Ok(())
    }

    fn device_after_publish(&mut self) -> Result<Option<PhaseDevice<'_>>, Self::Error> {
        self.order.push(4);
        Ok(self.device_present.then_some(PhaseDevice {
            flags: self.flags,
            divisor: self.divisor,
            rate: &mut self.rate,
            phase: &mut self.phase,
        }))
    }
}

impl BodyVelocityHost for MeshHost<'_> {
    type Error = crate::MshError;

    fn scalar(
        &mut self,
        _: &BodyVelocityState,
        _: &mut X87Stack,
        _: &mut u32,
    ) -> Result<u32, Self::Error> {
        self.order.push(5);
        Ok(self.scalar.expect("uncaptured scalar was requested"))
    }
}

impl BodyStepHost for MeshHost<'_> {
    fn body_mesh_rotation(
        &mut self,
        previous: [u32; 2],
        current: [u32; 2],
        stack: &mut X87Stack,
        _: &mut u32,
        _: &mut u32,
        _: &mut u32,
    ) -> Result<(), crate::MshError> {
        self.order.push(6);
        set_pose_endpoints_58f0(&mut self.mesh, &mut [], stack, [previous, current]);
        Ok(())
    }

    fn body_mesh_blend(
        &mut self,
        alpha: u32,
        weight: u32,
        stack: &mut X87Stack,
        _: &mut u32,
        _: &mut u32,
        _: &mut u32,
    ) -> Result<(), crate::MshError> {
        self.order.push(7);
        set_pose_sample_5890(&mut self.mesh, &mut [], stack, alpha, weight);
        Ok(())
    }
}

fn phase_words(mesh: &PoseInterpolation) -> [u32; 7] {
    [
        mesh.phase_words[0][0],
        mesh.phase_words[0][1],
        mesh.phase_words[1][0],
        mesh.phase_words[1][1],
        mesh.alpha,
        mesh.weight,
        mesh.dirty as u32,
    ]
}

fn compare<const N: usize>(
    actual: [u32; N],
    expected: [u32; N],
    label: &str,
    stage: BodyStepStage,
    field: &str,
) {
    for (i, (a, b)) in actual.into_iter().zip(expected).enumerate() {
        assert_eq!(
            a, b,
            "{label} {stage:?} {field} word {i}, {a:08x} vs {b:08x}"
        );
    }
}

fn check_stage(c: BodyStepCheckpoint<'_>, current: [&[u8]; 6], original: &[u8], label: &str) {
    let fp = [
        0x007f,
        c.stack.status as u32,
        c.stack.tags as u32,
        c.mxcsr,
        c.cell,
    ];
    match c.stage {
        BodyStepStage::Entry => {
            compare(fp, words(original, FP_OFFSET), label, c.stage, "FP");
            compare(*c.rng, words(original, 1864), label, c.stage, "RNG");
            let mut owner_out = original[..OWNER_BYTES].to_vec();
            write_owner(&mut owner_out, c.state);
            assert_eq!(
                owner_out,
                original[..OWNER_BYTES],
                "{label} {:?} owner",
                c.stage
            );
        }
        BodyStepStage::RotationIn => {
            let data = current[1];
            compare(
                [c.dt.unwrap(), c.bypass as u32],
                words(data, 0),
                label,
                c.stage,
                "args",
            );
            compare(clocks(c.state), words(data, 40), label, c.stage, "clocks");
            compare(fp, words(data, 8), label, c.stage, "FP");
            compare(*c.rng, words(data, 28), label, c.stage, "RNG");
            compare(
                body_words(original, c.state),
                words(data, 60),
                label,
                c.stage,
                "body",
            );
        }
        BodyStepStage::VelocityIn => {
            let data = current[2];
            compare(
                [c.dt.unwrap(), c.bypass as u32],
                words(data, 0),
                label,
                c.stage,
                "args",
            );
            compare(fp, words(data, 8), label, c.stage, "FP");
            compare(
                body_words(original, c.state),
                words(data, 28),
                label,
                c.stage,
                "body",
            );
        }
        BodyStepStage::VelocityOut => {
            let data = current[3];
            compare(fp, words(data, 0), label, c.stage, "FP");
            compare(
                body_words(original, c.state),
                words(data, 20),
                label,
                c.stage,
                "body",
            );
        }
        BodyStepStage::DisplacementIn => {
            let data = current[4];
            let leaf = if c.state.phase.pose.flags & 0x10000 != 0 {
                0x5914
            } else {
                0x5988
            };
            compare(
                [c.dt.unwrap(), leaf],
                words(data, 0),
                label,
                c.stage,
                "args",
            );
            compare(fp, words(data, 8), label, c.stage, "FP");
            compare(
                c.direction.unwrap(),
                words(data, 28),
                label,
                c.stage,
                "vector",
            );
            compare(
                c.state.displacement_velocity,
                words(data, 40),
                label,
                c.stage,
                "previous velocity",
            );
            compare(
                c.state.phase.pose.prior,
                words(data, 52),
                label,
                c.stage,
                "T264",
            );
        }
        BodyStepStage::Return => {
            let data = current[5];
            compare(fp, words(data, 0), label, c.stage, "FP");
            compare(*c.rng, words(data, 20), label, c.stage, "RNG");
            compare(clocks(c.state), words(data, 32), label, c.stage, "clocks");
            compare(
                body_words(original, c.state),
                words(data, 52),
                label,
                c.stage,
                "body",
            );
        }
    }
}

fn run_step(step: &RecordedStep, rotation_override: Option<&[u8]>) {
    let RecordedStep {
        label,
        owner,
        model,
        stages,
    } = step;
    let [rotation, velocity_in, velocity_out, movement, returned] =
        stages.each_ref().map(Vec::as_slice);
    let rotation = rotation_override.unwrap_or(rotation);
    let header_bytes = MODEL_HEADER_WORDS * 4;
    assert!(model.len() >= header_bytes, "{label} model header");
    let h = words::<MODEL_HEADER_WORDS>(model, 0);
    assert_eq!(h[0], ROTATION_DECODE_SCALE, "{label} quaternion decoder");
    assert!(h[2] < 0x400 && h[4] <= 0x800, "{label} model bounds");
    assert_eq!(
        model.len(),
        header_bytes + 2 * h[4] as usize + 24 * (h[2] as usize + 1)
    );
    let frame_map: Vec<_> = (0..h[4] as usize)
        .map(|i| short(model, header_bytes + i * 2))
        .collect();
    let key_base = header_bytes + 2 * frame_map.len();
    let keys: Vec<_> = (0..=h[2] as usize)
        .map(|i| {
            let off = key_base + i * 24;
            NodeSampleKey {
                position: words(model, off),
                frame: word(model, off + 12),
                rotation: std::array::from_fn(|j| short(model, off + 16 + 2 * j) as i16),
            }
        })
        .collect();
    let author = [NodeSampleAuthor {
        map_start: if h[1] == 0xffff { 0xffff } else { 0 },
        last_key: h[2] as u16,
    }];
    let mut host = MeshHost {
        source: NodeSampleSource {
            authors: &author,
            frame_map: &frame_map,
            keys: &keys,
            frame_count: h[3],
        },
        mesh: PoseInterpolation {
            phase_words: [[h[9], h[10]], [h[11], h[12]]],
            alpha: h[13],
            weight: h[14],
            dirty: h[15] as u8,
        },
        enabled: h[5] as u8,
        scale: [h[6], h[7], h[8]],
        matrix: [0; 16],
        device_present: word(owner, 1896) != 0,
        flags: word(owner, 1904),
        divisor: word(owner, 1908),
        phase: word(owner, 1912),
        rate: word(owner, 1916),
        scalar: (word(owner, 1920) != 0).then(|| word(owner, 1924)),
        order: Vec::new(),
        sampled_phase: [0; 7],
    };
    assert_eq!(word(owner, FP_OFFSET), 0x007f, "{label} x87 control");
    assert_eq!(
        word(owner, FP_OFFSET + 8),
        0xffff,
        "{label} recorded stack must be empty"
    );
    let mut stack = X87Stack {
        status: word(owner, 1880) as u16,
        tags: word(owner, 1884) as u16,
        ..X87Stack::EMPTY
    };
    let mut mxcsr = word(owner, 1888);
    let mut cell = word(owner, 1892);
    let alignment = word(owner, 1928);
    let mut state = read_owner(owner, true, alignment & 0x1000f == 0x1000c);
    let mut rng = words(owner, 1864);
    let mut errno = 0;
    let mut stages = Vec::new();
    let current = [
        owner.as_slice(),
        rotation,
        velocity_in,
        velocity_out,
        movement,
        returned,
    ];
    update_body_step_with_trace_5370(
        &mut state,
        &words(owner, 1648),
        &words(owner, 1756),
        &mut rng,
        &mut stack,
        &mut mxcsr,
        &mut cell,
        &mut errno,
        &mut host,
        |c| {
            stages.push(c.stage);
            check_stage(c, current, owner, label);
        },
    )
    .unwrap();
    assert_eq!(
        stages,
        [
            BodyStepStage::Entry,
            BodyStepStage::RotationIn,
            BodyStepStage::VelocityIn,
            BodyStepStage::VelocityOut,
            BodyStepStage::DisplacementIn,
            BodyStepStage::Return
        ]
    );
    assert_eq!(host.matrix, words(returned, 4 * 122), "{label} scene");
    assert_eq!(
        host.sampled_phase,
        words(velocity_out, 4 * 114),
        "{label} mesh phase"
    );
    assert_eq!(
        [host.phase, host.rate],
        words(rotation, 4 * 124),
        "{label} move device"
    );
    let order = if host.scalar.is_some() {
        &[1, 2, 3, 4, 5, 6, 7][..]
    } else {
        &[1, 2, 3, 4, 6, 7]
    };
    assert_eq!(host.order, order, "{label} call order");
    assert_eq!(
        phase_words(&host.mesh),
        words(returned, 4 * 138),
        "{label} mesh return"
    );
    assert_eq!(
        phase_words(&host.mesh),
        words(movement, 4 * 29),
        "{label} endpoints and sample"
    );
}

#[test]
#[ignore = "requires a captured Control+5370 replay"]
fn body_step_matches_captured_checkpoints() {
    let steps = read_replay();
    for step in &steps {
        run_step(step, None);
    }
}

#[test]
#[ignore = "requires a captured Control+5370 replay"]
#[should_panic(expected = "RotationIn clocks word 0")]
fn rejects_rotation_checkpoint_from_next_substep() {
    let steps = read_replay();
    assert!(
        steps.len() >= 2,
        "time-order check requires two recorded Control+5370 calls"
    );
    run_step(&steps[0], Some(&steps[1].stages[0]));
}
