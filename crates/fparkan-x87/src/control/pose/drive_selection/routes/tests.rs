use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 324;
const RESPONSE: usize = 172;
const FP: usize = 228;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}
fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
fn put_words(bytes: &mut [u8], at: usize, values: &[u32]) {
    for (index, &value) in values.iter().enumerate() {
        put(bytes, at + index * 4, value);
    }
}
fn put_fp(bytes: &mut [u8], at: usize, stack: &X87Stack, mxcsr: u32) {
    put_words(
        bytes,
        at,
        &[
            0x007f,
            u32::from(stack.status),
            u32::from(stack.tags),
            mxcsr,
        ],
    );
    bytes[at + 16..at + 96].copy_from_slice(stack.st.as_flattened());
}
fn read_fp(bytes: &[u8], at: usize) -> (X87Stack, u32) {
    assert_eq!(word(bytes, at), 0x007f);
    let stack = X87Stack {
        status: word(bytes, at + 4).try_into().unwrap(),
        tags: word(bytes, at + 8).try_into().unwrap(),
        st: std::array::from_fn(|i| {
            bytes[at + 16 + i * 10..at + 26 + i * 10]
                .try_into()
                .unwrap()
        }),
    };
    (stack, word(bytes, at + 12))
}

#[derive(Clone, Debug)]
struct Case {
    count: u32,
    source: u32,
    destination: u32,
    incoming: [u32; 36],
    predecessors: [u32; 8],
    distances: [u32; 8],
    visited: [u8; 8],
    stack: X87Stack,
    mxcsr: u32,
}

impl Case {
    fn new(count: u32, source: u32, destination: u32) -> Self {
        Self {
            count,
            source,
            destination,
            incoming: [SENTINEL; 36],
            predecessors: std::array::from_fn(|i| 0xa0 + i as u32),
            distances: std::array::from_fn(|i| 0xb0 + i as u32),
            visited: std::array::from_fn(|i| 0xc0 + i as u8),
            stack: X87Stack::EMPTY,
            mxcsr: 0x1f80,
        }
    }

    fn packet(&self) -> Vec<u8> {
        let mut bytes = vec![0; REQUEST + RESPONSE];
        put_words(&mut bytes, 0, &[self.count, self.source, self.destination]);
        put_words(&mut bytes, 12, &self.incoming);
        put_words(&mut bytes, 156, &self.predecessors);
        put_words(&mut bytes, 188, &self.distances);
        bytes[220..228].copy_from_slice(&self.visited);
        put_fp(&mut bytes, FP, &self.stack, self.mxcsr);
        bytes
    }
}

