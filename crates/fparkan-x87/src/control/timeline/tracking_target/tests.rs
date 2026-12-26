use super::*;
use crate::control::camera::points::{
    evaluate_point_1b4f0, CameraPoint, PointArithmetic, PointError, PointOutputs,
};

mod recorded;

const OWN: u32 = 0x1300_0006;
const TARGET: u32 = 0x1300_0000;
const MISSING: u32 = 0x1300_1234;
const REQUEST: usize = 36 * 4;
const RESPONSE: usize = 140 * 4;
const ONE: u32 = 0x3f80_0000;

struct Host {
    input: [u32; 36],
    part_queries: u32,
    events: Vec<[u32; 9]>,
    mxcsr: u32,
}

impl TrackingTargetHost for Host {
    type Object = u32;
    type Position = ();
    type Parts = u32;
    type Motion = ();
    type Error = PointError;

    fn owner_identity(&mut self, _: &mut X87Stack) -> Result<u32, Self::Error> {
        self.events.push([1, OWN, 0, 0, 0, 0, 0, 0, 0]);
        Ok(OWN)
    }

    fn lookup(&mut self, id: u32, _: &mut X87Stack) -> Result<Option<u32>, Self::Error> {
        let hit = id == TARGET;
        self.events.push([2, id, u32::from(hit), 0, 0, 0, 0, 0, 0]);
        Ok(hit.then_some(TARGET))
    }

    fn query_position(
        &mut self,
        object: u32,
        _: &mut X87Stack,
    ) -> Result<InterfaceReply<()>, Self::Error> {
        let (reported, present) = (self.input[8], self.input[9]);
        self.events
            .push([3, object, 0x20, reported, present, 0, 0, 0, 0]);
        Ok(InterfaceReply {
            reported: reported != 0,
            pointer: (present != 0).then_some(()),
        })
    }

    fn read_position(
        &mut self,
        _: (),
        key: [u32; 2],
        descriptor: PositionDescriptor,
        _: &mut X87Stack,
    ) -> Result<[u32; 3], Self::Error> {
        let v: [u32; 3] = self.input[10..13].try_into().unwrap();
        self.events.push([
            4,
            key[0],
            key[1],
            u32::from(descriptor == PositionDescriptor::Part),
            2,
            v[0],
            v[1],
            v[2],
            0,
        ]);
        Ok(v)
    }

    fn world_translation(
        &mut self,
        object: u32,
        selector: u32,
        _: &mut X87Stack,
    ) -> Result<[u32; 3], Self::Error> {
        assert_eq!(object, TARGET);
        let v: [u32; 3] = self.input[13..16].try_into().unwrap();
        self.events
            .push([5, selector, v[0], v[1], v[2], 0, 0, 0, 0]);
        Ok(v)
    }

    fn query_parts(
        &mut self,
        object: u32,
        _: &mut X87Stack,
    ) -> Result<InterfaceReply<u32>, Self::Error> {
        let second = self.part_queries != 0;
        self.part_queries += 1;
        let (reported, present) = if second {
            (self.input[19], self.input[20])
        } else {
            (self.input[16], self.input[17])
        };
        self.events
            .push([3, object, 0x16, reported, present, 0, 0, 0, 0]);
        Ok(InterfaceReply {
            reported: reported != 0,
            pointer: (present != 0).then_some(if second { 2 } else { 1 }),
        })
    }

    fn part_kind(&mut self, parts: u32, _: &mut X87Stack) -> Result<u32, Self::Error> {
        assert_eq!(parts, 1);
        let value = self.input[18];
        self.events.push([6, value, 0, 0, 0, 0, 0, 0, 0]);
        Ok(value)
    }

    fn part_sample(
        &mut self,
        parts: u32,
        part: u32,
        selector: u32,
        _: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        assert_eq!(parts, 2);
        let value = self.input[21];
        self.events.push([7, part, selector, value, 0, 0, 0, 0, 0]);
        Ok(value)
    }

    fn query_motion(
        &mut self,
        object: u32,
        _: &mut X87Stack,
    ) -> Result<InterfaceReply<()>, Self::Error> {
        let (reported, present) = (self.input[22], self.input[23]);
        self.events
            .push([3, object, 0x0a, reported, present, 0, 0, 0, 0]);
        Ok(InterfaceReply {
            reported: reported != 0,
            pointer: (present != 0).then_some(()),
        })
    }

