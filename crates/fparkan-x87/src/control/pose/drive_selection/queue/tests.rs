use super::*;
use crate::control::pose::activation::ActivationRecord;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{convert::Infallible, path::PathBuf, process::Command};

const REQUEST: usize = 12452;
const RESPONSE: usize = 1212;
const INCOMING: usize = 32;
const PREDECESSORS: usize = 11268;
const DISTANCES: usize = 11524;
const VISITED: usize = 11780;
const QUEUE: usize = 11844;
const FP: usize = 12356;
const OUT_PREDECESSORS: usize = REQUEST + 28;
const OUT_DISTANCES: usize = OUT_PREDECESSORS + 256;
const OUT_VISITED: usize = OUT_DISTANCES + 256;
const OUT_QUEUE: usize = OUT_VISITED + 64;
const OUT_FP: usize = OUT_QUEUE + 512;

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn put_words(bytes: &mut [u8], offset: usize, values: &[u32]) {
    for (index, &value) in values.iter().enumerate() {
        put(bytes, offset + index * 4, value);
    }
}

fn words<const N: usize>(bytes: &[u8], offset: usize) -> [u32; N] {
    std::array::from_fn(|index| word(bytes, offset + index * 4))
}

fn put_fp(bytes: &mut [u8], offset: usize, stack: &X87Stack, mxcsr: u32) {
    put_words(
        bytes,
        offset,
        &[
            0x007f,
            u32::from(stack.status),
            u32::from(stack.tags),
            mxcsr,
        ],
    );
    bytes[offset + 16..offset + 96].copy_from_slice(stack.st.as_flattened());
}

