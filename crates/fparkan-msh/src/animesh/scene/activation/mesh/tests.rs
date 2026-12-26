use super::super::super::collision_ray::{
    MeshScanBatchEvent, MeshScanNode, MeshScanNodeEvent, MeshScanTriangleEvent,
};
use super::*;
use crate::{oracle, property, ModelAsset, NodeId, Slot};
use fparkan_x87::X87Stack;
use proptest::prelude::*;
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    process::Command,
};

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
    original_mode(inputs, None, REQUEST, RESPONSE)
}

fn original_mode(
    inputs: &[Vec<u8>],
    mode: Option<&str>,
    request: usize,
    response: usize,
) -> Vec<(u32, Vec<u8>)> {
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
    if let Some(mode) = mode {
        command.arg(mode);
    }
    oracle::standalone_results(command, request, response, inputs)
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

#[test]
fn append_searches_last_two_words_and_retains_unused_rows() {
    let mut rows = MeshActivationRows::default();
    let mut allocator = Allocator::default();
    assert_eq!(find_mesh_activation_row_bee0(&rows, &[0; 4]), Ok(u32::MAX));
    assert_eq!(
        append_mesh_activation_row_be00(&mut rows, [1, 2, 3, 4], &mut allocator),
        Ok(0)
    );
    assert_eq!(
        append_mesh_activation_row_be00(&mut rows, [5, 6, 3, 4], &mut allocator),
        Ok(1)
    );
    assert_eq!(find_mesh_activation_row_bee0(&rows, &[99, 98, 3, 4]), Ok(0));
    assert_eq!(
        find_mesh_activation_row_bee0(&rows, &[1, 2, 3, 5]),
        Ok(u32::MAX)
    );
    assert_eq!(
        append_mesh_activation_row_be00(&mut rows, [7, 8, 9, 10], &mut allocator),
        Ok(2)
    );
    assert_eq!((rows.length, rows.capacity), (3, 4));
    assert_eq!(rows.backing.as_ref().unwrap()[3], [0, u32::MAX, 0, 0]);
    assert_eq!(find_mesh_activation_row_bee0(&rows, &[0, 0, 9, 10]), Ok(2));
    assert_eq!(allocator.events.len(), 3);
}

#[test]
fn append_and_find_report_the_first_missing_row() {
    let mut rows = MeshActivationRows {
        backing: Some(vec![[1, 2, 3, 4]; 2]),
        length: 2,
        capacity: 2,
    };
    let mut allocator = Allocator {
        fail: true,
        ..Allocator::default()
    };
    assert_eq!(
        append_mesh_activation_row_be00(&mut rows, [9; 4], &mut allocator),
        Err(MeshActivationRowsError::Write {
            rva: 0xbeb9,
            row: 2
        })
    );
    assert_eq!((rows.length, rows.capacity), (3, 2));
    assert_eq!(find_mesh_activation_row_bee0(&rows, &[0, 0, 3, 4]), Ok(0));
    assert_eq!(
        find_mesh_activation_row_bee0(&rows, &[0; 4]),
        Err(MeshActivationRowsError::Read {
            rva: 0xbefa,
            row: 2
        })
    );
    allocator.fail = false;
    assert_eq!(
        append_mesh_activation_row_be00(&mut rows, [9; 4], &mut allocator),
        Err(MeshActivationRowsError::Read {
            rva: 0xbe78,
            row: 2
        })
    );
    assert_eq!((rows.length, rows.capacity), (3, 2));
}

const ROW_REQUEST: usize = 432;
const ROW_RESPONSE: usize = 448;

fn row_packet(case: &Case, key: MeshActivationRow, append: MeshActivationRow) -> Vec<u8> {
    let mut bytes = vec![0; ROW_REQUEST + ROW_RESPONSE];
    put_words(
        &mut bytes,
        0,
        &[case.table, case.length, case.capacity, case.present],
    );
    for (i, row) in case.rows.iter().enumerate() {
        put_words(&mut bytes, 16 + i * 16, row);
    }
    put_words(&mut bytes, 304, &key);
    put_words(&mut bytes, 320, &append);
    put_fp(&mut bytes, 336, &case.stack, case.mxcsr);
    bytes
}

fn row_result(bytes: &mut [u8]) -> u32 {
    let table = word(bytes, 0);
    let length = word(bytes, 4);
    let capacity = word(bytes, 8);
    let present = word(bytes, 12) != 0;
    let mut rows = MeshActivationRows {
        backing: present.then(|| {
            (0..capacity as usize)
                .map(|i| std::array::from_fn(|j| word(bytes, 16 + i * 16 + j * 4)))
                .collect()
        }),
        length,
        capacity,
    };
    let key = std::array::from_fn(|i| word(bytes, 304 + i * 4));
    let append = std::array::from_fn(|i| word(bytes, 320 + i * 4));
    let before = find_mesh_activation_row_bee0(&rows, &key).unwrap();
    let index =
        append_mesh_activation_row_be00(&mut rows, append, &mut Allocator::default()).unwrap();
    let after = find_mesh_activation_row_bee0(&rows, &key).unwrap();
    let at = ROW_REQUEST;
    put_words(
        bytes,
        at,
        &[
            before,
            index,
            after,
            table,
            rows.length,
            rows.capacity,
            u32::from(rows.backing.is_some()),
            u32::from(rows.capacity != capacity),
        ],
    );
    for (i, row) in rows.backing.as_ref().unwrap().iter().enumerate() {
        put_words(bytes, at + 32 + i * 16, row);
    }
    let fp: [u8; 96] = bytes[336..432].try_into().unwrap();
    bytes[at + 352..at + 448].copy_from_slice(&fp);
    0
}

#[test]
#[ignore = "requires the x86 AniMesh mesh activation oracle and GOG DLLs"]
fn append_and_find_match_original() {
    let mut inputs = Vec::new();
    for capacity in 0..=18 {
        for length in 0..=capacity {
            for fp in 0..4 {
                let mut case = Case::new();
                case.capacity = capacity;
                case.length = length;
                case.present = u32::from(capacity != 0 || fp != 0);
                case.stack = stack_seed(fp);
                case.mxcsr = 0x1fa2;
                let key = if length == 0 {
                    [0; 4]
                } else {
                    case.rows[(length / 2) as usize]
                };
                for append in [key, [0x8000_0000, 0x7fc0_0001, 9, 10]] {
                    inputs.push(row_packet(&case, key, append));
                }
            }
        }
    }
    for (i, (input, (_, expected))) in inputs
        .iter()
        .zip(original_mode(
            &inputs,
            Some("--rows"),
            ROW_REQUEST,
            ROW_RESPONSE,
        ))
        .enumerate()
    {
        let mut actual = input.clone();
        row_result(&mut actual);
        assert_eq!(actual, expected, "row case {i}");
    }
}

#[test]
#[ignore = "requires the x86 AniMesh mesh activation oracle and GOG DLLs"]
fn empty_refresh_matches_original() {
    let mut inputs = Vec::new();
    for capacity in 0..=18 {
        for length in 0..=capacity {
            for fp in 0..4 {
                let mut case = Case::new();
                case.capacity = capacity;
                case.length = length;
                case.present = u32::from(capacity != 0 || fp != 0);
                case.stack = stack_seed(fp);
                case.mxcsr = 0x1fa2;
                inputs.push(packet(&case));
            }
        }
    }
    for (i, (input, (_, expected))) in inputs
        .iter()
        .zip(original_mode(
            &inputs,
            Some("--af10-empty"),
            REQUEST,
            RESPONSE,
        ))
        .enumerate()
    {
        let mut actual = input.clone();
        empty_result(&mut actual);
        assert_eq!(actual, expected, "empty refresh case {i}");
    }
}

#[test]
#[ignore = "requires the x86 AniMesh mesh activation oracle and GOG DLLs"]
fn generated_append_and_find_match_original() {
    for seed in [property::seed(0xbe00), property::seed(0xbee0)] {
        let strategy = (
            0u32..=18,
            0u32..=18,
            any::<u32>(),
            any::<u32>(),
            proptest::array::uniform18(proptest::array::uniform4(any::<u32>())),
            proptest::array::uniform4(any::<u32>()),
            proptest::array::uniform4(any::<u32>()),
            0u8..4,
            prop::sample::select(vec![0x1f80u32, 0x1fa2, 0x9f80]),
        );
        property::compare(
            "AniMesh.dll RVAs 0xbe00/0xbee0",
            seed,
            1024,
            strategy,
            |(capacity, length, table, choice, words, key, append, fp, mxcsr)| {
                let mut case = Case::new();
                case.capacity = capacity;
                case.length = length.min(capacity);
                case.present = u32::from(capacity != 0 || choice & 1 != 0);
                case.table = table;
                case.rows = words;
                case.stack = stack_seed(fp);
                case.mxcsr = mxcsr;
                let key = if case.length != 0 && choice & 2 != 0 {
                    case.rows[(choice % case.length) as usize]
                } else {
                    key
                };
                row_packet(&case, key, append)
            },
            |inputs| original_mode(inputs, Some("--rows"), ROW_REQUEST, ROW_RESPONSE),
            row_result,
        );
    }
}

struct Host {
    rows: MeshActivationRows,
    model: Option<ModelAsset>,
    calls: RefCell<Vec<&'static str>>,
    scene_word: Cell<u32>,
    fail_pose: bool,
    fail_scene_at: Option<u32>,
}

impl Host {
    fn new(with_node: bool) -> Self {
        let model = with_node.then(|| {
            let mut nodes_raw = vec![0; 38];
            nodes_raw[0] = 4;
            ModelAsset {
                node_stride: 38,
                node_count: 1,
                nodes_raw,
                res2_bounds: None,
                bounding_sphere_center: [0.0; 3],
                bounding_sphere_radius: 0.0,
                slots: vec![Slot {
                    tri_start: 0,
                    tri_count: 0,
                    batch_start: 0,
                    batch_count: 0,
                    aabb_min: [0.0; 3],
                    aabb_max: [0.0; 3],
                    sphere_center: [0.0; 3],
                    sphere_radius: 0.0,
                    opaque: [0; 5],
                }],
                positions: vec![],
                normals: None,
                uv0: None,
                uv1: None,
                type16_present: false,
                indices: vec![],
                batches: vec![],
                triangle_descriptors: None,
                node_names: None,
                hero_exit_points: vec![],
                hallway: Default::default(),
                animation: None,
            }
        });
        Self {
            rows: MeshActivationRows::default(),
            model,
            calls: RefCell::default(),
            scene_word: Cell::new(0x120),
            fail_pose: false,
            fail_scene_at: None,
        }
    }
}

impl MeshScanHost for Host {
    fn node_count(&self) -> u32 {
        u32::from(self.model.is_some())
    }
    fn node(&self, ordinal: u32) -> Result<MeshScanNode<'_>, MshError> {
        let model = self
            .model
            .as_ref()
            .filter(|_| ordinal == 0)
            .ok_or_else(|| MshError::InvalidGeometry("missing test node".into()))?;
        Ok(MeshScanNode {
            model,
            node: NodeId(0),
            flags14: 0,
            stage: 0,
            world: None,
        })
    }
}

