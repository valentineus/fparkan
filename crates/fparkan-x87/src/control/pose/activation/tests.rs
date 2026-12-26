use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const SCALE_REQUEST: usize = 328;
const SCALE_RESPONSE: usize = 336;
const HISTORY_REQUEST: usize = 80;
const HISTORY_RESPONSE: usize = 92;
const ONE: u32 = 0x3f80_0000;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn words<const N: usize>(bytes: &[u8], at: usize) -> [u32; N] {
    std::array::from_fn(|i| word(bytes, at + 4 * i))
}

fn put(bytes: &mut [u8], at: usize, values: &[u32]) {
    for (i, value) in values.iter().enumerate() {
        bytes[at + 4 * i..at + 4 * i + 4].copy_from_slice(&value.to_le_bytes());
    }
}

fn read_stack(bytes: &[u8], at: usize) -> X87Stack {
    let short = |i| u16::from_le_bytes(bytes[at + i..at + i + 2].try_into().unwrap());
    assert_eq!(short(0), 0x007f);
    X87Stack {
        status: short(4),
        tags: short(8),
        st: std::array::from_fn(|i| {
            bytes[at + 28 + i * 10..at + 38 + i * 10]
                .try_into()
                .unwrap()
        }),
    }
}

fn put_stack(bytes: &mut [u8], at: usize, stack: &X87Stack) {
    bytes[at..at + 2].copy_from_slice(&0x007f_u16.to_le_bytes());
    bytes[at + 4..at + 6].copy_from_slice(&stack.status.to_le_bytes());
    bytes[at + 8..at + 10].copy_from_slice(&stack.tags.to_le_bytes());
    bytes[at + 28..at + 108].copy_from_slice(stack.st.as_flattened());
}

struct Physical([u32; 11]);

impl ActivationPhysical for Physical {
    fn scaled_amounts(&mut self) -> (&mut u32, &mut u32) {
        let (first, second) = self.0.split_at_mut(3);
        (&mut first[2], &mut second[0])
    }
}

struct ScaleHost {
    scale: [u32; 3],
    observed: [u32; 3],
    calls: u32,
}

impl ActivationHost for ScaleHost {
    type Error = ();

    fn fetch_scale(&mut self, out: &mut [u32; 3], _: &mut X87Stack) -> Result<(), ()> {
        self.calls += 1;
        self.observed = *out;
        *out = self.scale;
        Ok(())
    }
}

fn scale_result(input: &[u8]) -> Vec<u8> {
    assert_eq!(input.len(), SCALE_REQUEST);
    let mut state = ActivationScale {
        scale: words(input, 0),
        product: word(input, 24),
        metrics: words(input, 208),
    };
    let count = word(input, 28);
    assert!(count <= 4);
    let mut rows: [Physical; 4] = std::array::from_fn(|i| Physical(words(input, 32 + i * 44)));
    let mut stack = read_stack(input, 220);
    let mut host = ScaleHost {
        scale: words(input, 12),
        observed: [0; 3],
        calls: 0,
    };
    update_activation_scale_9ee0(&mut state, count, &mut rows, &mut stack, &mut host).unwrap();
    let mut output = vec![0; SCALE_RESPONSE];
    let out = &mut output[4..];
    put(out, 0, &state.scale);
    put(out, 12, &[state.product, count]);
    for (i, row) in rows.iter().enumerate() {
        put(out, 20 + i * 44, &row.0);
    }
    put(out, 196, &state.metrics);
    put(out, 208, &[host.calls]);
    put(out, 212, &host.observed);
    put_stack(out, 224, &stack);
    output
}

fn run_scale(packet: &mut [u8]) -> u32 {
    let output = scale_result(&packet[..SCALE_REQUEST]);
    packet[SCALE_REQUEST..].copy_from_slice(&output);
    0
}

#[derive(Default)]
struct Allocator {
    fail: bool,
    allocations: Vec<u32>,
    releases: Vec<Vec<u32>>,
}

impl ActivationAllocator for Allocator {
    type Error = ();

