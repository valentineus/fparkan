use super::*;
use crate::control::{
    pose::supports::{SupportGroup, SupportMember},
    support::{SupportHost, SupportReply},
};
use std::convert::Infallible;

const MAX: usize = 3;
const EVENTS: usize = 32;
const REQUEST: usize = 143 * 4;
const RESPONSE: usize = (1 + EVENTS * 40 + 48 + 3 + 21) * 4;
const IDENT: [u32; 16] = [ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE, 0, 0, 0, 0, ONE];

#[derive(Clone, Debug)]
struct Input {
    count: u32,
    physical: u32,
    flags: u32,
    available: u32,
    root: [u32; 16],
    scale: [u32; 3],
    points: [[u32; 7]; MAX],
    nodes: [[u32; 16]; MAX],
    surfaces: [[u32; 12]; MAX + 1],
    mxcsr: u32,
    cell: u32,
    errno: u32,
}

fn bits(values: [f32; 3]) -> [u32; 3] {
    values.map(f32::to_bits)
}

fn sample() -> Input {
    let mut p = Input {
        count: 3,
        physical: 1,
        flags: 0x30,
        available: 1,
        root: IDENT,
        scale: [ONE; 3],
        points: [[0; 7]; MAX],
        nodes: [IDENT; MAX],
        surfaces: [[0; 12]; MAX + 1],
        mxcsr: 0x1f80,
        cell: 0,
        errno: 0x5555_5555,
    };
    for (i, position) in [[-2.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 3.0, 0.0]]
        .into_iter()
        .enumerate()
    {
        p.points[i][0] = i as u32;
        p.points[i][1..4].copy_from_slice(&bits(position));
        p.points[i][4..7].copy_from_slice(&bits([0.0, 0.0, 1.0]));
    }
    for (i, surface) in p.surfaces.iter_mut().enumerate() {
        surface[0] = 1;
        surface[1..6].copy_from_slice(&[i as u32 + 1, 0, 0, 0, 0]);
        surface[6..9].copy_from_slice(&bits([0.0, 0.0, 1.0]));
        surface[9..12].copy_from_slice(&bits([0.0, 0.0, i as f32 + 0.5]));
    }
    p
}

impl Input {
    fn from_packet(packet: &[u8]) -> Self {
        let mut at = 0;
        let mut take = |n: usize| {
            let words: Vec<u32> = packet[at..at + n * 4]
                .chunks_exact(4)
                .map(|w| u32::from_le_bytes(w.try_into().unwrap()))
                .collect();
            at += n * 4;
            words
        };
        let header = take(4);
        let root = take(16).try_into().unwrap();
        let scale = take(3).try_into().unwrap();
        let points = take(MAX * 7)
            .chunks_exact(7)
            .map(|w| w.try_into().unwrap())
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        let nodes = take(MAX * 16)
            .chunks_exact(16)
            .map(|w| w.try_into().unwrap())
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        let surfaces = take((MAX + 1) * 12)
            .chunks_exact(12)
            .map(|w| w.try_into().unwrap())
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        let tail = take(3);
        Self {
            count: header[0],
            physical: header[1],
            flags: header[2],
            available: header[3],
            root,
            scale,
            points,
            nodes,
            surfaces,
            mxcsr: tail[0],
            cell: tail[1],
            errno: tail[2],
        }
    }

    fn words(&self) -> Vec<u32> {
        let mut w = vec![self.count, self.physical, self.flags, self.available];
        w.extend(self.root);
        w.extend(self.scale);
        w.extend(self.points.iter().flatten().copied());
        w.extend(self.nodes.iter().flatten().copied());
        w.extend(self.surfaces.iter().flatten().copied());
        w.extend([self.mxcsr, self.cell, self.errno]);
        assert_eq!(w.len() * 4, REQUEST);
        w
    }
}

fn fp_words(stack: &X87Stack) -> [u32; 21] {
    let mut words = [0; 21];
    words[0] = u32::from(stack.status) | (u32::from(stack.tags) << 16);
    for (word, bytes) in words[1..]
        .iter_mut()
        .zip(stack.st.as_flattened().chunks_exact(4))
    {
        *word = u32::from_le_bytes(bytes.try_into().unwrap());
    }
    words
}

struct Fixture {
    p: Input,
    events: Vec<[u32; 40]>,
    query: usize,
}

impl Fixture {
    fn event(&mut self, kind: u32, a: u32, b: u32, stack: &X87Stack) -> &mut [u32; 40] {
        assert!(self.events.len() < EVENTS);
        let mut e = [0; 40];
        e[..3].copy_from_slice(&[kind, a, b]);
        e[19..].copy_from_slice(&fp_words(stack));
        self.events.push(e);
        self.events.last_mut().unwrap()
    }
}

