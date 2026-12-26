use super::*;
use std::{path::PathBuf, process::Command};

#[path = "../../../../../../tools/oracle/property.rs"]
mod property;

const KEYS: usize = 700;
const SLOTS: usize = 101;
const STEPS: usize = 4;
const STATE: usize = 16 + KEYS + 12 * SLOTS;
const REQUEST: usize = STATE + 12 * STEPS;
const RESPONSE: usize = STATE * STEPS;

// The Win32 message words belong to the oracle fixture. The public provider
// accepts a physical edge and scan code.
#[derive(Clone, Copy, Debug)]
struct Operation {
    kind: u32,
    wparam: u32,
    lparam: u32,
}

#[derive(Clone, Debug)]
struct Case {
    enabled: u32,
    active: u32,
    mouse: u32,
    count: u32,
    key_pattern: u8,
    key_seed: u32,
    queue_seed: u32,
    operations: [Operation; STEPS],
}

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn next_word(state: &mut u32) -> u32 {
    *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    *state
}

fn packet(case: Case) -> Vec<u8> {
    assert!(case.count as usize <= SLOTS);
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, value) in [case.enabled, case.active, case.mouse, case.count]
        .into_iter()
        .enumerate()
    {
        put(&mut bytes, 4 * i, value);
    }
    let mut key_seed = case.key_seed;
    for key in &mut bytes[16..16 + KEYS] {
        let random = next_word(&mut key_seed);
        *key = match case.key_pattern {
            0..=2 => case.key_pattern,
            3 => match random >> 29 {
                0 => 255,
                1 => 2,
                2 | 3 => 1,
                _ => 0,
            },
            _ => random as u8,
        };
    }
    let mut queue_seed = case.queue_seed;
    for row in 0..case.count as usize {
        for column in 0..3 {
            put(
                &mut bytes,
                16 + KEYS + 12 * row + 4 * column,
                next_word(&mut queue_seed),
            );
        }
    }
    for (i, operation) in case.operations.into_iter().enumerate() {
        let offset = STATE + 12 * i;
        put(&mut bytes, offset, operation.kind);
        put(&mut bytes, offset + 4, operation.wparam);
        put(&mut bytes, offset + 8, operation.lparam);
    }
    bytes
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let count = word(bytes, 12) as usize;
    assert!(count <= SLOTS);
    let mut input = InputSnapshot {
        keyboard_enabled: word(bytes, 0),
        active: word(bytes, 4),
        mouse_state: word(bytes, 8),
        ..InputSnapshot::default()
    };
    input.keys.copy_from_slice(&bytes[16..16 + KEYS]);
    input.manual_events = (0..count)
        .map(|i| std::array::from_fn(|j| word(bytes, 16 + KEYS + 12 * i + 4 * j)))
        .collect();
    bytes[REQUEST..].fill(0);
    for step in 0..STEPS {
        let offset = STATE + 12 * step;
        let kind = word(bytes, offset);
        let scan = ((word(bytes, offset + 8) >> 16) & 0x1ff) as u16;
        match kind {
            0 => input.queue_manual_key_down_10e90(scan),
            1 => input.queue_manual_key_up_10e90(scan),
            2 => input.clear_manual_input_prefix_11200(),
            _ => panic!("invalid fixture operation {kind}"),
        }
        let snapshot = &mut bytes[REQUEST + step * STATE..][..STATE];
        for (i, value) in [
            input.keyboard_enabled,
            input.active,
            input.mouse_state,
            input.manual_events.len() as u32,
        ]
        .into_iter()
        .enumerate()
        {
            put(snapshot, 4 * i, value);
        }
        snapshot[16..16 + KEYS].copy_from_slice(&input.keys);
        for (i, row) in input.manual_events.iter().enumerate() {
            for (j, &value) in row.iter().enumerate() {
                put(snapshot, 16 + KEYS + 12 * i + 4 * j, value);
            }
        }
    }
    0
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_WORLD3D_MANUAL_KEYBOARD_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/world3d_manual_keyboard.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut command = Command::new(exe);
    command
        .current_dir(&root)
        .arg(root.join("World3D.dll"))
        .arg("--events");
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn operation(kind: u32, scan: u32, noise: u32, wparam: u32) -> Operation {
    Operation {
        kind,
        wparam,
        lparam: (noise & !(0x1ff << 16)) | ((scan & 0x1ff) << 16),
    }
}