    fn allocate_entries(&mut self, capacity: u32) -> Result<Option<Vec<u32>>, ()> {
        self.allocations.push(capacity);
        if self.fail {
            return Ok(None);
        }
        Ok(Some(vec![
            0xcccc_cccc;
            (capacity.wrapping_mul(4) / 4) as usize
        ]))
    }

    fn release_entries(&mut self, backing: Vec<u32>) {
        self.releases.push(backing);
    }
}

fn record(word: u32, contacts: u32) -> ActivationRecord<u32> {
    ActivationRecord {
        words: std::array::from_fn(|i| word.wrapping_add(i as u32)),
        contacts,
    }
}

#[test]
fn consumes_the_live_queue_head_and_keeps_the_unused_backing() {
    let old = record(0x100, 8);
    let selected = record(0x900, 9);
    let mut state = ActivationHistory {
        state_index: 8,
        backing: Some(vec![9, 10, 11, 12, 13, 14, 8, 0]),
        length: 7,
        capacity: 8,
        physical_count: 53,
        current: old,
    };
    let mut host = Allocator::default();
    assert_eq!(
        consume_activation_0c2fb(&mut state, &mut host, |index| {
            assert_eq!(index, Some(9));
            Some(selected)
        }),
        Ok(true)
    );
    assert_eq!((state.state_index, state.length, state.capacity), (9, 6, 8));
    assert_eq!(state.backing.unwrap(), [10, 11, 12, 13, 14, 8, 8, 0]);
    assert_eq!(state.current, selected);
    assert!(host.allocations.is_empty() && host.releases.is_empty());
}

#[test]
fn empty_and_fallback_queues_use_their_distinct_record_reads() {
    let old = record(0x100, 8);
    let fallback = record(0x900, 0);
    let mut state = ActivationHistory {
        state_index: 8,
        backing: Some(vec![
            u32::MAX,
            0xcafe,
            0xcafe,
            0xcafe,
            0xcafe,
            0xcafe,
            0xcafe,
            0xcafe,
        ]),
        length: 1,
        capacity: 8,
        physical_count: 0,
        current: old,
    };
    let mut host = Allocator::default();
    assert_eq!(
        consume_activation_0c2fb(&mut state, &mut host, |index| {
            assert_eq!(index, None);
            Some(fallback)
        }),
        Ok(true)
    );
    assert_eq!((state.state_index, state.length), (u32::MAX, 0));
    assert_eq!(state.backing.as_ref().unwrap()[0], u32::MAX);
    assert_eq!(state.current, fallback);
    assert_eq!(
        consume_activation_0c2fb(&mut state, &mut host, |_| panic!("empty queue")),
        Ok(false)
    );
    assert_eq!(state.current, fallback);
    assert!(host.allocations.is_empty() && host.releases.is_empty());
}

#[test]
fn missing_selected_record_leaves_the_native_head_and_shift_visible() {
    let old = record(0x100, 8);
    let mut state = ActivationHistory {
        state_index: 8,
        backing: Some(vec![2, 1, 0xcafe, 0xcafe, 0xcafe, 0xcafe, 0xcafe, 0xcafe]),
        length: 2,
        capacity: 8,
        physical_count: 3,
        current: old,
    };
    let mut host = Allocator::default();
    assert_eq!(
        consume_activation_0c2fb(&mut state, &mut host, |_| None),
        Err(ActivationError::MissingState(Some(2)))
    );
    assert_eq!((state.state_index, state.length), (2, 1));
    assert_eq!(state.backing.unwrap()[..3], [1, 1, 0xcafe]);
    assert_eq!(state.current, old);
}

