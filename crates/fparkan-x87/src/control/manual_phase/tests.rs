use super::*;

const REQUEST: usize = 13 * 4;
const RESPONSE: usize = 9 * 4;
const READY: u32 = 0x1ab2_c383;
const EC: u32 = 0x5656_5656;
const F0: u32 = 0x4142_4344;
const ERRNO: u32 = 0x1234_5678;

#[derive(Clone, Copy, Debug)]
struct Input {
    mode: u32,
    tag: u32,
    old: [u32; 3],
    requested: [u32; 3],
    accumulator: u32,
    ready: u32,
    ec: u32,
    f0: u32,
    errno: u32,
}

struct Fixed {
    name: &'static str,
    tag: u32,
    old: [u32; 3],
    requested: [u32; 3],
    accumulator: u32,
    expected: [u32; 9],
}

impl Fixed {
    fn input(&self) -> Input {
        Input {
            mode: 0,
            tag: self.tag,
            old: self.old,
            requested: self.requested,
            accumulator: self.accumulator,
            ready: READY,
            ec: EC,
            f0: F0,
            errno: ERRNO,
        }
    }
}

fn evaluate(input: Input) -> [u32; 9] {
    let mut phase = input.old;
    let mut accumulator = input.accumulator;
    let mut ready = input.ready as u8;
    let mut aim = TurretAimReset {
        ec: input.ec,
        f0: input.f0,
    };
    let mut errno = input.errno;
    let mut stack = X87Stack::EMPTY;
    if input.mode == 1 {
        reset_28b90(&mut aim);
    } else {
        let target = match input.tag {
            1 => ManualPhaseTarget::Turret {
                phase: &mut phase,
                ready: &mut ready,
                accumulator: &mut accumulator,
                aim: &mut aim,
            },
            4 => ManualPhaseTarget::View {
                phase: &mut phase,
                ready: &mut ready,
            },
            _ => ManualPhaseTarget::Unsupported,
        };
        write_phase_2eb70(target, input.requested, &mut stack, &mut errno);
    }
    [
        phase[0],
        phase[1],
        phase[2],
        accumulator,
        (input.ready & 0xffff_ff00) | u32::from(ready),
        aim.ec,
        aim.f0,
        errno,
        0x007f_0000 | u32::from(stack.status),
    ]
}

fn packet(input: Input) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(REQUEST + RESPONSE);
    for word in [input.mode, input.tag]
        .into_iter()
        .chain(input.old)
        .chain(input.requested)
        .chain([
            input.accumulator,
            input.ready,
            input.ec,
            input.f0,
            input.errno,
        ])
    {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    assert_eq!(bytes.len(), REQUEST);
    bytes.resize(REQUEST + RESPONSE, 0xa5);
    bytes
}

fn word(bytes: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(bytes[4 * index..4 * index + 4].try_into().unwrap())
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let input = Input {
        mode: word(bytes, 0),
        tag: word(bytes, 1),
        old: std::array::from_fn(|i| word(bytes, 2 + i)),
        requested: std::array::from_fn(|i| word(bytes, 5 + i)),
        accumulator: word(bytes, 8),
        ready: word(bytes, 9),
        ec: word(bytes, 10),
        f0: word(bytes, 11),
        errno: word(bytes, 12),
    };
    for (chunk, value) in bytes[REQUEST..].chunks_exact_mut(4).zip(evaluate(input)) {
        chunk.copy_from_slice(&value.to_le_bytes());
    }
    0
}