#[test]
fn keyboard_edges_respect_raw_keys_lock_and_queue_capacity() {
    for enabled in [0, 1, 2, u32::MAX] {
        for key in [0, 1, 2, 255] {
            let mut input = InputSnapshot {
                keyboard_enabled: enabled,
                active: 0,
                mouse_state: 0x7654_3210,
                ..InputSnapshot::default()
            };
            input.keys[0x102] = key;
            let initial = input.clone();
            input.queue_manual_key_down_10e90(0x302);
            let accepted = enabled != 0 && key != 1;
            assert_eq!(
                input.manual_events,
                if accepted {
                    vec![[1, 0x102, 0]]
                } else {
                    vec![]
                }
            );
            assert_eq!(input.keys[0x102], if accepted { 1 } else { key });
            let prior_count = input.manual_events.len();
            input.queue_manual_key_down_10e90(0x102);
            assert_eq!(input.manual_events.len(), prior_count);
            input.queue_manual_key_up_10e90(0x102);
            input.queue_manual_key_up_10e90(0x102);
            assert_eq!(&input.manual_events[prior_count..], &[[0, 0x102, 0]; 2]);
            assert_eq!(input.keys[0x102], 0);
            input.clear_manual_input_prefix_11200();
            assert!(input.manual_events.is_empty());
            assert_eq!(input.mouse_state, 0);
            assert_eq!(input.active, initial.active);
            assert_eq!(input.keyboard_enabled, initial.keyboard_enabled);
            let mut expected_keys = initial.keys;
            expected_keys[0x102] = 0;
            assert_eq!(input.keys, expected_keys);
        }
    }
    for count in [99, 100, 101] {
        let mut input = InputSnapshot {
            manual_events: vec![[7, 8, 9]; count],
            ..InputSnapshot::default()
        };
        let initial = input.clone();
        input.queue_manual_key_up_10e90(0);
        if count == 99 {
            assert_eq!(&input.manual_events[..99], &initial.manual_events);
            assert_eq!(input.manual_events[99], [0, 0, 0]);
        } else {
            assert_eq!(input, initial);
        }
    }
}

#[test]
fn clear_preserves_keys_and_allows_following_edges_at_capacity() {
    let mut input = InputSnapshot {
        keyboard_enabled: 0,
        active: 0,
        mouse_state: u32::MAX,
        manual_events: vec![[7, 8, 9]; 100],
        ..InputSnapshot::default()
    };
    input.keys[0x100] = 2;
    input.queue_manual_key_down_10e90(0x100);
    assert_eq!(input.keys[0x100], 2);
    input.clear_manual_input_prefix_11200();
    assert_eq!(input.keys[0x100], 2);
    assert_eq!(input.mouse_state, 0);
    assert!(input.manual_events.is_empty());
    input.queue_manual_key_up_10e90(0x100);
    input.std_unlock_keyboard();
    input.queue_manual_key_down_10e90(0x100);
    assert_eq!(input.manual_events, [[0, 0x100, 0], [1, 0x100, 0]]);
    input.clear_manual_input_prefix_11200();
    input.queue_manual_key_down_10e90(0x100);
    assert!(input.manual_events.is_empty());
    input.queue_manual_key_up_10e90(0x100);
    assert_eq!(input.manual_events, [[0, 0x100, 0]]);
}