impl SupportHost for Fixture {
    type Error = Infallible;

    fn query(
        &mut self,
        stack: &mut X87Stack,
        selector: u32,
        point: &[u32; 3],
        zero: u32,
        _request: &mut [u32; 8],
        reply: &mut SupportReply,
        _published: &[u32; 5],
    ) -> Result<u32, Self::Error> {
        let e = self.event(3, selector, zero, stack);
        e[3..6].copy_from_slice(point);
        if selector == 10 {
            return Ok(0);
        }
        assert_eq!(selector, 6);
        let s = self.p.surfaces[self.query];
        self.query += 1;
        if s[0] == 0 {
            return Ok(0);
        }
        reply.key.copy_from_slice(&s[1..6]);
        reply.hit = [Some(s[9]), Some(s[10]), Some(s[11])];
        reply.distance = Some(0);
        Ok(1)
    }

    fn scene_extent(
        &mut self,
        stack: &mut X87Stack,
        mode: u32,
        extent: &mut [u32; 4],
        _published: &[u32; 5],
    ) -> Result<u32, Self::Error> {
        self.event(4, mode, 0, stack);
        extent[3] = 0x7f80_0000;
        Ok(1)
    }
}

impl AlignmentHost for Fixture {
    type Matrix = usize;

    fn mesh_matrix_20(
        &mut self,
        selector: u32,
        stack: &mut X87Stack,
        _: &mut u32,
        _: &mut u32,
    ) -> Result<Option<usize>, Self::Error> {
        self.event(1, selector, 0, stack);
        Ok(Some(0))
    }

    fn node_matrix_10(
        &mut self,
        node: u32,
        selector: u32,
        stack: &mut X87Stack,
        _: &mut u32,
        _: &mut u32,
    ) -> Result<Option<usize>, Self::Error> {
        self.event(2, node, selector, stack);
        Ok(Some(node as usize + 1))
    }

    fn read_matrix(&self, matrix: usize) -> Result<[u32; 16], Self::Error> {
        Ok(if matrix == 0 {
            self.p.root
        } else {
            self.p.nodes[matrix - 1]
        })
    }

    fn point(&mut self, index: u32) -> Result<Option<CameraPoint>, Self::Error> {
        Ok(self.p.points.get(index as usize).map(|p| CameraPoint {
            node: p[0],
            position: p[1..4].try_into().unwrap(),
            direction: p[4..7].try_into().unwrap(),
        }))
    }

    fn surface_18(
        &mut self,
        key: &[u32; 5],
        selector: u32,
        stack: &mut X87Stack,
    ) -> Result<Option<AlignmentSurface>, Self::Error> {
        self.event(5, selector, 0, stack)[3..8].copy_from_slice(key);
        let s = self.p.surfaces[key[0] as usize - 1];
        Ok(Some(AlignmentSurface {
            normal: s[6..9].try_into().unwrap(),
            point: s[9..12].try_into().unwrap(),
        }))
    }

    fn publish_mesh_1c(
        &mut self,
        selector: u32,
        matrix: &[u32; 16],
        stack: &mut X87Stack,
        _: &mut u32,
        _: &mut u32,
    ) -> Result<(), Self::Error> {
        self.event(6, selector, 0, stack)[3..19].copy_from_slice(matrix);
        Ok(())
    }

    fn mesh_available_c(&mut self, stack: &mut X87Stack) -> Result<bool, Self::Error> {
        self.event(7, 0, 0, stack);
        Ok(self.p.available != 0)
    }

    fn notify_world_2c(&mut self, key: &[u32; 5], stack: &mut X87Stack) -> Result<(), Self::Error> {
        self.event(8, 0, 0, stack)[3..8].copy_from_slice(key);
        Ok(())
    }
}