fn rust_result(bytes: &mut [u8]) -> u32 {
    let incoming: [u32; 36] = std::array::from_fn(|i| word(bytes, 12 + i * 4));
    let mut predecessors: [u32; 8] = std::array::from_fn(|i| word(bytes, 156 + i * 4));
    let mut distances: [u32; 8] = std::array::from_fn(|i| word(bytes, 188 + i * 4));
    let mut visited: [u8; 8] = bytes[220..228].try_into().unwrap();
    let (mut stack, mxcsr) = read_fp(bytes, FP);
    solve_drive_route_19d0(
        &mut DriveRouteGraph {
            count: word(bytes, 0),
            incoming: &incoming,
            predecessors: &mut predecessors,
            distances: &mut distances,
            visited: &mut visited,
        },
        word(bytes, 4),
        word(bytes, 8),
        &mut stack,
    )
    .unwrap();
    put_words(bytes, REQUEST, &predecessors);
    put_words(bytes, REQUEST + 32, &distances);
    bytes[REQUEST + 64..REQUEST + 72].copy_from_slice(&visited);
    put(bytes, REQUEST + 72, 1);
    put_fp(bytes, REQUEST + 76, &stack, mxcsr);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_DRIVE_ROUTES_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-drive-selection/routes/control-drive-routes.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn three_states() -> Case {
    let mut case = Case::new(3, 0, 2);
    case.incoming[..9].copy_from_slice(&[
        0,
        0x4000_0000,
        0x4040_0000,
        0x4080_0000,
        0,
        0x3f80_0000,
        0x4120_0000,
        0x3f80_0000,
        0,
    ]);
    case
}

#[test]
fn three_state_route_keeps_the_cost_on_the_stack() {
    let mut bytes = three_states().packet();
    assert_eq!(rust_result(&mut bytes), 0);
    let expected_predecessors = [1, 2, 2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7];
    let expected_distances = [0x40a0_0000, 0x3f80_0000, 0, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7];
    for i in 0..8 {
        assert_eq!(word(&bytes, REQUEST + i * 4), expected_predecessors[i]);
        assert_eq!(word(&bytes, REQUEST + 32 + i * 4), expected_distances[i]);
    }
    assert_eq!(
        &bytes[REQUEST + 64..REQUEST + 72],
        &[1, 1, 1, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7]
    );
    let (mut stack, mxcsr) = read_fp(&bytes, REQUEST + 76);
    assert_eq!((stack.status, stack.tags, mxcsr), (0x3900, 0x3fff, 0x1f80));
    assert_eq!(stack.fstp_m32(), 0x40a0_0000);
}

#[test]
fn empty_graph_and_missing_storage_preserve_partial_work() {
    let mut predecessors = [0xa5; 2];
    let mut distances = [0xb5; 2];
    let mut visited = [0xc5; 2];
    let mut stack = X87Stack::EMPTY;
    let mut expected = stack;
    expected.fld_m32(SENTINEL);
    assert_eq!(
        solve_drive_route_19d0(
            &mut DriveRouteGraph {
                count: 0,
                incoming: &[],
                predecessors: &mut [],
                distances: &mut [],
                visited: &mut [],
            },
            u32::MAX,
            u32::MAX,
            &mut stack
        ),
        Ok(())
    );
    assert_eq!(stack, expected);
    stack = X87Stack::EMPTY;
    assert_eq!(
        solve_drive_route_19d0(
            &mut DriveRouteGraph {
                count: 2,
                incoming: &[0, 1, 0x4000_0000],
                predecessors: &mut predecessors,
                distances: &mut distances,
                visited: &mut visited,
            },
            0,
            1,
            &mut stack
        ),
        Err(DriveRouteError {
            rva: 0x19ef,
            kind: DriveRouteErrorKind::MissingIncoming { index: 3 },
        })
    );
    assert_eq!(predecessors, [1, 0xa5]);
    assert_eq!(distances, [0x4000_0000, 0xb5]);
    assert_eq!(visited, [0, 0xc5]);
    assert_eq!(stack, X87Stack::EMPTY);
    assert_eq!(
        solve_drive_route_19d0(
            &mut DriveRouteGraph {
                count: 2,
                incoming: &[0; 4],
                predecessors: &mut predecessors,
                distances: &mut distances,
                visited: &mut visited,
            },
            0,
            2,
            &mut stack
        ),
        Err(DriveRouteError {
            rva: 0x19ef,
            kind: DriveRouteErrorKind::InvalidDestination {
                destination: 2,
                count: 2
            },
        })
    );
}

fn stack_seed(seed: u8) -> X87Stack {
    let mut stack = X87Stack::EMPTY;
    match seed {
        0 => {}
        1 => stack.fld_m32(0x3fc0_0000),
        2 => {
            stack.fld_m32(0x8000_0000);
            stack.fld_m32(0x7fc0_1234);
        }
        3 => {
            stack.fld_m32(1);
            stack.fcomp_m32(0);
            stack.fld_m32(0x3f80_0000);
        }
        _ => unreachable!(),
    }
    stack
}

fn fixed_cases() -> Vec<Case> {
    let mut cases = vec![three_states()];
    let special = [
        0,
        0x8000_0000,
        1,
        0x8000_0001,
        0x007f_ffff,
        0x0080_0000,
        0x3f80_0000,
        0xbf80_0000,
        0x4974_2400,
        0x7f80_0000,
        0xff80_0000,
        0x7fc0_1234,
        0xffc0_1234,
        0x7f80_0001,
        0xff80_0001,
    ];
    for count in 0..=6 {
        for destination in 0..count.max(1) {
            for source in (0..count).chain([u32::MAX]) {
                for pattern in 0..4 {
                    let mut case = Case::new(
                        count,
                        source,
                        if count == 0 { u32::MAX } else { destination },
                    );
                    for row in 0..count as usize {
                        for column in 0..count as usize {
                            let index = row * count as usize + column;
                            case.incoming[index] = match pattern {
                                0 => {
                                    if row == column {
                                        0
                                    } else {
                                        SENTINEL
                                    }
                                }
                                1 => 0x3f80_0000,
                                2 => ((row as f32 - column as f32) * 0.5).to_bits(),
                                3 => {
                                    special[(index
                                        + destination as usize
                                        + source as usize % special.len())
                                        % special.len()]
                                }
                                _ => unreachable!(),
                            };
                        }
                    }
                    case.stack = stack_seed(((count + destination + pattern) % 4) as u8);
                    cases.push(case);
                }
            }
        }
    }
    cases
}

#[test]
#[ignore = "requires the x86 Control drive routes oracle and GOG DLLs"]
fn fixed_cases_match_original() {
    let inputs: Vec<_> = fixed_cases().iter().map(Case::packet).collect();
    for (i, (input, (returned, expected))) in inputs.iter().zip(original(&inputs)).enumerate() {
        let mut actual = input.clone();
        assert_eq!(rust_result(&mut actual), returned, "case {i}");
        assert_eq!(actual, expected, "case {i}");
    }
}

fn bits() -> impl Strategy<Value = u32> {
    prop_oneof![
        4 => prop::sample::select(vec![0, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff,
            0x0080_0000, 0x3f80_0000, 0xbf80_0000, SENTINEL, 0x7f80_0000,
            0xff80_0000, 0x7fc0_1234, 0xffc0_1234, 0x7f80_0001, 0xff80_0001]),
        4 => (-2048i32..=2048).prop_map(|v| ((v as f32) / 16.0).to_bits()),
        2 => any::<u32>(),
    ]
}

#[test]
#[ignore = "requires the x86 Control drive routes oracle and GOG DLLs"]
fn generated_cases_match_original() {
    let strategy = || {
        (
            0u32..=6,
            any::<u32>(),
            any::<u32>(),
            prop::collection::vec(bits(), 36),
            prop::collection::vec(any::<u32>(), 16),
            prop::collection::vec(any::<u8>(), 8),
            0u8..4,
            prop::sample::select(vec![0x1f80u32, 0x1fa2, 0x9f80]),
        )
    };
    for seed in [property::seed(0x19d0), property::seed(0x19d1)] {
        property::compare(
            "Control.dll RVA 0x19d0",
            seed,
            512,
            strategy(),
            |(count, source, destination, incoming, scratch, visited, fp, mxcsr)| {
                let mut case = Case::new(
                    count,
                    source,
                    if count == 0 {
                        destination
                    } else {
                        destination % count
                    },
                );
                case.incoming = incoming.try_into().unwrap();
                case.predecessors.copy_from_slice(&scratch[..8]);
                case.distances.copy_from_slice(&scratch[8..]);
                case.visited = visited.try_into().unwrap();
                case.stack = stack_seed(fp);
                case.mxcsr = mxcsr;
                case.packet()
            },
            original,
            rust_result,
        );
    }
}
