//! The Control camera gate and publication on one constructed Terrain camera.

use super::{buffering_camera, camera, CameraPair, X87Stack};
use crate::ffi::dx7_tests::started_textures;
use fparkan_x87::{
    control::{
        camera::{
            evaluation::{evaluate_camera_234c0, CameraEvaluationHost},
            points::{CameraPoint, PointArithmetic},
        },
        camera_motion::CameraMotion,
    },
    terrain::camera::MatrixEvent,
};

fn bytes(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len() % 2, 0);
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn words(bytes: &[u8]) -> Vec<u32> {
    assert_eq!(bytes.len() % 4, 0);
    bytes
        .chunks_exact(4)
        .map(|v| u32::from_le_bytes(v.try_into().unwrap()))
        .collect()
}

fn motion(w: &[u32]) -> CameraMotion {
    CameraMotion {
        time_origin: w[0],
        power: w[1],
        frequency: w[2],
        transition_seconds: w[3],
        target: w[4..7].try_into().unwrap(),
        offset: w[7..10].try_into().unwrap(),
        previous: w[10..13].try_into().unwrap(),
        transitioning: w[13] as u8,
    }
}

fn motion_words(m: CameraMotion, last: u32) -> Vec<u32> {
    let mut w = vec![m.time_origin, m.power, m.frequency, m.transition_seconds];
    w.extend(m.target);
    w.extend(m.offset);
    w.extend(m.previous);
    w.push((last & 0xffff_ff00) | u32::from(m.transitioning));
    w
}

fn point(w: &[u32]) -> CameraPoint {
    CameraPoint {
        node: w[0],
        position: w[1..4].try_into().unwrap(),
        direction: w[4..7].try_into().unwrap(),
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Call {
    Query(u32),
    Flags(u32),
    Clock,
    Binding,
    Point(u32),
    Mesh(u32),
    Parameters,
    Publish(u32),
}

struct Host<'a> {
    pair: &'a mut CameraPair,
    guard: &'a mut u32,
    atexit: &'a mut u32,
    device_38: u32,
    receiver: u32,
    clock: u32,
    mode: u32,
    phase: [u32; 2],
    scale: [u32; 3],
    points: [CameraPoint; 2],
    matrices: [[u32; 16]; 2],
    calls: Vec<Call>,
    published: Option<[u32; 16]>,
}

impl CameraEvaluationHost for Host<'_> {
    type MeshError = &'static str;

    fn query_receiver(&mut self, iid: u32, _: &mut CameraMotion, _: &mut X87Stack, _: &mut u32) {
        self.calls.push(Call::Query(iid));
        assert_eq!(iid, 8);
        assert_eq!(self.device_38, self.pair.owner_address.wrapping_add(4));
        assert_eq!(self.pair.wrapper[1], self.pair.owner_address);
        let status = camera::query_object_4fe40(
            &self.pair.owner,
            self.device_38,
            iid,
            &mut self.receiver,
            |_, _, _| panic!("external camera query"),
        );
        assert_eq!(status, 1);
        assert_eq!(self.receiver, self.pair.owner_address);
    }

    fn receiver_flags(
        &mut self,
        slot: u32,
        _: &mut CameraMotion,
        _: &mut X87Stack,
        _: &mut u32,
    ) -> u32 {
        self.calls.push(Call::Flags(slot));
        assert_eq!(slot, 0x50);
        assert_eq!(self.receiver, self.pair.owner_address);
        assert_eq!(self.pair.owner[0], 0x100665b4);
        camera::flags(&self.pair.owner)
    }

    fn clock(&mut self) -> u32 {
        self.calls.push(Call::Clock);
        self.clock
    }

    fn binding(&mut self) -> Option<u32> {
        self.calls.push(Call::Binding);
        Some(0)
    }

    fn point(&mut self, binding: u32, slot: u32) -> Option<(CameraPoint, [u32; 3])> {
        self.calls.push(Call::Point(slot));
        assert_eq!(binding, 0);
        self.points
            .get(slot as usize)
            .copied()
            .map(|point| (point, self.scale))
    }

    fn mesh(
        &mut self,
        node: u32,
        mode: u32,
        _: &mut CameraMotion,
        _: PointArithmetic<'_>,
        _: &mut u32,
    ) -> Result<Option<[u32; 16]>, Self::MeshError> {
        self.calls.push(Call::Mesh(node));
        assert_eq!(mode, 0);
        let index = self
            .calls
            .iter()
            .filter(|call| matches!(call, Call::Mesh(_)))
            .count()
            - 1;
        assert_eq!(node, self.points[index].node);
        Ok(Some(self.matrices[index]))
    }

    fn camera_parameters(&mut self) -> (u32, [u32; 2]) {
        self.calls.push(Call::Parameters);
        (self.mode, self.phase)
    }

    fn publish(
        &mut self,
        selector: u32,
        matrix: &[u32; 16],
        _: &mut CameraMotion,
        _: &mut X87Stack,
        _: &mut u32,
    ) {
        self.calls.push(Call::Publish(selector));
        assert_eq!(selector, 0);
        assert_eq!(self.receiver, self.pair.owner_address);
        let this = self.device_38;
        assert_eq!(this, self.receiver.wrapping_add(4));
        assert_eq!(self.pair.owner[1], 0x10066558, "object interface vtable");
        camera::set_matrix_54c70(
            &mut self.pair.owner,
            this,
            selector,
            matrix,
            self.guard,
            |owner, _, event| match event {
                MatrixEvent::QueryIid6 { receiver } => {
                    let mut object = 0;
                    let status =
                        camera::query_object_4fe40(owner, receiver, 6, &mut object, |_, _, _| {
                            panic!("external camera query")
                        });
                    assert_eq!((status, object), (1, this));
                    Ok(object)
                }
                MatrixEvent::Notify {
                    receiver,
                    source,
                    event,
                } => {
                    assert_eq!((receiver, source), (this, this));
                    Ok(camera::notify_55370(receiver, receiver, source, event))
                }
                MatrixEvent::RegisterExit { callback } => {
                    *self.atexit = callback;
                    Ok(0)
                }
                MatrixEvent::InvalidateSelf { receiver } => {
                    assert_eq!(receiver, this);
                    Ok(camera::mark_dirty_55280(owner, |_, _| {
                        panic!("unexpected child")
                    }))
                }
                MatrixEvent::ReadChild { .. } => panic!("unexpected child"),
            },
        )
        .unwrap();
        self.published = Some(*matrix);
    }
}