impl MeshActivationHost for Host {
    fn activation_rows(&self) -> &MeshActivationRows {
        &self.rows
    }
    fn activation_rows_mut(&mut self) -> &mut MeshActivationRows {
        &mut self.rows
    }
    fn refresh_pose_8b30(&mut self, _: &mut SceneArithmetic<'_>) -> Result<(), MshError> {
        self.calls.borrow_mut().push("pose");
        if self.fail_pose {
            return Err(MshError::InvalidGeometry("pose failed".into()));
        }
        Ok(())
    }
    fn activation_mask(&self) -> u32 {
        self.calls.borrow_mut().push("mask");
        0xfff
    }
    fn scene_word_24(&self, _: &mut SceneArithmetic<'_>) -> Result<u32, MshError> {
        self.calls.borrow_mut().push("scene");
        let value = self.scene_word.get();
        if Some(value) == self.fail_scene_at {
            return Err(MshError::InvalidGeometry("scene failed".into()));
        }
        self.scene_word.set(value + 1);
        Ok(value)
    }
}

#[derive(Default)]
struct Visitor(Allocator);

impl MeshScanVisitor<Host> for Visitor {
    fn node(
        &mut self,
        host: &mut Host,
        _: MeshScanNodeEvent,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        host.calls.borrow_mut().push("node");
        for row in [[11, 12, 13, 14], [21, 22, 23, 24]] {
            append_mesh_activation_row_be00(&mut host.rows, row, &mut self.0)
                .map_err(|e| MshError::InvalidGeometry(format!("{e:?}")))?;
        }
        Ok(1)
    }
    fn batch(
        &mut self,
        _: &mut Host,
        _: MeshScanBatchEvent,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        panic!("no batch in the test slot")
    }
    fn triangle(
        &mut self,
        _: &mut Host,
        _: MeshScanTriangleEvent,
        _: &mut SceneArithmetic<'_>,
    ) -> Result<u32, MshError> {
        panic!("no triangle in the test slot")
    }
}