fn run(p: Input) -> Vec<u32> {
    let mut group = SupportGroup::fallback_01220();
    group.words[1] = p.flags;
    group.members = (0..MAX)
        .map(|i| SupportMember {
            words: [i as u32, 0, 0, 0],
        })
        .collect();
    let support = SupportState {
        default_key: DEFAULT_KEY,
        contact_count: p.count,
        group_count: p.physical,
        physical_group_count: p.physical,
        groups: vec![group.clone()],
        fallback: group,
        references: Vec::new(),
        reference_count: 0,
        reference_capacity: 0,
        scale: p.scale,
    };
    let mut pose = PoseInterpolationState {
        flags: 0,
        old_pivot: [0; 3],
        new_pivot: [0; 3],
        relative: [0; 4],
        previous: [0; 4],
        current: [0; 4],
        prior: [0; 16],
        base: [0; 16],
        published: [0; 16],
    };
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = p.mxcsr;
    let mut cell = p.cell;
    let mut errno = p.errno;
    let mut host = Fixture {
        p,
        events: Vec::new(),
        query: 0,
    };
    align_owner_to_surface_18800(
        &support, &mut pose, &mut stack, &mut mxcsr, &mut cell, &mut errno, &mut host,
    )
    .unwrap();
    let mut out = vec![0; RESPONSE / 4];
    out[0] = host.events.len() as u32;
    for (dest, event) in out[1..1 + EVENTS * 40]
        .chunks_exact_mut(40)
        .zip(host.events)
    {
        dest.copy_from_slice(&event);
    }
    let at = 1 + EVENTS * 40;
    out[at..at + 16].copy_from_slice(&pose.prior);
    out[at + 16..at + 32].copy_from_slice(&pose.base);
    out[at + 32..at + 48].copy_from_slice(&pose.published);
    out[at + 48..at + 51].copy_from_slice(&[mxcsr, cell, errno]);
    out[at + 51..].copy_from_slice(&fp_words(&stack));
    out
}

fn cases() -> Vec<Input> {
    let mut cases = Vec::new();
    for flags in [0, 0x10, 0x20, 0x30, 0x40, 0x80, 0xc0, 0xf0] {
        for count in 0..=MAX as u32 {
            for available in [0, 1] {
                let mut p = sample();
                p.flags = flags;
                p.count = count;
                p.available = available;
                p.physical = count % 2;
                cases.push(p.clone());

                // A tilted owner and distinct node transforms exercise the
                // centroid pivot, inverse surface transform and all axes.
                p.root = [
                    0x3f5d_b3d7,
                    0,
                    0x3f00_0000,
                    0x3fa0_0000,
                    0,
                    ONE,
                    0,
                    0xc020_0000,
                    0xbf00_0000,
                    0,
                    0x3f5d_b3d7,
                    0x3f40_0000,
                    0,
                    0,
                    0,
                    ONE,
                ];
                p.scale = bits([1.25, 0.75, 1.5]);
                for i in 0..MAX {
                    p.nodes[i][3] = (i as f32 * 0.25).to_bits();
                    p.nodes[i][7] = (i as f32 * -0.5).to_bits();
                    p.nodes[i][11] = (i as f32 * 0.125).to_bits();
                }
                for (i, surface) in p.surfaces.iter_mut().enumerate() {
                    surface[6..9].copy_from_slice(&bits([0.6, 0.0, 0.8]));
                    surface[9..12].copy_from_slice(&bits([0.25 * i as f32, -0.5, i as f32 + 0.5]));
                }
                cases.push(p.clone());

                // Missing surfaces and a zero-Z normal retain the native
                // denominator and the initially zero normal/distance slots.
                p.surfaces[0][0] = 0;
                p.surfaces[1][6..9].copy_from_slice(&bits([1.0, 0.0, 0.0]));
                cases.push(p);
            }
        }
    }
    cases
}

