use super::*;
use crate::{oracle, property};
use fparkan_x87::X87Stack;
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 436;
const STEP: usize = 404;
const RESPONSE: usize = 8 * STEP;
const ROWS: usize = 18;

#[derive(Clone, Debug)]
struct Case {
    table: u32,
    length: u32,
    capacity: u32,
    present: u32,
    steps: u32,
    rows: [MeshActivationRow; ROWS],
    requested: [u32; 8],
    stack: X87Stack,
    mxcsr: u32,
}

impl Case {
    fn new() -> Self {
        Self {
            table: 0xa5a5_5a5a,
            length: 0,
            capacity: 0,
            present: 0,
            steps: 1,
            rows: std::array::from_fn(|i| {
                [i as u32, !(i as u32), 0x7fa0_0000 | i as u32, 0x8000_0000]
            }),
            requested: [0, 1, 2, 3, 4, 5, 15, 16],
            stack: X87Stack::EMPTY,
            mxcsr: 0x1f80,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Allocation {
    Allocate(u32),
    Release(Vec<MeshActivationRow>),
}

#[derive(Default)]
struct Allocator {
    events: Vec<Allocation>,
    fail: bool,
}

impl MeshActivationAllocator for Allocator {
    fn allocate(&mut self, bytes: u32) -> Option<Vec<MeshActivationRow>> {
        self.events.push(Allocation::Allocate(bytes));
        if self.fail {
            None
        } else {
            Some(vec![[0xa5a5_a5a5; 4]; (bytes >> 4) as usize])
        }
    }

    fn release(&mut self, rows: Vec<MeshActivationRow>) {
        self.events.push(Allocation::Release(rows));
    }
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn put_words(bytes: &mut [u8], at: usize, words: &[u32]) {
    for (i, &value) in words.iter().enumerate() {
        put(bytes, at + i * 4, value);
    }
}

fn put_fp(bytes: &mut [u8], at: usize, stack: &X87Stack, mxcsr: u32) {
    put_words(
        bytes,
        at,
        &[0x007f, stack.status.into(), stack.tags.into(), mxcsr],
    );
    bytes[at + 16..at + 96].copy_from_slice(stack.st.as_flattened());
}

fn packet(case: &Case) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    put_words(
        &mut bytes,
        0,
        &[
            case.table,
            case.length,
            case.capacity,
            case.present,
            case.steps,
        ],
    );
    for (i, row) in case.rows.iter().enumerate() {
        put_words(&mut bytes, 20 + 16 * i, row);
    }
    put_words(&mut bytes, 308, &case.requested);
    put_fp(&mut bytes, 340, &case.stack, case.mxcsr);
    bytes
}

fn rust_result(bytes: &mut [u8]) -> u32 {
    assert_eq!(word(bytes, 340), 0x007f);
    let stack = X87Stack {
        status: word(bytes, 344).try_into().unwrap(),
        tags: word(bytes, 348).try_into().unwrap(),
        st: std::array::from_fn(|i| bytes[356 + i * 10..366 + i * 10].try_into().unwrap()),
    };
    let mxcsr = word(bytes, 352);
    let table = word(bytes, 0);
    let length = word(bytes, 4);
    let capacity = word(bytes, 8);
    let present = word(bytes, 12) != 0;
    let steps = word(bytes, 16);
    let mut state = MeshActivationRows {
        backing: present.then(|| {
            (0..capacity as usize)
                .map(|i| std::array::from_fn(|j| word(bytes, 20 + i * 16 + j * 4)))
                .collect()
        }),
        length,
        capacity,
    };
    let mut allocator = Allocator::default();
    for i in 0..steps as usize {
        let old_capacity = state.capacity;
        resize_mesh_activation_rows_bd50(&mut state, word(bytes, 308 + i * 4), &mut allocator)
            .unwrap();
        let at = REQUEST + i * STEP;
        put_words(
            bytes,
            at,
            &[
                table,
                state.length,
                state.capacity,
                u32::from(state.backing.is_some()),
                u32::from(old_capacity != state.capacity),
            ],
        );
        if let Some(rows) = &state.backing {
            for (j, row) in rows.iter().enumerate() {
                put_words(bytes, at + 20 + j * 16, row);
            }
        }
        put_fp(bytes, at + 308, &stack, mxcsr);
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_ANIMESH_MESH_ACTIVATION_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/animesh-mesh-activation/animesh-mesh-activation.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("AniMesh.dll"));
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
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

#[test]
fn grows_copies_logical_prefix_and_preserves_unused_rows_on_shrink() {
    let old = vec![[1, 2, 3, 4], [5, 6, 7, 8], [9, 10, 11, 12]];
    let mut state = MeshActivationRows {
        backing: Some(old.clone()),
        length: 2,
        capacity: 3,
    };
    let mut allocator = Allocator::default();
    resize_mesh_activation_rows_bd50(&mut state, 1, &mut allocator).unwrap();
    assert_eq!(state.backing.as_ref().unwrap(), &old);
    assert!(allocator.events.is_empty());
    resize_mesh_activation_rows_bd50(&mut state, 3, &mut allocator).unwrap();
    assert_eq!(state.length, 3);
    assert_eq!(state.capacity, 4);
    assert_eq!(
        state.backing.as_ref().unwrap(),
        &[
            [1, 2, 3, 4],
            [0, u32::MAX, 0, 0],
            [0, u32::MAX, 0, 0],
            [0, u32::MAX, 0, 0]
        ]
    );
    assert_eq!(
        allocator.events,
        [Allocation::Allocate(64), Allocation::Release(old)]
    );
    resize_mesh_activation_rows_bd50(&mut state, 3, &mut allocator).unwrap();
    assert_eq!(allocator.events.len(), 2);
}

#[test]
fn allocation_failure_still_publishes_length() {
    let old = vec![[1, 2, 3, 4]; 2];
    let mut state = MeshActivationRows {
        backing: Some(old.clone()),
        length: 2,
        capacity: 2,
    };
    let mut allocator = Allocator {
        fail: true,
        ..Allocator::default()
    };
    resize_mesh_activation_rows_bd50(&mut state, 4, &mut allocator).unwrap();
    assert_eq!(
        state,
        MeshActivationRows {
            backing: Some(old),
            length: 4,
            capacity: 2
        }
    );
    assert_eq!(allocator.events, [Allocation::Allocate(96)]);
    allocator.fail = false;
    assert_eq!(
        resize_mesh_activation_rows_bd50(&mut state, 4, &mut allocator),
        Err(MeshActivationRowsError::Read {
            rva: 0xbdbf,
            row: 2
        })
    );
    assert_eq!((state.length, state.capacity), (4, 2));
    assert_eq!(allocator.events.len(), 2);
}

#[test]
fn wrapping_and_signed_initialization_follow_native_branches() {
    let mut state = MeshActivationRows::default();
    let mut allocator = Allocator::default();
    resize_mesh_activation_rows_bd50(&mut state, u32::MAX, &mut allocator).unwrap();
    assert_eq!((state.length, state.capacity), (u32::MAX, 0));
    assert!(allocator.events.is_empty());
    state.length = 0;
    assert_eq!(
        resize_mesh_activation_rows_bd50(&mut state, 0x1000_0000, &mut allocator),
        Err(MeshActivationRowsError::Write {
            rva: 0xbd96,
            row: 2
        })
    );
    assert_eq!(allocator.events, [Allocation::Allocate(32)]);
    assert_eq!(state, MeshActivationRows::default());

    // A negative signed initialization counter skips the writes entirely.
    resize_mesh_activation_rows_bd50(&mut state, 0x8000_0000, &mut allocator).unwrap();
    assert_eq!((state.length, state.capacity), (0x8000_0000, 0x8000_0002));
    assert_eq!(state.backing.as_ref().unwrap(), &[[0xa5a5_a5a5; 4]; 2]);
}

#[test]
fn invalid_copy_destination_is_reported_after_read() {
    let mut state = MeshActivationRows {
        backing: Some(vec![[1; 4]; 3]),
        length: 3,
        capacity: 3,
    };
    let mut allocator = Allocator::default();
    assert_eq!(
        resize_mesh_activation_rows_bd50(&mut state, 0x8000_0000, &mut allocator),
        Err(MeshActivationRowsError::Write {
            rva: 0xbdbf,
            row: 2
        })
    );
    assert_eq!((state.length, state.capacity), (3, 3));
    assert_eq!(allocator.events, [Allocation::Allocate(32)]);
}

fn fixed_cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for capacity in 0..=18 {
        for length in [0, capacity / 2, capacity] {
            for present in if capacity == 0 { vec![0, 1] } else { vec![1] } {
                for seed in 0..4 {
                    let mut case = Case::new();
                    case.capacity = capacity;
                    case.length = length;
                    case.present = present;
                    case.steps = 8;
                    case.stack = stack_seed(seed);
                    case.mxcsr = 0x1fa2;
                    cases.push(case);
                }
            }
        }
    }
    cases
}

#[test]
#[ignore = "requires the x86 AniMesh mesh activation oracle and GOG DLLs"]
fn fixed_cases_match_original() {
    let inputs: Vec<_> = fixed_cases().iter().map(packet).collect();
    for (index, (input, (returned, expected))) in inputs.iter().zip(original(&inputs)).enumerate() {
        let mut actual = input.clone();
        assert_eq!(rust_result(&mut actual), returned);
        assert_eq!(actual, expected, "fixed case {index}");
    }
}

#[test]
#[ignore = "requires the x86 AniMesh mesh activation oracle and GOG DLLs"]
fn generated_cases_match_original() {
    for seed in [property::seed(0xbd50), property::seed(0xbd51)] {
        let strategy = (
            0u32..=18,
            0u32..=18,
            0u32..=1,
            1u32..=8,
            proptest::array::uniform18(proptest::array::uniform4(any::<u32>())),
            proptest::array::uniform8(
                prop_oneof![2 => Just(0u32), 2 => Just(16u32), 6 => 0u32..=16],
            ),
            any::<u32>(),
            0u8..4,
            prop::sample::select(vec![0x1f80u32, 0x1fa2, 0x9f80]),
        );
        property::compare(
            "AniMesh.dll RVA 0xbd50",
            seed,
            1024,
            strategy,
            |(capacity, length, present, steps, rows, requested, table, fp, mxcsr)| {
                let case = Case {
                    table,
                    length: length.min(capacity),
                    capacity,
                    present: u32::from(capacity != 0 || present != 0),
                    steps,
                    rows,
                    requested,
                    stack: stack_seed(fp),
                    mxcsr,
                };
                packet(&case)
            },
            original,
            rust_result,
        );
    }
}