fn fixed_cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for count in [0, 1, 98, 99, 100, 101] {
        for enabled in [0, 1, 2] {
            for key_pattern in [0, 1, 2, 3] {
                for scan in [2, 4, 3, 0x102, 0x1ff] {
                    let sequences = [
                        [
                            operation(0, scan, 0x4000_0001, 0x1234),
                            operation(0, scan, 0xc000_0001, 0xffff_ffff),
                            operation(1, scan, 0xc000_0001, 0),
                            operation(2, 0, 0, 0),
                        ],
                        [
                            operation(2, 0, 0, 0),
                            operation(0, scan, 0x4000_0001, 0x1234),
                            operation(0, scan, 0xc000_0001, 0xffff_ffff),
                            operation(1, scan, 0xc000_0001, 0),
                        ],
                        [
                            operation(0, scan, 0x4000_0001, 0x1234),
                            operation(2, 0, 0, 0),
                            operation(1, scan, 0xc000_0001, 0),
                            operation(0, scan, 0xc000_0001, 0xffff_ffff),
                        ],
                    ];
                    for operations in sequences {
                        cases.push(Case {
                            enabled,
                            active: u32::from(count % 2 != 0),
                            mouse: 0xdead_beef,
                            count,
                            key_pattern,
                            key_seed: 0x1234_5678,
                            queue_seed: 0x8765_4321,
                            operations,
                        });
                    }
                }
            }
        }
    }
    cases
}

#[test]
#[ignore = "requires the x86 keyboard oracle and GOG World3D.dll"]
fn fixed_events_match_original() {
    let cases = fixed_cases();
    let inputs: Vec<_> = cases.iter().cloned().map(packet).collect();
    for (i, (input, (code, expected))) in inputs.iter().zip(native(&inputs)).enumerate() {
        let mut actual = input.clone();
        assert_eq!(run_packet(&mut actual), code);
        if let Some(offset) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
            panic!(
                "fixed keyboard case {i}, byte {offset:#x}, input {:?}, original {:#04x}, Rust {:#04x}",
                cases[i], expected[offset], actual[offset]
            );
        }
    }
}

#[test]
#[ignore = "requires the x86 keyboard oracle and GOG World3D.dll"]
fn generated_events_match_original() {
    use proptest::{array::uniform4, prelude::*, sample};

    let flag = || prop_oneof![3 => sample::select(vec![0, 1, 2, u32::MAX]), 1 => any::<u32>()];
    let scan = || {
        prop_oneof![
            4 => sample::select(vec![0, 2, 3, 4, 0xff, 0x100, 0x102, 0x1ff]),
            1 => 0u32..=0x1ff,
        ]
    };
    let op = || {
        (0u32..=2, scan(), any::<u32>(), any::<u32>())
            .prop_map(|(kind, scan, noise, wparam)| operation(kind, scan, noise, wparam))
    };
    let sequence = prop_oneof![
        3 => uniform4(op()),
        3 => (scan(), any::<u32>(), any::<u32>()).prop_map(|(scan, noise, wparam)| [
            operation(0, scan, noise, wparam), operation(0, scan, noise ^ 0xc000_0000, wparam),
            operation(1, scan, noise, wparam), operation(2, 0, 0, 0),
        ]),
        2 => (scan(), any::<u32>(), any::<u32>()).prop_map(|(scan, noise, wparam)| [
            operation(2, 0, 0, 0), operation(1, scan, noise, wparam),
            operation(1, scan, noise, wparam), operation(0, scan, noise, wparam),
        ]),
        1 => (scan(), any::<u32>(), any::<u32>()).prop_map(|(scan, noise, wparam)| [
            operation(0, scan, noise, wparam), operation(2, 0, 0, 0),
            operation(1, scan, noise, wparam), operation(0, scan, noise, wparam),
        ]),
    ];
    let count = prop_oneof![
        4 => sample::select(vec![0, 1, 2, 98, 99, 100, 101]),
        1 => 0u32..=101,
    ];
    let strategy = (
        flag(),
        flag(),
        any::<u32>(),
        count,
        0u8..=4,
        any::<u32>(),
        any::<u32>(),
        sequence,
    )
        .prop_map(
            |(enabled, active, mouse, count, key_pattern, key_seed, queue_seed, operations)| Case {
                enabled,
                active,
                mouse,
                count,
                key_pattern,
                key_seed,
                queue_seed,
                operations,
            },
        );
    for seed in [property::seed(0x10e90), 0, u64::MAX] {
        property::compare(
            "World3D.dll RVA 0x10e90 keyboard and 0x11200 prefix",
            seed,
            1024,
            strategy.clone(),
            packet,
            native,
            run_packet,
        );
    }
}