#[test]
fn publication_and_receiver_order() {
    for p in cases() {
        let out = run(p.clone());
        let events = &out[1..1 + out[0] as usize * 40];
        assert_eq!(events[0], 1);
        let publish = events.chunks_exact(40).position(|e| e[0] == 6).unwrap();
        assert_eq!(events[(publish + 1) * 40], 7);
        assert_eq!(events.chunks_exact(40).any(|e| e[0] == 8), p.available != 0);
        let at = 1 + EVENTS * 40;
        assert_eq!(&out[at..at + 16], &out[at + 16..at + 32]);
        assert_eq!(&out[at..at + 16], &out[at + 32..at + 48]);
    }
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    use std::{path::PathBuf, process::Command};
    let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/control-pose-alignment.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
#[ignore = "requires the 32-bit control-pose-alignment.exe and GOG DLLs"]
fn native_vectors() {
    let cases = cases();
    let inputs: Vec<_> = cases
        .iter()
        .map(|p| {
            let mut bytes: Vec<_> = p.words().into_iter().flat_map(u32::to_le_bytes).collect();
            bytes.resize(REQUEST + RESPONSE, 0);
            bytes
        })
        .collect();
    let original = native(&inputs);
    let mut mismatches = 0;
    for ((p, _), (code, expected)) in cases.iter().zip(&inputs).zip(original) {
        assert_eq!(code, 0);
        let actual = run(p.clone());
        let expected: Vec<_> = expected[REQUEST..]
            .chunks_exact(4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
            .collect();
        let first = actual.iter().zip(&expected).position(|(a, b)| a != b);
        if let Some(i) = first {
            mismatches += 1;
            if mismatches <= 16 {
                let non_fp = actual
                    .iter()
                    .zip(&expected)
                    .enumerate()
                    .find(|(j, (a, b))| {
                        let j = *j;
                        let event_fp = j > 0 && j < 1 + EVENTS * 40 && (j - 1) % 40 >= 19;
                        let final_fp = j >= 1 + EVENTS * 40 + 51;
                        !event_fp && !final_fp && a != b
                    })
                    .map(|(j, _)| j);
                eprintln!(
                    "count={} flags={:x} available={} first={} {:08x}/{:08x}, nonfp={:?} {:?}",
                    p.count,
                    p.flags,
                    p.available,
                    i,
                    expected[i],
                    actual[i],
                    non_fp,
                    non_fp.map(|j| (expected[j], actual[j]))
                );
            }
        }
    }
    assert_eq!(mismatches, 0);
}

fn encode(p: Input) -> Vec<u8> {
    let mut bytes: Vec<_> = p.words().into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn run_packet(packet: &mut [u8]) -> u32 {
    let p = Input::from_packet(&packet[..REQUEST]);
    for (dst, word) in packet[REQUEST..].chunks_exact_mut(4).zip(run(p)) {
        dst.copy_from_slice(&word.to_le_bytes());
    }
    0
}

#[test]
#[ignore = "requires the 32-bit control-pose-alignment.exe and GOG DLLs"]
fn native_generated() {
    use crate::property;
    use proptest::{
        array::{uniform3, uniform4},
        prelude::*,
    };

    let coordinate = || (-32_i16..=32).prop_map(|v| (f32::from(v) * 0.125).to_bits());
    let normal = proptest::sample::select(vec![
        bits([0.0, 0.0, 1.0]),
        bits([0.6, 0.0, 0.8]),
        bits([0.2, 0.3, 0.9]),
        bits([0.0, 1.0, 0.0]),
        bits([-0.6, 0.0, 0.8]),
        bits([0.0, 0.0, 0.0]),
    ]);
    let strategy = (
        0u32..=MAX as u32,
        proptest::sample::select(vec![0, 0x10, 0x20, 0x30, 0x40, 0x80, 0xc0, 0xf0]),
        any::<bool>(),
        any::<bool>(),
        0u32..3,
        uniform3(coordinate()),
        uniform3(uniform3(coordinate())),
        uniform3(uniform3(coordinate())),
        uniform4((any::<bool>(), normal, uniform3(coordinate()))),
    )
        .prop_map(
            |(
                count,
                flags,
                physical,
                available,
                rotation,
                translation,
                points,
                nodes,
                surfaces,
            )| {
                let mut p = sample();
                p.count = count;
                p.flags = flags;
                p.physical = u32::from(physical);
                p.available = u32::from(available);
                if rotation == 1 {
                    p.root = [
                        0x3f5d_b3d7,
                        0,
                        0x3f00_0000,
                        0,
                        0,
                        ONE,
                        0,
                        0,
                        0xbf00_0000,
                        0,
                        0x3f5d_b3d7,
                        0,
                        0,
                        0,
                        0,
                        ONE,
                    ];
                } else if rotation == 2 {
                    p.root = [
                        ONE,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0xbf80_0000,
                        0,
                        0,
                        ONE,
                        0,
                        0,
                        0,
                        0,
                        0,
                        ONE,
                    ];
                }
                for i in 0..3 {
                    p.root[4 * i + 3] = translation[i];
                    p.scale[i] = [0x3f00_0000, ONE, 0x3fc0_0000][i];
                    for j in 0..3 {
                        p.points[i][j + 1] = points[i][j];
                        p.nodes[i][4 * j + 3] = nodes[i][j];
                    }
                }
                for (dst, (valid, normal, point)) in p.surfaces.iter_mut().zip(surfaces) {
                    dst[0] = u32::from(valid);
                    dst[6..9].copy_from_slice(&normal);
                    dst[9..12].copy_from_slice(&point);
                }
                p
            },
        );
    for seed in [property::seed(0x18800), property::seed(0x18801)] {
        property::compare(
            "Control.dll RVA 0x18800",
            seed,
            1024,
            strategy.clone(),
            encode,
            native,
            run_packet,
        );
    }
}

mod regression;
mod regression_seed100353;