fn refresh(
    host: &mut Host,
    visitor: &mut Visitor,
    allocator: &mut Allocator,
) -> Result<u32, MshError> {
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    let result = refresh_mesh_activation_af10(
        host,
        visitor,
        allocator,
        &mut SceneArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            cell: &mut cell,
        },
    );
    assert_eq!(stack, X87Stack::EMPTY);
    assert_eq!((mxcsr, cell), (0x1f80, 0));
    result
}

#[test]
fn refresh_scans_then_publishes_each_scene_word() {
    let mut host = Host::new(true);
    host.rows = MeshActivationRows {
        backing: Some(vec![[9, 8, 7, 6]; 4]),
        length: 3,
        capacity: 4,
    };
    let mut visitor = Visitor::default();
    assert_eq!(
        refresh(&mut host, &mut visitor, &mut Allocator::default()).unwrap(),
        2
    );
    assert_eq!(
        *host.calls.borrow(),
        ["pose", "mask", "node", "scene", "scene"]
    );
    assert_eq!(
        host.rows.backing.as_ref().unwrap(),
        &[
            [0x120, 12, 13, 14],
            [0x121, 22, 23, 24],
            [9, 8, 7, 6],
            [9, 8, 7, 6],
        ]
    );
}

#[test]
fn refresh_stops_at_the_first_failed_callback() {
    let mut host = Host::new(true);
    host.fail_pose = true;
    let mut visitor = Visitor::default();
    let mut allocator = Allocator::default();
    assert!(refresh(&mut host, &mut visitor, &mut allocator).is_err());
    assert_eq!(*host.calls.borrow(), ["pose"]);
    assert_eq!((host.rows.length, host.rows.capacity), (0, 2));
    host.calls.borrow_mut().clear();
    host.fail_pose = false;
    host.fail_scene_at = Some(0x121);
    assert!(refresh(&mut host, &mut visitor, &mut allocator).is_err());
    assert_eq!(
        *host.calls.borrow(),
        ["pose", "mask", "node", "scene", "scene"]
    );
    assert_eq!(host.rows.backing.as_ref().unwrap()[0], [0x120, 12, 13, 14]);
    assert_eq!(host.rows.backing.as_ref().unwrap()[1], [21, 22, 23, 24]);
}