#[test]
fn captured_manual_phase_vectors() {
    for case in FIXED {
        assert_eq!(evaluate(case.input()), case.expected, "{}", case.name);
    }
    let reset = Input {
        mode: 1,
        ..FIXED[0].input()
    };
    assert_eq!(
        evaluate(reset),
        [
            reset.old[0],
            reset.old[1],
            reset.old[2],
            reset.accumulator,
            READY,
            3,
            0,
            ERRNO,
            0x007f_0000,
        ]
    );
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    use std::path::PathBuf;
    use std::process::Command;
    let executable = std::env::var_os("FPARKAN_MANUAL_PHASE_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/warbot-turret/control-manual-phase.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(executable);
    command.arg(root.join("Control.dll"));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
#[ignore = "requires GOG Control.dll and the standalone x86 manual phase oracle"]
fn fixed_matches_original() {
    let mut cases: Vec<_> = FIXED.iter().map(|case| case.input()).collect();
    cases.push(Input {
        mode: 1,
        ..cases[0]
    });
    let inputs: Vec<_> = cases.into_iter().map(packet).collect();
    for (i, (input, (code, expected))) in inputs.iter().zip(native(&inputs)).enumerate() {
        let mut actual = input.clone();
        assert_eq!(run_packet(&mut actual), code);
        assert_eq!(actual, expected, "case {i}");
    }
}

#[test]
#[ignore = "requires GOG Control.dll and the standalone x86 manual phase oracle"]
fn signed_specials_match_original() {
    let words = [
        0,
        0x8000_0000,
        1,
        0x8000_0001,
        0x0080_0000,
        0x8080_0000,
        0xbe80_0000,
        0xbf80_0000,
        0xff7f_ffff,
        0xff80_0000,
        0xffc0_2345,
        0xff80_2345,
        0x7f80_0000,
        0x7fc0_5678,
        0x7f80_5678,
    ];
    let mut inputs = Vec::new();
    for tag in [1, 4] {
        for old in words {
            for requested in words {
                for accumulator in [0xbe00_0000, 0x8000_0000, 0xff80_0000, 0xff80_2345] {
                    for y in [0x3f00_0000, 0x3e80_0000] {
                        inputs.push(packet(Input {
                            tag,
                            old: [old, 0x3f00_0000, 0],
                            requested: [requested, y, 0],
                            accumulator,
                            ..FIXED[0].input()
                        }));
                    }
                }
            }
        }
    }
    for (i, (input, (code, expected))) in inputs.iter().zip(native(&inputs)).enumerate() {
        let mut actual = input.clone();
        assert_eq!(run_packet(&mut actual), code);
        assert_eq!(actual, expected, "signed case {i}, input {input:02x?}");
    }
}

#[test]
#[ignore = "requires GOG Control.dll and the standalone x86 manual phase oracle"]
fn generated_matches_original() {
    use crate::property;
    use proptest::prelude::*;
    let scalar = || {
        prop_oneof![
            3 => any::<u32>(),
            3 => any::<u32>().prop_map(|v| (v & 0x807f_ffff) | 0x3f00_0000),
            5 => proptest::sample::select(vec![
                0, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff, 0x0080_0000,
                0x3e80_0000, 0x3f00_0000, 0x3f40_0000, 0x3f80_0000,
                0x7f7f_ffff, 0xff7f_ffff, 0x7f80_0000, 0xff80_0000,
                0x7fc0_2345, 0xffc0_5678, 0x7f80_2345, 0xff80_5678,
            ]),
        ]
    };
    let triplet = || proptest::array::uniform3(scalar());
    property::compare(
        "Control.dll RVA 0x2eb70 + 0x28b90",
        property::seed(0x2eb70),
        1024,
        (
            proptest::sample::select(vec![1u32, 1, 1, 4, 4, 2, 0, u32::MAX]),
            0u32..8,
            triplet(),
            triplet(),
            scalar(),
            any::<u32>(),
            any::<u32>(),
            any::<u32>(),
            any::<u32>(),
        ),
        |(tag, pattern, old, mut requested, accumulator, ready, ec, f0, errno)| {
            match pattern {
                0 => requested = old,
                1 => {
                    requested[1] = old[1];
                    requested[2] = old[2];
                }
                2 => {
                    requested[0] = old[0];
                    requested[2] = old[2];
                }
                3 => {
                    requested[0] = old[0];
                    requested[1] = old[1];
                }
                4 => {
                    requested[0] = 0x7fc0_2345;
                    requested[2] = old[2];
                }
                5 => {
                    requested[0] = 0x7f80_2345;
                    requested[1] = old[1];
                }
                _ => {}
            }
            packet(Input {
                mode: u32::from(pattern == 7),
                tag,
                old,
                requested,
                accumulator,
                ready,
                ec,
                f0,
                errno,
            })
        },
        native,
        run_packet,
    );
}

// Raw words transcribed from the 21 native 0x2eb70 cases.
const FIXED: &[Fixed] = &[
    Fixed {
        name: "turret-unchanged",
        tag: 1,
        old: [0x3f000000, 0x3de38e39, 0x00000000],
        requested: [0x3f000000, 0x3de38e39, 0x00000000],
        accumulator: 0x3f000000,
        expected: [
            0x3f000000, 0x3de38e39, 0x00000000, 0x3f000000, 0x1ab2c383, 0x56565656, 0x41424344,
            0x12345678, 0x007f4000,
        ],
    },
    Fixed {
        name: "turret-x-advance",
        tag: 1,
        old: [0x3f000000, 0x3de38e39, 0x00000000],
        requested: [0x3f400000, 0x3de38e39, 0x00000000],
        accumulator: 0x3e000000,
        expected: [
            0x3f400000, 0x3de38e39, 0x00000000, 0x3ec00000, 0x1ab2c300, 0x00000003, 0x00000000,
            0x12345678, 0x007f0120,
        ],
    },
    Fixed {
        name: "turret-x-intermediate-precision",
        tag: 1,
        old: [0x3f727049, 0x3de38e39, 0x00000000],
        requested: [0x3dafeed2, 0x3de38e39, 0x00000000],
        accumulator: 0x3f75b03a,
        expected: [
            0x3dafeed2, 0x3de38e39, 0x00000000, 0x3dc9ee58, 0x1ab2c300, 0x00000003, 0x00000000,
            0x12345678, 0x007f0120,
        ],
    },
    Fixed {
        name: "turret-x-wrap-upper",
        tag: 1,
        old: [0x3f000000, 0x3de38e39, 0x00000000],
        requested: [0x3f400000, 0x3de38e39, 0x00000000],
        accumulator: 0x3f600000,
        expected: [
            0x3f400000, 0x3de38e39, 0x00000000, 0x3e000000, 0x1ab2c300, 0x00000003, 0x00000000,
            0x12345678, 0x007f0120,
        ],
    },
    Fixed {
        name: "turret-x-wrap-lower",
        tag: 1,
        old: [0x3f000000, 0x3de38e39, 0x00000000],
        requested: [0x3e800000, 0x3de38e39, 0x00000000],
        accumulator: 0x3e000000,
        expected: [
            0x3e800000, 0x3de38e39, 0x00000000, 0x3f600000, 0x1ab2c300, 0x00000003, 0x00000000,
            0x12345678, 0x007f0120,
        ],
    },
    Fixed {
        name: "turret-x-exact-upper",
        tag: 1,
        old: [0x3f000000, 0x3de38e39, 0x00000000],
        requested: [0x3f400000, 0x3de38e39, 0x00000000],
        accumulator: 0x3f400000,
        expected: [
            0x3f400000, 0x3de38e39, 0x00000000, 0x00000000, 0x1ab2c300, 0x00000003, 0x00000000,
            0x12345678, 0x007f4000,
        ],
    },
    Fixed {
        name: "turret-x-exact-lower",
        tag: 1,
        old: [0x3f000000, 0x3de38e39, 0x00000000],
        requested: [0x3e800000, 0x3de38e39, 0x00000000],
        accumulator: 0x3e800000,
        expected: [
            0x3e800000, 0x3de38e39, 0x00000000, 0x00000000, 0x1ab2c300, 0x00000003, 0x00000000,
            0x12345678, 0x007f4000,
        ],
    },
    Fixed {
        name: "turret-y-only",
        tag: 1,
        old: [0x3f000000, 0x3de38e39, 0x00000000],
        requested: [0x3f000000, 0x3e800000, 0x00000000],
        accumulator: 0x3e000000,
        expected: [
            0x3f000000, 0x3e800000, 0x00000000, 0x3e000000, 0x1ab2c300, 0x00000003, 0x00000000,
            0x12345678, 0x007f0120,
        ],
    },
    Fixed {
        name: "turret-z-only",
        tag: 1,
        old: [0x3f000000, 0x3de38e39, 0x00000000],
        requested: [0x3f000000, 0x3de38e39, 0x3e800000],
        accumulator: 0x3e000000,
        expected: [
            0x3f000000, 0x3de38e39, 0x3e800000, 0x3e000000, 0x1ab2c300, 0x00000003, 0x00000000,
            0x12345678, 0x007f0120,
        ],
    },
    Fixed {
        name: "turret-x-unordered-alone",
        tag: 1,
        old: [0x3f000000, 0x3de38e39, 0x00000000],
        requested: [0x7fc02345, 0x3de38e39, 0x00000000],
        accumulator: 0x3e000000,
        expected: [
            0x3f000000, 0x3de38e39, 0x00000000, 0x3e000000, 0x1ab2c383, 0x56565656, 0x41424344,
            0x12345678, 0x007f4001,
        ],
    },
    Fixed {
        name: "turret-x-unordered-with-y",
        tag: 1,
        old: [0x3f000000, 0x3de38e39, 0x00000000],
        requested: [0x7fc02345, 0x3e800000, 0x00000000],
        accumulator: 0x3e000000,
        expected: [
            0x7fc02345, 0x3e800000, 0x00000000, 0x7fc02345, 0x1ab2c300, 0x00000003, 0x00000000,
            0x00000021, 0x007f0101,
        ],
    },
    Fixed {
        name: "turret-x-signalling-with-y",
        tag: 1,
        old: [0x3f000000, 0x3de38e39, 0x00000000],
        requested: [0x7f802345, 0x3e800000, 0x00000000],
        accumulator: 0x3e000000,
        expected: [
            0x7f802345, 0x3e800000, 0x00000000, 0x7fc02345, 0x1ab2c300, 0x00000003, 0x00000000,
            0x00000021, 0x007f0101,
        ],
    },
    Fixed {
        name: "turret-y-unordered-with-x",
        tag: 1,
        old: [0x3f000000, 0x3de38e39, 0x00000000],
        requested: [0x3f400000, 0x7fc02345, 0x00000000],
        accumulator: 0x3e000000,
        expected: [
            0x3f400000, 0x7fc02345, 0x00000000, 0x3ec00000, 0x1ab2c300, 0x00000003, 0x00000000,
            0x12345678, 0x007f0120,
        ],
    },
    Fixed {
        name: "turret-signed-zero-equal",
        tag: 1,
        old: [0x00000000, 0x3de38e39, 0x00000000],
        requested: [0x80000000, 0x3de38e39, 0x80000000],
        accumulator: 0x3e000000,
        expected: [
            0x00000000, 0x3de38e39, 0x00000000, 0x3e000000, 0x1ab2c383, 0x56565656, 0x41424344,
            0x12345678, 0x007f4000,
        ],
    },
    Fixed {
        name: "turret-signed-zero-with-y",
        tag: 1,
        old: [0x00000000, 0x3de38e39, 0x00000000],
        requested: [0x80000000, 0x3e800000, 0x80000000],
        accumulator: 0x3e000000,
        expected: [
            0x80000000, 0x3e800000, 0x80000000, 0x3e000000, 0x1ab2c300, 0x00000003, 0x00000000,
            0x12345678, 0x007f0120,
        ],
    },
    Fixed {
        name: "camera-unchanged",
        tag: 4,
        old: [0x3f000000, 0x3f000000, 0x00000000],
        requested: [0x3f000000, 0x3f000000, 0x00000000],
        accumulator: 0x3f000000,
        expected: [
            0x3f000000, 0x3f000000, 0x00000000, 0x3f000000, 0x1ab2c383, 0x56565656, 0x41424344,
            0x12345678, 0x007f4000,
        ],
    },
    Fixed {
        name: "camera-x-only",
        tag: 4,
        old: [0x3f000000, 0x3f000000, 0x00000000],
        requested: [0x3f400000, 0x3f000000, 0x00000000],
        accumulator: 0x3f000000,
        expected: [
            0x3f400000, 0x3f000000, 0x00000000, 0x3f000000, 0x1ab2c300, 0x56565656, 0x41424344,
            0x12345678, 0x007f0100,
        ],
    },
    Fixed {
        name: "camera-y-only",
        tag: 4,
        old: [0x3f000000, 0x3f000000, 0x00000000],
        requested: [0x3f000000, 0x3e800000, 0x00000000],
        accumulator: 0x3f000000,
        expected: [
            0x3f000000, 0x3e800000, 0x00000000, 0x3f000000, 0x1ab2c300, 0x56565656, 0x41424344,
            0x12345678, 0x007f0000,
        ],
    },
    Fixed {
        name: "camera-z-only",
        tag: 4,
        old: [0x3f000000, 0x3f000000, 0x00000000],
        requested: [0x3f000000, 0x3f000000, 0xbe800000],
        accumulator: 0x3f000000,
        expected: [
            0x3f000000, 0x3f000000, 0xbe800000, 0x3f000000, 0x1ab2c300, 0x56565656, 0x41424344,
            0x12345678, 0x007f0000,
        ],
    },
    Fixed {
        name: "camera-unordered-with-y",
        tag: 4,
        old: [0x3f000000, 0x3f000000, 0x00000000],
        requested: [0x7f802345, 0x3e800000, 0x00000000],
        accumulator: 0x3f000000,
        expected: [
            0x7f802345, 0x3e800000, 0x00000000, 0x3f000000, 0x1ab2c300, 0x56565656, 0x41424344,
            0x12345678, 0x007f0001,
        ],
    },
    Fixed {
        name: "unsupported",
        tag: 2,
        old: [0x3f000000, 0x3de38e39, 0x00000000],
        requested: [0x3f400000, 0x3e800000, 0x00000000],
        accumulator: 0x3f000000,
        expected: [
            0x3f000000, 0x3de38e39, 0x00000000, 0x3f000000, 0x1ab2c383, 0x56565656, 0x41424344,
            0x12345678, 0x007f0000,
        ],
    },
];