    fn velocity(
        &mut self,
        _: (),
        selector: u32,
        _: &mut X87Stack,
    ) -> Result<[u32; 3], Self::Error> {
        let v: [u32; 3] = self.input[24..27].try_into().unwrap();
        self.events
            .push([8, selector, v[0], v[1], v[2], 0, 0, 0, 0]);
        Ok(v)
    }

    fn cpt_origin(
        &mut self,
        index: u32,
        mode: u32,
        stack: &mut X87Stack,
    ) -> Result<[u32; 3], Self::Error> {
        let mut memory = [0u8; 76];
        let matrix = [
            ONE,
            0,
            0,
            self.input[31],
            0,
            ONE,
            0,
            self.input[32],
            0,
            0,
            ONE,
            self.input[33],
            0,
            0,
            0,
            ONE,
        ];
        for (bytes, word) in memory[..64].chunks_exact_mut(4).zip(matrix) {
            bytes.copy_from_slice(&word.to_le_bytes());
        }
        let events = &mut self.events;
        evaluate_point_1b4f0(
            CameraPoint {
                node: 9 + index,
                position: [0; 3],
                direction: [ONE, 0, 0],
            },
            [ONE; 3],
            mode,
            PointOutputs {
                position: Some(64),
                direction: None,
            },
            &mut memory,
            PointArithmetic {
                stack,
                mxcsr: &mut self.mxcsr,
            },
            |node, mode, _, _, _| {
                events.push([9, node - 9, mode, node, 0, 0, 0, 0, 0]);
                Some(0)
            },
        )?;
        Ok(std::array::from_fn(|i| {
            u32::from_le_bytes(memory[64 + 4 * i..68 + 4 * i].try_into().unwrap())
        }))
    }
}

fn evaluate(input: [u32; 36]) -> [u32; 140] {
    assert!(input[0] <= 1 && matches!(input[1], 0 | OWN | TARGET | MISSING));
    assert!(input[30] <= 2 && input[34] <= 1);
    for i in [8, 9, 16, 17, 19, 20, 22, 23] {
        assert!(input[i] <= 1);
    }
    assert!(input[8] <= input[9] && input[16] <= input[17] && input[22] <= input[23]);
    let initial = [input[5], input[6], input[7]];
    let mut state = TrackingTargetState {
        target_id: input[1],
        part: input[2],
        position: initial,
        speed: input[3],
        validity: input[4],
    };
    let owner = TrackingOwnerMotion {
        velocity: [input[27], input[28], input[29]],
        cpt_index: input[30],
    };
    let mut host = Host {
        input,
        part_queries: 0,
        events: Vec::new(),
        mxcsr: 0x1f80,
    };
    let mut stack = X87Stack::EMPTY;
    if input[34] != 0 {
        stack.fld_m32(input[35]);
    }
    let mut destination = initial;
    let result = if input[0] == 0 {
        locate_28c40(&state, &mut destination, &mut host, &mut stack)
            .unwrap()
            .is_some()
    } else {
        let result = track_28640(&mut state, &owner, &mut host, &mut stack).unwrap();
        destination = state.position;
        result
    };
    let mut output = [0; 140];
    output[0] = u32::from(result);
    output[1] = state.target_id;
    output[2] = state.part;
    output[3..6].copy_from_slice(&destination);
    output[6] = state.validity;
    output[7] = state.speed;
    output[8] = 0x007f_0000 | u32::from(stack.status);
    output[9] = u32::from(stack.tags);
    for (word, bytes) in output[10..30].iter_mut().zip(
        stack
            .st
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .chunks_exact(4),
    ) {
        *word = u32::from_le_bytes(bytes.try_into().unwrap());
    }
    output[30] = host.mxcsr;
    assert!(host.events.len() <= 12);
    output[31] = host.events.len() as u32;
    for (chunk, event) in output[32..].chunks_exact_mut(9).zip(host.events) {
        chunk.copy_from_slice(&event);
    }
    output
}