fn empty_result(bytes: &mut [u8]) -> u32 {
    let mut host = Host::new(false);
    let table = word(bytes, 0);
    let length = word(bytes, 4);
    let capacity = word(bytes, 8);
    let present = word(bytes, 12) != 0;
    host.rows = MeshActivationRows {
        backing: present.then(|| {
            (0..capacity as usize)
                .map(|i| std::array::from_fn(|j| word(bytes, 20 + 16 * i + 4 * j)))
                .collect()
        }),
        length,
        capacity,
    };
    let mut stack = X87Stack {
        status: word(bytes, 344).try_into().unwrap(),
        tags: word(bytes, 348).try_into().unwrap(),
        st: std::array::from_fn(|i| bytes[356 + i * 10..366 + i * 10].try_into().unwrap()),
    };
    let initial_stack = stack;
    let mut mxcsr = word(bytes, 352);
    let initial_mxcsr = mxcsr;
    let mut cell = 0;
    let returned = refresh_mesh_activation_af10(
        &mut host,
        &mut Visitor::default(),
        &mut Allocator::default(),
        &mut SceneArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            cell: &mut cell,
        },
    )
    .unwrap();
    assert_eq!((stack, mxcsr, cell), (initial_stack, initial_mxcsr, 0));
    assert_eq!(*host.calls.borrow(), ["pose", "mask"]);
    assert_eq!(returned, 0);
    let at = REQUEST;
    put_words(
        bytes,
        at,
        &[
            table,
            host.rows.length,
            host.rows.capacity,
            u32::from(host.rows.backing.is_some()),
            u32::from(host.rows.capacity != capacity),
        ],
    );
    for (i, row) in host.rows.backing.as_ref().unwrap().iter().enumerate() {
        put_words(bytes, at + 20 + i * 16, row);
    }
    put_fp(bytes, at + 308, &stack, mxcsr);
    returned
}