#[test]
#[ignore = "requires FPARKAN_CAMERA_PUBLISH_REPLAY from the checked camera capture"]
fn terrain_owner_gates_control_camera_evaluation() {
    let path = std::env::var_os("FPARKAN_CAMERA_PUBLISH_REPLAY").expect("camera replay");
    let input = std::fs::read_to_string(path).unwrap();
    let (_, mut ngi) = started_textures();
    let view = &mut ngi.terrain_view;
    let original = view.main;
    let mut count = 0;
    for line in input
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        let fields: Vec<_> = line.split_ascii_whitespace().collect();
        let [sequence, _, _, request, _, captured_motion, _, publication, captured_fp] =
            fields.as_slice()
        else {
            panic!("invalid camera replay row");
        };
        assert_eq!(sequence.parse::<usize>().unwrap(), count);
        let request = bytes(request);
        assert_eq!(request.len(), 372);
        let r = words(&request[..292]);
        assert_eq!(r[5] & 1, 1, "row {count}: recorded camera enabled");
        let expected_motion = words(&bytes(captured_motion));
        let expected_publication: [u32; 16] = words(&bytes(publication)).try_into().unwrap();
        let expected_fp = words(&bytes(captured_fp));
        for active in [false, true] {
            view.main = original;
            view.guard_73994 = 0;
            view.atexit = 0;
            let pair = &mut view.main;
            let flags = (r[5] & !1) | u32::from(active);
            buffering_camera::camera_set_flags_4f730(
                &mut pair.owner,
                pair.component_address,
                &mut pair.component,
                flags,
                &mut (),
                &mut |_, _, _| panic!("uninitialized camera"),
            );
            let initial_owner = pair.owner;
            let initial_guard = view.guard_73994;
            let initial_atexit = view.atexit;
            let mut motion = motion(&r[10..24]);
            let initial_motion = motion;
            view.stack = X87Stack {
                status: r[8] as u16,
                tags: r[9] as u16,
                ..X87Stack::EMPTY
            };
            for (register, raw) in view
                .stack
                .st
                .iter_mut()
                .zip(request[292..].chunks_exact(10))
            {
                register.copy_from_slice(raw);
            }
            let initial_stack = view.stack;
            ngi.mxcsr = r[6];
            ngi.length_3722c = r[7];
            let mut host = Host {
                device_38: pair.wrapper[1].wrapping_add(4),
                receiver: 0,
                pair,
                guard: &mut view.guard_73994,
                atexit: &mut view.atexit,
                clock: r[0],
                mode: r[1],
                phase: [r[2], r[3]],
                scale: r[24..27].try_into().unwrap(),
                points: [point(&r[27..34]), point(&r[34..41])],
                matrices: [r[41..57].try_into().unwrap(), r[57..73].try_into().unwrap()],
                calls: Vec::new(),
                published: None,
            };
            evaluate_camera_234c0(
                &mut motion,
                Some(&mut host),
                PointArithmetic {
                    stack: &mut view.stack,
                    mxcsr: &mut ngi.mxcsr,
                },
                &mut ngi.length_3722c,
            )
            .unwrap();
            if !active {
                assert_eq!(host.calls, [Call::Query(8), Call::Flags(0x50)]);
                assert_eq!(host.published, None);
                assert_eq!(host.pair.owner, initial_owner);
                assert_eq!((*host.guard, *host.atexit), (initial_guard, initial_atexit));
                assert_eq!(motion, initial_motion);
                assert_eq!(
                    (view.stack, ngi.mxcsr, ngi.length_3722c),
                    (initial_stack, r[6], r[7])
                );
            } else {
                assert_eq!(
                    host.calls,
                    [
                        Call::Query(8),
                        Call::Flags(0x50),
                        Call::Clock,
                        Call::Binding,
                        Call::Point(0),
                        Call::Mesh(host.points[0].node),
                        Call::Point(1),
                        Call::Mesh(host.points[1].node),
                        Call::Parameters,
                        Call::Publish(0)
                    ]
                );
                assert_eq!(
                    motion_words(motion, r[23]),
                    expected_motion,
                    "row {count}: motion"
                );
                assert_eq!(
                    host.published,
                    Some(expected_publication),
                    "row {count}: publication"
                );
                // These are local Terrain effects of the supplied publication.
                assert_eq!(
                    &host.pair.owner[0x20 / 4..0x60 / 4],
                    &expected_publication,
                    "row {count}: local matrix"
                );
                assert_eq!(host.pair.owner[0x120 / 4], 1, "row {count}: local dirty");
                assert_eq!(
                    [
                        ngi.mxcsr,
                        ngi.length_3722c,
                        u32::from(view.stack.status),
                        u32::from(view.stack.tags)
                    ]
                    .as_slice(),
                    expected_fp,
                    "row {count}: floating point boundary"
                );
            }
        }
        count += 1;
    }
    assert_eq!(count, 36);
}