fn packet(input: [u32; 36]) -> Vec<u8> {
    let mut bytes: Vec<_> = input.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let input =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap()));
    for (chunk, word) in bytes[REQUEST..].chunks_exact_mut(4).zip(evaluate(input)) {
        chunk.copy_from_slice(&word.to_le_bytes());
    }
    0
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    use std::{path::PathBuf, process::Command};
    let exe = std::env::var_os("FPARKAN_CONTROL_TRACKING_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control_tracking_target.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

const fn input(changes: &[(usize, u32)]) -> [u32; 36] {
    let mut p = [0; 36];
    p[0] = 1;
    p[1] = TARGET;
    p[2] = 7;
    p[3] = 0x4120_0000;
    p[4] = 0x8765_4321;
    p[5] = 0x3e80_0000;
    p[6] = 0x3e00_0000;
    p[7] = ONE;
    p[10] = 0x4080_0000;
    p[11] = 0x4040_0000;
    p[12] = 0x4000_0000;
    p[13] = 0x4040_0000;
    p[14] = 0xc080_0000;
    p[15] = 0x8000_0000;
    p[16] = 1;
    p[17] = 1;
    p[18] = 3;
    p[19] = 1;
    p[20] = 1;
    p[21] = ONE;
    p[22] = 1;
    p[23] = 1;
    p[24] = 0x4000_0000;
    p[25] = 0x4080_0000;
    p[26] = 0x3f00_0000;
    p[30] = 2;
    let mut i = 0;
    while i < changes.len() {
        p[changes[i].0] = changes[i].1;
        i += 1;
    }
    p
}

const CASES: &[(&str, &[(usize, u32)])] = &[
    ("zero", &[(1, 0)]),
    ("self", &[(1, OWN)]),
    ("missing", &[(1, MISSING)]),
    ("no-parts", &[(16, 0), (17, 0), (19, 0), (20, 0), (3, 0)]),
    ("kind-fffe", &[(18, 0x1234_fffe)]),
    ("part-sentinel-fe", &[(2, 0xffff_fffe), (3, 0)]),
    ("part-sentinel-ff", &[(2, u32::MAX), (3, 0)]),
    ("part-zero", &[(21, 0)]),
    ("part-negative-zero", &[(21, 0x8000_0000)]),
    ("part-negative", &[(21, 0xbf80_0000)]),
    ("part-qnan", &[(21, 0x7fc0_2143)]),
    ("part-snan", &[(21, 0x7f80_2143)]),
    ("second-false-pointer", &[(19, 0), (20, 1), (21, 0)]),
    ("second-true-null", &[(19, 1), (20, 0)]),
    ("first-false-pointer", &[(16, 0), (17, 1), (18, 0xfffe)]),
    ("position", &[(8, 1), (9, 1), (3, 0)]),
    (
        "position-sentinel-fe",
        &[(8, 1), (9, 1), (2, 0xffff_fffe), (3, 0)],
    ),
    (
        "position-sentinel-ff",
        &[(8, 1), (9, 1), (2, u32::MAX), (3, 0)],
    ),
    ("position-false-pointer", &[(8, 0), (9, 1), (3, 0)]),
    ("stationary", &[(22, 0), (23, 0)]),
    ("moving", &[]),
    (
        "fleeing",
        &[
            (3, 0x4080_0000),
            (24, 0x40e0_0000),
            (25, 0xbf80_0000),
            (26, 0),
        ],
    ),
    (
        "approaching",
        &[
            (3, 0x4080_0000),
            (24, 0xc040_0000),
            (25, 0x4080_0000),
            (26, 0),
        ],
    ),
    (
        "equal-speed-fleeing",
        &[
            (3, 0x40a0_0000),
            (24, 0x4040_0000),
            (25, 0xc080_0000),
            (26, 0),
        ],
    ),
    (
        "equal-speed-approaching",
        &[
            (3, 0x40a0_0000),
            (24, 0xc040_0000),
            (25, 0x4080_0000),
            (26, 0),
        ],
    ),
    (
        "tangent-out",
        &[
            (3, 0x40a0_0000),
            (24, 0x40e0_0000),
            (25, 0xbf80_0000),
            (26, 0),
        ],
    ),
    (
        "tangent-in",
        &[(3, 0x40a0_0000), (24, ONE), (25, 0x40e0_0000), (26, 0)],
    ),
    ("negative-speed", &[(3, 0xc120_0000)]),
    ("zero-speed", &[(3, 0)]),
    ("negative-zero-speed", &[(3, 0x8000_0000)]),
    ("nan-speed", &[(3, 0x7fc0_2143)]),
    ("snan-speed", &[(3, 0x7f80_2143)]),
    (
        "owner-velocity",
        &[(27, 0x3f80_0000), (28, 0xbf80_0000), (29, 0x3f00_0000)],
    ),
    (
        "nonzero-origin",
        &[(31, 0x3f80_0000), (32, 0x4000_0000), (33, 0x4040_0000)],
    ),
    ("location-miss", &[(0, 0), (1, MISSING)]),
    ("location-zero", &[(0, 0), (1, 0)]),
    ("location-world", &[(0, 0)]),
    ("location-position", &[(0, 0), (8, 1), (9, 1)]),
    (
        "location-sentinel",
        &[(0, 0), (8, 1), (9, 1), (2, u32::MAX)],
    ),
    (
        "location-snan-world",
        &[(0, 0), (13, 0x7f80_1234), (14, 0x8000_0000)],
    ),
    (
        "location-snan-position",
        &[(0, 0), (8, 1), (9, 1), (10, 0x7f80_1234)],
    ),
    ("seeded", &[(34, 1), (35, 0xbf40_0000)]),
];

#[test]
#[ignore = "requires the GOG Control.dll, AniMesh.dll and standalone x86 oracle"]
fn fixed_matches_original() {
    let inputs: Vec<_> = CASES
        .iter()
        .map(|(_, changes)| packet(input(changes)))
        .collect();
    for ((name, _), (input, (code, expected))) in
        CASES.iter().zip(inputs.iter().zip(native(&inputs)))
    {
        let mut actual = input.clone();
        assert_eq!(run_packet(&mut actual), code, "{name}");
        if actual != expected {
            let a: Vec<_> = actual[REQUEST..]
                .chunks_exact(4)
                .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
                .collect();
            let b: Vec<_> = expected[REQUEST..]
                .chunks_exact(4)
                .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
                .collect();
            let diff: Vec<_> = a
                .iter()
                .zip(&b)
                .enumerate()
                .filter(|(_, (a, b))| a != b)
                .collect();
            panic!("{name}: differing output words {diff:08x?}");
        }
    }
}

fn scalar_bits() -> impl proptest::strategy::Strategy<Value = u32> {
    use proptest::prelude::*;
    prop_oneof![
        3 => any::<u32>(),
        4 => proptest::sample::select(vec![
            0, 0x8000_0000, ONE, 0xbf80_0000, 0x3f00_0000, 0x4000_0000,
            0x7f80_0000, 0xff80_0000, 0x7fc0_2143, 0x7f80_2143, 1, 0x807f_ffff,
        ]),
        5 => (-32.0_f32..32.0).prop_map(f32::to_bits),
    ]
}

#[test]
#[ignore = "requires GOG Control.dll, AniMesh.dll and the x86 tracking oracle"]
fn generated_matches_original() {
    use crate::property;
    use proptest::prelude::*;

    let strategy =
        (any::<u32>(), proptest::collection::vec(scalar_bits(), 36)).prop_map(|(flags, words)| {
            let mut p: [u32; 36] = words.try_into().unwrap();
            p[0] = flags & 1;
            p[1] = match (flags >> 1) & 7 {
                0 => 0,
                1 => OWN,
                2 => MISSING,
                _ => TARGET,
            };
            p[2] = match (flags >> 4) & 3 {
                0 => 0xffff_fffe,
                1 => u32::MAX,
                _ => p[2],
            };
            for (at, shift) in [(8, 6), (16, 8), (22, 12)] {
                p[at] = (flags >> shift) & 1;
                p[at + 1] = p[at] | ((flags >> (shift + 1)) & 1);
            }
            p[19] = (flags >> 10) & 1;
            p[20] = (flags >> 11) & 1;
            p[30] %= 3;
            p[34] = (flags >> 14) & 1;
            p
        });
    property::compare(
        "Control.dll RVA 0x28c40 + 0x28640",
        property::seed(0x28640),
        1024,
        strategy,
        packet,
        native,
        run_packet,
    );
}