fn read_fp(bytes: &[u8], offset: usize) -> (X87Stack, u32) {
    assert_eq!(word(bytes, offset), 0x007f);
    (
        X87Stack {
            status: word(bytes, offset + 4).try_into().unwrap(),
            tags: word(bytes, offset + 8).try_into().unwrap(),
            st: std::array::from_fn(|i| {
                bytes[offset + 16 + i * 10..offset + 26 + i * 10]
                    .try_into()
                    .unwrap()
            }),
        },
        word(bytes, offset + 12),
    )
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

struct Allocator {
    allocations: u32,
    releases: u32,
    fail: bool,
}

impl ActivationAllocator for Allocator {
    type Error = Infallible;

    fn allocate_entries(&mut self, capacity: u32) -> Result<Option<Vec<u32>>, Infallible> {
        self.allocations += 1;
        Ok((!self.fail).then(|| vec![0xfeed_0000; capacity.wrapping_mul(4) as usize / 4]))
    }

    fn release_entries(&mut self, _: Vec<u32>) {
        self.releases += 1;
    }
}

fn history(current: u32, length: u32, capacity: u32, queue: &[u32]) -> ActivationHistory<u32> {
    ActivationHistory {
        state_index: current,
        backing: (capacity != 0).then(|| queue[..capacity as usize].to_vec()),
        length,
        capacity,
        physical_count: 0,
        current: ActivationRecord {
            words: [0; 39],
            contacts: 0,
        },
    }
}

fn rust_result(bytes: &mut [u8]) -> u32 {
    let count = word(bytes, 0);
    let groups = word(bytes, 4);
    let destination = word(bytes, 8);
    let clear = word(bytes, 12) as u8;
    let current = word(bytes, 16);
    let length = word(bytes, 20);
    let capacity = word(bytes, 24);
    let reserved = word(bytes, 28);
    let incoming: [u32; 2809] = words(bytes, INCOMING);
    let mut predecessors: [u32; 64] = words(bytes, PREDECESSORS);
    let mut distances: [u32; 64] = words(bytes, DISTANCES);
    let mut visited: [u8; 64] = bytes[VISITED..VISITED + 64].try_into().unwrap();
    let queue: [u32; 128] = words(bytes, QUEUE);
    let (mut stack, mxcsr) = read_fp(bytes, FP);
    let mut history = history(current, length, capacity, &queue);
    let mut allocator = Allocator {
        allocations: 0,
        releases: 0,
        fail: false,
    };
    build_drive_queue_4f50(
        &mut history,
        groups,
        destination,
        clear,
        &mut DriveRouteGraph {
            count,
            incoming: &incoming,
            predecessors: &mut predecessors,
            distances: &mut distances,
            visited: &mut visited,
        },
        &mut stack,
        &mut allocator,
    )
    .unwrap();
    let changed = allocator.allocations != 0;
    let defined = if changed {
        length.max(history.length)
    } else {
        history.capacity
    };
    assert!(defined <= 128);
    assert_eq!(
        allocator.releases,
        if capacity == 0 {
            allocator.allocations.saturating_sub(1)
        } else {
            allocator.allocations
        }
    );
    put_words(
        bytes,
        REQUEST,
        &[
            history.length,
            history.capacity,
            u32::from(history.backing.is_some()),
            u32::from(changed),
            reserved,
            defined,
            1,
        ],
    );
    put_words(bytes, OUT_PREDECESSORS, &predecessors);
    put_words(bytes, OUT_DISTANCES, &distances);
    bytes[OUT_VISITED..OUT_VISITED + 64].copy_from_slice(&visited);
    if defined != 0 {
        put_words(
            bytes,
            OUT_QUEUE,
            &history.backing.as_ref().unwrap()[..defined as usize],
        );
    }
    put_fp(bytes, OUT_FP, &stack, mxcsr);
    0
}

#[derive(Clone)]
struct Case {
    count: u32,
    groups: u32,
    destination: u32,
    clear: u8,
    current: u32,
    length: u32,
    capacity: u32,
    reserved: u32,
    incoming: [u32; 2809],
    predecessors: [u32; 64],
    distances: [u32; 64],
    visited: [u8; 64],
    queue: [u32; 128],
    stack: X87Stack,
    mxcsr: u32,
}

impl Case {
    fn new(count: u32, source: u32, destination: u32) -> Self {
        let mut case = Self {
            count,
            groups: u32::from(count != 0),
            destination,
            clear: 1,
            current: source,
            length: 0,
            capacity: 8,
            reserved: 0x1234_5678,
            incoming: [SENTINEL; 2809],
            predecessors: std::array::from_fn(|i| 0xa0 + i as u32),
            distances: std::array::from_fn(|i| 0xb0 + i as u32),
            visited: std::array::from_fn(|i| 0xc0 + i as u8),
            queue: std::array::from_fn(|i| 0xd0 + i as u32),
            stack: X87Stack::EMPTY,
            mxcsr: 0x1f80,
        };
        for row in 0..count as usize {
            case.incoming[row * count as usize + row] = 0;
        }
        case
    }

    fn packet(&self) -> Vec<u8> {
        let mut bytes = vec![0; REQUEST + RESPONSE];
        put_words(
            &mut bytes,
            0,
            &[
                self.count,
                self.groups,
                self.destination,
                u32::from(self.clear),
                self.current,
                self.length,
                self.capacity,
                self.reserved,
            ],
        );
        put_words(&mut bytes, INCOMING, &self.incoming);
        put_words(&mut bytes, PREDECESSORS, &self.predecessors);
        put_words(&mut bytes, DISTANCES, &self.distances);
        bytes[VISITED..VISITED + 64].copy_from_slice(&self.visited);
        put_words(&mut bytes, QUEUE, &self.queue);
        put_fp(&mut bytes, FP, &self.stack, self.mxcsr);
        bytes
    }
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_DRIVE_QUEUE_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-drive-selection/queue/control-drive-queue.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn zero_groups_ignore_clear_destination_and_graph() {
    let mut state = history(42, 7, 8, &[0, 1, 2, 3, 4, 5, 6, 99]);
    let mut allocator = Allocator {
        allocations: 0,
        releases: 0,
        fail: false,
    };
    let mut stack = stack_seed(2);
    let before = stack;
    build_drive_queue_4f50(
        &mut state,
        0,
        u32::MAX,
        1,
        &mut DriveRouteGraph {
            count: u32::MAX,
            incoming: &[],
            predecessors: &mut [],
            distances: &mut [],
            visited: &mut [],
        },
        &mut stack,
        &mut allocator,
    )
    .unwrap();
    assert_eq!((state.length, state.capacity), (8, 16));
    assert_eq!(&state.backing.unwrap()[..8], &[0, 1, 2, 3, 4, 5, 6, 42]);
    assert_eq!((allocator.allocations, allocator.releases), (1, 1));
    assert_eq!(stack, before);
}

#[test]
fn failed_growth_publishes_length_and_writes_when_old_storage_covers_it() {
    let mut state = history(42, 7, 8, &[0, 1, 2, 3, 4, 5, 6, 99]);
    let mut allocator = Allocator {
        allocations: 0,
        releases: 0,
        fail: true,
    };
    let mut stack = X87Stack::EMPTY;
    let result = build_drive_queue_4f50(
        &mut state,
        0,
        0,
        0,
        &mut DriveRouteGraph {
            count: 0,
            incoming: &[],
            predecessors: &mut [],
            distances: &mut [],
            visited: &mut [],
        },
        &mut stack,
        &mut allocator,
    );
    assert_eq!(result, Ok(()));
    assert_eq!((state.length, state.capacity), (8, 8));
    assert_eq!(state.backing.unwrap()[7], 42);
    assert_eq!((allocator.allocations, allocator.releases), (1, 0));

    let mut state = history(42, 0, 0, &[]);
    assert_eq!(
        build_drive_queue_4f50(
            &mut state,
            0,
            0,
            0,
            &mut DriveRouteGraph {
                count: 0,
                incoming: &[],
                predecessors: &mut [],
                distances: &mut [],
                visited: &mut []
            },
            &mut stack,
            &mut allocator,
        ),
        Err(DriveQueueError::Queue {
            rva: 0x51aa,
            index: 0,
            capacity: 0
        })
    );
    assert_eq!((state.length, state.capacity), (1, 0));
}

fn fixed_cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for count in 0..=6 {
        for destination in 0..count.max(1) {
            for source in 0..count.max(1) {
                for pattern in 0..4 {
                    for (length, capacity, clear) in [
                        (0, 0, 0),
                        (0, 8, 1),
                        (7, 8, 0),
                        (7, 8, 1),
                        (8, 16, 0),
                        (8, 16, 1),
                        (3, 4, 1),
                    ] {
                        let mut case = Case::new(count, source, destination);
                        case.length = length;
                        case.capacity = capacity;
                        case.clear = clear;
                        if length != 0 {
                            case.queue[length as usize - 1] = source;
                        }
                        for row in 0..count as usize {
                            for column in 0..count as usize {
                                case.incoming[row * count as usize + column] = match pattern {
                                    0 => {
                                        if row == column {
                                            0
                                        } else {
                                            SENTINEL
                                        }
                                    }
                                    1 => 0x3f80_0000,
                                    2 => ((row as f32 - column as f32) * 0.5).to_bits(),
                                    3 => [0, 0x8000_0000, 1, 0x7fc0_1234, 0x7f80_0001, SENTINEL]
                                        [(row + column + source as usize) % 6],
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
    }
    cases
}

#[test]
#[ignore = "requires the x86 Control drive queue oracle and GOG DLLs"]
fn fixed_cases_match_original() {
    // Batch the large packets to keep the peak memory bounded.
    for cases in fixed_cases().chunks(128) {
        let inputs: Vec<_> = cases.iter().map(Case::packet).collect();
        for (i, (input, (returned, expected))) in inputs.iter().zip(original(&inputs)).enumerate() {
            let mut actual = input.clone();
            assert_eq!(rust_result(&mut actual), returned, "case {i}");
            assert_eq!(actual, expected, "case {i}");
        }
    }
}

fn bits() -> impl Strategy<Value = u32> {
    prop_oneof![
        4 => prop::sample::select(vec![0, 0x8000_0000, 1, 0x8000_0001, 0x007f_ffff, 0x0080_0000,
            0x3f80_0000, 0xbf80_0000, SENTINEL, 0x7f80_0000, 0xff80_0000,
            0x7fc0_1234, 0xffc0_1234, 0x7f80_0001, 0xff80_0001]),
        4 => (-2048i32..=2048).prop_map(|v| ((v as f32) / 16.0).to_bits()),
        2 => any::<u32>(),
    ]
}

#[test]
#[ignore = "requires the x86 Control drive queue oracle and GOG DLLs"]
fn generated_cases_match_original() {
    let strategy = || {
        (
            (
                0u32..=6,
                any::<u32>(),
                any::<u32>(),
                any::<u32>(),
                any::<u8>(),
            ),
            (0u32..=16, 0u32..=8, any::<u32>()),
            (
                prop::collection::vec(bits(), 36),
                prop::collection::vec(any::<u32>(), 16),
                prop::collection::vec(any::<u8>(), 64),
                prop::collection::vec(any::<u32>(), 24),
            ),
            (
                0u8..4,
                prop::sample::select(vec![0x1f80u32, 0x1fa2, 0x9f80]),
            ),
        )
    };
    for seed in [property::seed(0x4f50), property::seed(0x4f51)] {
        property::compare(
            "Control.dll RVA 0x4f50",
            seed,
            512,
            strategy(),
            |(
                (count, source, destination, groups, clear),
                (length, extra, reserved),
                (incoming, scratch, visited, queue),
                (fp, mxcsr),
            )| {
                let n = count.max(1);
                let mut case = Case::new(count, source % n, destination % n);
                case.groups = groups & 1;
                case.clear = clear;
                case.length = length;
                case.capacity = length + extra;
                case.reserved = reserved;
                case.incoming[..36].copy_from_slice(&incoming);
                case.predecessors[..8].copy_from_slice(&scratch[..8]);
                case.distances[..8].copy_from_slice(&scratch[8..]);
                case.visited.copy_from_slice(&visited);
                case.queue[..24].copy_from_slice(&queue);
                if length != 0 {
                    case.queue[length as usize - 1] %= n;
                }
                case.stack = stack_seed(fp);
                case.mxcsr = mxcsr;
                case.packet()
            },
            original,
            rust_result,
        );
    }
}

mod live;