fn history_result(input: &[u8]) -> Vec<u8> {
    assert_eq!(input.len(), HISTORY_REQUEST);
    let requested = word(input, 0);
    let length = word(input, 4);
    let capacity = word(input, 8);
    assert!(requested <= 15 && length <= capacity && capacity <= 16);
    let backing = (capacity != 0).then(|| {
        (0..capacity as usize)
            .map(|i| word(input, 16 + i * 4))
            .collect()
    });
    let mut state = ActivationHistory {
        state_index: 0,
        backing,
        length,
        capacity,
        physical_count: 0,
        current: record(0, 0),
    };
    let mut host = Allocator::default();
    resize_activation_history_05b40(&mut state, requested, &mut host).unwrap();
    let reallocated = !host.allocations.is_empty();
    let defined = if reallocated { length } else { capacity };
    let mut output = vec![0; HISTORY_RESPONSE];
    let out = &mut output[4..];
    put(
        out,
        0,
        &[
            state.length,
            state.capacity,
            u32::from(state.backing.is_some()),
            u32::from(reallocated),
            word(input, 12),
            defined,
        ],
    );
    if let Some(backing) = state.backing {
        for (i, value) in backing.iter().take(defined as usize).enumerate() {
            put(out, 24 + i * 4, &[*value]);
        }
    }
    output
}

fn run_history(packet: &mut [u8]) -> u32 {
    let output = history_result(&packet[..HISTORY_REQUEST]);
    packet[HISTORY_REQUEST..].copy_from_slice(&output);
    0
}

fn original(
    mode: &str,
    request: usize,
    response: usize,
    inputs: &[Vec<u8>],
) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_POSE_ACTIVATION_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-pose-activation/control-pose-activation.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("AniMesh.dll")).arg(mode);
    let mut results = oracle::standalone_results(command, request, response, inputs);
    if mode == "scale" {
        for (_, packet) in &mut results {
            let at = SCALE_REQUEST + 4 + 224;
            // FNSAVE also records reserved words and host instruction/data
            // pointers. X87Stack represents the control, status, tags and all
            // eight raw registers. Canonicalize only the unrepresented fields.
            let stack = read_stack(packet, at);
            packet[at..at + 108].fill(0);
            put_stack(packet, at, &stack);
        }
    }
    results
}

fn scale_packet(
    before: [u32; 3],
    after: [u32; 3],
    product: u32,
    count: u32,
    rows: [[u32; 11]; 4],
    metrics: [u32; 3],
    stack: X87Stack,
) -> Vec<u8> {
    let mut input = vec![0; SCALE_REQUEST + SCALE_RESPONSE];
    put(&mut input, 0, &before);
    put(&mut input, 12, &after);
    put(&mut input, 24, &[product, count]);
    for (i, row) in rows.iter().enumerate() {
        put(&mut input, 32 + i * 44, row);
    }
    put(&mut input, 208, &metrics);
    put_stack(&mut input, 220, &stack);
    input
}

fn history_packet(
    requested: u32,
    length: u32,
    capacity: u32,
    pad: u32,
    rows: [u32; 16],
) -> Vec<u8> {
    let mut input = vec![0; HISTORY_REQUEST + HISTORY_RESPONSE];
    put(&mut input, 0, &[requested, length, capacity, pad]);
    put(&mut input, 16, &rows);
    input
}

#[test]
fn fallback_words_match_the_initialized_record() {
    let mut expected = [0; 39];
    expected[1] = 0x0001_0001;
    expected[7..9].copy_from_slice(&[0x3f80_0000, 0x447a_0000]);
    expected[9..21].copy_from_slice(&[
        0xff7f_ffff,
        0xff7f_ffff,
        0xff7f_ffff,
        0x7f7f_ffff,
        0x7f7f_ffff,
        0x7f7f_ffff,
        0xff7f_ffff,
        0xff7f_ffff,
        0xff7f_ffff,
        0x7f7f_ffff,
        0x7f7f_ffff,
        0x7f7f_ffff,
    ]);
    expected[36..39].copy_from_slice(&[u32::MAX; 3]);
    assert_eq!(fallback_activation_words_01220(), expected);
}

#[test]
#[ignore = "requires the 32-bit activation oracle and GOG DLLs"]
fn fallback_matches_original() {
    let inputs = [0, u32::MAX, 0xdead_beef].map(|fill| {
        let mut packet = vec![0; 4 + 192];
        put(&mut packet, 0, &[fill]);
        packet
    });
    for (input, (status, output)) in inputs.iter().zip(original("fallback", 4, 192, &inputs)) {
        assert_eq!(status, 0);
        let mut expected = [0; 47];
        expected[7..46].copy_from_slice(&fallback_activation_words_01220());
        assert_eq!(
            words::<47>(&output, 8),
            expected,
            "fill {:08x}",
            word(input, 0)
        );
    }
}

#[test]
fn scale_uses_full_extended_ratio_and_preserves_the_stack() {
    let mut state = ActivationScale {
        scale: [ONE; 3],
        product: ONE,
        metrics: [ONE, 0x4000_0000, 0x4040_0000],
    };
    let mut row = Physical([0; 11]);
    row.0[2] = 0x4000_0000;
    row.0[3] = 0x4040_0000;
    let mut rows = [row];
    let mut host = ScaleHost {
        scale: [0x4000_0000, 0x4040_0000, 0x4080_0000],
        observed: [0; 3],
        calls: 0,
    };
    let mut stack = X87Stack::EMPTY;
    stack.tags = 0x3fff;
    stack.status = 0x3820;
    stack.st[0][7..].copy_from_slice(&[0x80, 0xff, 0x3f]);
    let old = stack;
    update_activation_scale_9ee0(&mut state, 1, &mut rows, &mut stack, &mut host).unwrap();
    assert_eq!(host.calls, 1);
    assert_eq!(host.observed, [ONE; 3]);
    assert_eq!(state.product, 24.0_f32.to_bits());
    assert_eq!(state.metrics, [24.0_f32, 48.0, 72.0].map(f32::to_bits));
    assert_eq!(&rows[0].0[2..4], &[48.0_f32, 72.0].map(f32::to_bits));
    assert_eq!(stack.tags, old.tags);
    assert_eq!(stack.st[0], old.st[0]);
}

#[test]
fn scale_skip_and_missing_row_keep_native_effects() {
    let mut state = ActivationScale {
        scale: [0; 3],
        product: ONE,
        metrics: [11, 22, 33],
    };
    let mut row = Physical([17; 11]);
    let mut host = ScaleHost {
        scale: [ONE; 3],
        observed: [0; 3],
        calls: 0,
    };
    let mut stack = X87Stack::EMPTY;
    update_activation_scale_9ee0(
        &mut state,
        1,
        std::slice::from_mut(&mut row),
        &mut stack,
        &mut host,
    )
    .unwrap();
    assert_eq!(row.0, [17; 11]);
    assert_eq!(state.metrics, [11, 22, 33]);
    host.scale = [0x4000_0000, ONE, ONE];
    assert_eq!(
        update_activation_scale_9ee0(
            &mut state,
            2,
            std::slice::from_mut(&mut row),
            &mut stack,
            &mut host
        ),
        Err(ActivationError::MissingPhysical(1))
    );
    assert_eq!(state.product, 0x4000_0000);
    assert_eq!(state.metrics, [11, 22, 33]);
    assert_ne!(stack.tags, 0xffff);
}

#[test]
fn append_copies_the_selected_record_and_preserves_contact_identity() {
    let mut state = ActivationHistory {
        state_index: 1,
        backing: Some((0..8).collect()),
        length: 7,
        capacity: 8,
        physical_count: 2,
        current: record(0, 0),
    };
    let mut host = Allocator::default();
    let selected = record(0x1234, 99);
    let mut lookups = Vec::new();
    append_activation_3192c(&mut state, &mut host, |index| {
        lookups.push(index);
        (index == Some(1)).then_some(selected)
    })
    .unwrap();
    assert_eq!(lookups, [Some(1)]);
    assert_eq!(state.current, selected);
    assert_eq!((state.length, state.capacity), (8, 16));
    let backing = state.backing.as_ref().unwrap();
    assert_eq!(&backing[..8], &[0, 1, 2, 3, 4, 5, 6, 1]);
    assert!(backing[8..].iter().all(|&v| v == 0xcccc_cccc));
    assert_eq!(host.allocations, [16]);
    assert_eq!(host.releases, [(0..8).collect::<Vec<_>>()]);
}

#[test]
fn allocation_failure_and_missing_record_follow_native_order() {
    let mut state = ActivationHistory {
        state_index: u32::MAX,
        backing: Some((0..8).collect()),
        length: 7,
        capacity: 8,
        physical_count: 2,
        current: record(1, 2),
    };
    let mut host = Allocator {
        fail: true,
        ..Allocator::default()
    };
    let fallback = record(3, 4);
    append_activation_3192c(&mut state, &mut host, |index| {
        assert_eq!(index, None);
        Some(fallback)
    })
    .unwrap();
    assert_eq!((state.length, state.capacity), (8, 8));
    assert_eq!(state.backing.as_ref().unwrap()[7], u32::MAX);
    assert_eq!(state.current, fallback);
    assert_eq!(
        append_activation_3192c(&mut state, &mut host, |_| panic!(
            "lookup after failed write"
        )),
        Err(ActivationError::Backing {
            index: 8,
            capacity: 8
        })
    );
    assert_eq!((state.length, state.capacity), (9, 8));
    assert_eq!(state.current, fallback);

    state.length = 0;
    state.state_index = 1;
    assert_eq!(
        append_activation_3192c(&mut state, &mut host, |index| {
            assert_eq!(index, Some(1));
            None
        }),
        Err(ActivationError::MissingState(Some(1)))
    );
    assert_eq!(state.backing.as_ref().unwrap()[0], 1);
    assert_eq!(state.current, fallback);
}

fn float_word() -> impl Strategy<Value = u32> + Clone {
    prop_oneof![
        5 => any::<u32>().prop_map(|v| (v & 0x807f_ffff) | 0x3f00_0000),
        3 => proptest::sample::select(vec![0, 0x8000_0000, ONE, 0xbf80_0000,
            1, 0x7f80_0000, 0xff80_0000, 0x7fc1_2345, 0x7f81_2345]),
        2 => any::<u32>(),
    ]
}

#[test]
#[ignore = "requires the 32-bit activation oracle and GOG DLLs"]
fn scale_matches_original() {
    let strategy = (
        proptest::array::uniform4(float_word()),
        proptest::array::uniform4(float_word()),
        proptest::array::uniform3(float_word()),
        proptest::array::uniform3(float_word()),
        0_u32..=4,
        any::<u16>(),
        any::<bool>(),
    );
    for seed in [property::seed(0x9ee0), property::seed(0x9ee1)] {
        property::compare(
            "Control.dll RVA 0x9ee0",
            seed,
            256,
            strategy.clone(),
            |(a, b, scale, metrics, count, status, occupied)| {
                let mut rows = [[0xdead_beef; 11]; 4];
                for (i, row) in rows.iter_mut().enumerate() {
                    row[2] = a[i];
                    row[3] = b[i];
                }
                let mut stack = X87Stack::EMPTY;
                if occupied {
                    stack.tags = 0x3fff;
                    stack.st[0][7..].copy_from_slice(&[0x80, 0xff, 0x3f]);
                }
                stack.status = (status & 0x473f) | if occupied { 0x3800 } else { 0 };
                scale_packet(
                    [ONE, 0x4000_0000, 0x4040_0000],
                    scale,
                    b[0],
                    count,
                    rows,
                    metrics,
                    stack,
                )
            },
            |inputs| original("scale", SCALE_REQUEST, SCALE_RESPONSE, inputs),
            run_scale,
        );
    }
}

#[test]
#[ignore = "requires the 32-bit activation oracle and GOG DLLs"]
fn history_resize_matches_original() {
    let strategy = (
        0_u32..=15,
        proptest::sample::select(vec![0_u32, 1, 7, 8, 9, 15, 16]),
        any::<u32>(),
        proptest::array::uniform16(any::<u32>()),
    );
    for seed in [property::seed(0x5b40), property::seed(0x5b41)] {
        property::compare(
            "Control.dll RVA 0x05b40",
            seed,
            256,
            strategy.clone(),
            |(requested, capacity, pad, rows)| {
                let length = if capacity == 0 {
                    0
                } else {
                    pad % (capacity + 1)
                };
                history_packet(requested, length, capacity, pad, rows)
            },
            |inputs| original("history", HISTORY_REQUEST, HISTORY_RESPONSE, inputs),
            run_history,
        );
    }
}
