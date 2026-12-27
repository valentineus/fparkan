use super::{TurretAimReset, TurretModeFields};
use crate::control::device_mode::DeviceModeFields;
use crate::{oracle, property, ControlResourceAccessError};
use fparkan_x87::X87Stack;
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const STEPS: usize = 4;
const ROW_WORDS: usize = 13;
const STACK_OFFSET: usize = (1 + 2 * ROW_WORDS + 1 + STEPS * 3 + 1) * 4;
const REQUEST: usize = STACK_OFFSET + 108;
const STACK_BYTES: usize = 96;
const STEP_BYTES: usize = 2 * ROW_WORDS * 4 + 4 + STACK_BYTES;
const RESPONSE: usize = STEPS * STEP_BYTES + 8 + STACK_BYTES;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Row {
    mode: u32,
    flags: u32,
    raw: [u32; 3],
    cache: [u32; 3],
    elapsed: u32,
    aim: TurretAimReset,
    ready: u32,
    current_tag: u32,
}

impl Row {
    fn fields(self) -> TurretModeFields {
        TurretModeFields {
            flags: self.flags,
            raw: self.raw,
            cache: self.cache,
            cache_elapsed_ms: self.elapsed,
            aim: self.aim,
            ..TurretModeFields::new()
        }
    }

    fn words(self) -> [u32; ROW_WORDS] {
        [
            self.mode,
            self.flags,
            self.raw[0],
            self.raw[1],
            self.raw[2],
            self.cache[0],
            self.cache[1],
            self.cache[2],
            self.elapsed,
            self.aim.ec,
            self.aim.f0,
            self.ready,
            self.current_tag,
        ]
    }

    fn read(words: [u32; ROW_WORDS]) -> Self {
        Self {
            mode: words[0],
            flags: words[1],
            raw: words[2..5].try_into().unwrap(),
            cache: words[5..8].try_into().unwrap(),
            elapsed: words[8],
            aim: TurretAimReset {
                ec: words[9],
                f0: words[10],
            },
            ready: words[11],
            current_tag: words[12],
        }
    }
}

#[derive(Clone, Debug)]
struct Scenario {
    pattern: u32,
    rows: [Row; 2],
    requests: Vec<(u32, u32, bool)>,
    seed: Vec<u32>,
}

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn seeded_stack(seed: &[u32]) -> X87Stack {
    let mut stack = X87Stack::EMPTY;
    for &value in seed {
        stack.fld_m32(value);
    }
    stack
}

fn encode(scenario: Scenario) -> Vec<u8> {
    assert!((1..=STEPS).contains(&scenario.requests.len()) && scenario.seed.len() <= 3);
    let mut packet = vec![0; REQUEST + RESPONSE];
    put(&mut packet, 0, scenario.pattern);
    for (index, row) in scenario.rows.into_iter().enumerate() {
        for (j, value) in row.words().into_iter().enumerate() {
            put(&mut packet, (1 + index * ROW_WORDS + j) * 4, value);
        }
    }
    let count_offset = (1 + 2 * ROW_WORDS) * 4;
    put(&mut packet, count_offset, scenario.requests.len() as u32);
    for (i, (row, mode, via_outer)) in scenario.requests.into_iter().enumerate() {
        let at = count_offset + 4 + i * 12;
        put(&mut packet, at, row);
        put(&mut packet, at + 4, mode);
        put(&mut packet, at + 8, u32::from(via_outer));
    }
    let stack = seeded_stack(&scenario.seed);
    put(&mut packet, STACK_OFFSET, 0x007f);
    put(&mut packet, STACK_OFFSET + 4, u32::from(stack.status));
    put(&mut packet, STACK_OFFSET + 8, u32::from(stack.tags));
    for (i, register) in stack.st.iter().enumerate() {
        let at = STACK_OFFSET + 28 + i * 10;
        packet[at..at + 10].copy_from_slice(register);
    }
    packet
}

fn put_stack(bytes: &mut [u8], offset: usize, stack: &X87Stack) {
    let tags = (0..8).fold(0_u32, |mask, physical| {
        mask | (u32::from((stack.tags >> (physical * 2)) & 3 != 3) << physical)
    });
    for (i, value) in [0x007f, u32::from(stack.status), u32::from(stack.tags), tags]
        .into_iter()
        .enumerate()
    {
        put(bytes, offset + i * 4, value);
    }
    for (i, register) in stack.st.iter().enumerate() {
        let at = offset + 16 + i * 10;
        bytes[at..at + 10].copy_from_slice(register);
    }
}

fn execute(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let (input, output) = packet.split_at_mut(REQUEST);
    let mut rows: [Row; 2] = std::array::from_fn(|i| {
        Row::read(std::array::from_fn(|j| {
            word(input, (1 + i * ROW_WORDS + j) * 4)
        }))
    });
    let count_offset = (1 + 2 * ROW_WORDS) * 4;
    let count = word(input, count_offset) as usize;
    assert!((1..=STEPS).contains(&count));
    assert_eq!(word(input, STACK_OFFSET), 0x007f);
    let mut stack = X87Stack {
        status: word(input, STACK_OFFSET + 4) as u16,
        tags: word(input, STACK_OFFSET + 8) as u16,
        ..X87Stack::EMPTY
    };
    for (i, register) in stack.st.iter_mut().enumerate() {
        let at = STACK_OFFSET + 28 + i * 10;
        register.copy_from_slice(&input[at..at + 10]);
    }
    let mut fields = rows.map(|row| DeviceModeFields::Turret(row.fields()));
    let mut modes = rows.map(|row| Some(row.mode));
    output.fill(0);
    for i in 0..count {
        let at = count_offset + 4 + i * 12;
        let row = word(input, at) as usize;
        let request = word(input, at + 4);
        let via_outer = word(input, at + 8);
        assert!(row < 2 && via_outer <= 1);
        let eax = if via_outer != 0 {
            fields[row]
                .set_mode_600(1, 0, None, &mut modes[row], request, &mut stack)
                .unwrap()
        } else {
            let DeviceModeFields::Turret(turret) = &mut fields[row] else {
                unreachable!()
            };
            turret.set_mode_raw(&mut modes[row], request).unwrap()
        };
        let DeviceModeFields::Turret(turret) = fields[row] else {
            unreachable!()
        };
        rows[row].mode = modes[row].unwrap();
        rows[row].flags = turret.flags;
        rows[row].raw = turret.raw;
        rows[row].cache = turret.cache;
        rows[row].elapsed = turret.cache_elapsed_ms;
        rows[row].aim = turret.aim;
        let at = i * STEP_BYTES;
        for (j, value) in rows.into_iter().flat_map(Row::words).enumerate() {
            put(output, at + j * 4, value);
        }
        let eax_at = at + 2 * ROW_WORDS * 4;
        put(output, eax_at, eax);
        put_stack(output, eax_at + 4, &stack);
    }
    0
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_DEVICE_MODE_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control_device_mode.exe")
        });
    let dll = std::env::var_os("FPARKAN_ORIGINAL_CONTROL_DLL")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy\Control.dll".into());
    let mut command = Command::new(exe);
    command.arg(dll).arg("--turret");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn fixed() -> Vec<Scenario> {
    let base = Row {
        mode: 0x200,
        flags: 0x8122_8004,
        raw: [0x7f80_1234, 0x8000_0000, 1],
        cache: [0xff80_0000, 0x7fc0_1234, 0],
        elapsed: 0x1234_5678,
        aim: TurretAimReset { ec: 5, f0: 9 },
        ready: 0x8765_4301,
        current_tag: 1,
    };
    vec![
        Scenario {
            pattern: 0x8765_4321,
            rows: [
                base,
                Row {
                    current_tag: 24,
                    ..base
                },
            ],
            requests: vec![
                (0, 0x200, false),
                (0, 0xdead_beef, true),
                (0, 0xdead_beef, false),
                (1, 0, true),
            ],
            seed: vec![],
        },
        Scenario {
            pattern: 0x1234_5678,
            rows: [
                Row {
                    mode: u32::MAX,
                    current_tag: 0,
                    ..base
                },
                Row {
                    mode: 0,
                    flags: 0xffff_ffff,
                    current_tag: 0x8000_0000,
                    ..base
                },
            ],
            requests: vec![
                (0, u32::MAX, true),
                (1, 0x8000_0000, false),
                (1, 0x8000_0000, true),
                (0, 0, false),
            ],
            seed: vec![0x3f80_0000, 0x8000_0000],
        },
        Scenario {
            pattern: 0,
            rows: [
                base,
                Row {
                    current_tag: u32::MAX,
                    ..base
                },
            ],
            requests: vec![
                (1, 1, false),
                (0, 0, true),
                (1, 0x200, true),
                (0, 0x200, false),
            ],
            seed: vec![0x7f80_1234],
        },
    ]
}

#[test]
fn recorded_turret_mode_and_dispatch_words() {
    let case = fixed().remove(0);
    let original = case.rows;
    let mut packet = encode(case);
    assert_eq!(execute(&mut packet), 0);
    let output = &packet[REQUEST..];
    // Native 0x28c10 and 0x2ed30 results for equal, changed, repeated,
    // and a second physical row. The phase, cache and ready bytes survive.
    let expected_eax = [0x200, 0x8123_8001, 0xdead_beef, 0x8123_8001];
    for (i, eax) in expected_eax.into_iter().enumerate() {
        let at = i * STEP_BYTES;
        let rows: [Row; 2] = std::array::from_fn(|r| {
            Row::read(std::array::from_fn(|j| {
                word(output, at + (r * ROW_WORDS + j) * 4)
            }))
        });
        let changed = |row: Row, mode| Row {
            mode,
            flags: row.flags | 0x10000,
            aim: TurretAimReset { ec: 3, f0: 0 },
            ..row
        };
        let expected = [
            if i == 0 {
                original[0]
            } else {
                changed(original[0], 0xdead_beef)
            },
            if i == 3 {
                changed(original[1], 0)
            } else {
                original[1]
            },
        ];
        assert_eq!(rows, expected);
        let fp = at + 2 * ROW_WORDS * 4;
        assert_eq!(word(output, fp), eax);
        assert_eq!(
            [
                word(output, fp + 4),
                word(output, fp + 8),
                word(output, fp + 12),
                word(output, fp + 16)
            ],
            [0x007f, 0, 0xffff, 0]
        );
    }
    assert!(output[STEPS * STEP_BYTES..].iter().all(|&byte| byte == 0));
}

#[test]
fn guard_errors_preserve_turret_and_stack() {
    for (factory, expected) in [
        (
            2,
            ControlResourceAccessError::UnsupportedField {
                factory_tag: 2,
                field: "device mode state",
            },
        ),
        (
            24,
            ControlResourceAccessError::UnsupportedField {
                factory_tag: 24,
                field: "device mode state",
            },
        ),
        (
            19,
            ControlResourceAccessError::UnsupportedFactoryTag { factory_tag: 19 },
        ),
        (
            1,
            ControlResourceAccessError::UnsupportedField {
                factory_tag: 1,
                field: "device mode +0x50 (Control+0x28c10)",
            },
        ),
    ] {
        let mut fields = DeviceModeFields::Turret(TurretModeFields::new());
        let before = fields;
        let mut mode = None;
        let mut stack = seeded_stack(&[0x8000_0000]);
        let stack_before = stack;
        assert_eq!(
            fields.set_mode_600(factory, 0, None, &mut mode, 7, &mut stack),
            Err(expected)
        );
        assert_eq!(fields, before);
        assert_eq!(mode, None);
        assert_eq!(stack, stack_before);
    }
}

#[test]
#[ignore = "requires x86 Control device-mode oracle and GOG Control.dll"]
fn turret_fixed_matches_original() {
    let inputs: Vec<_> = fixed().into_iter().map(encode).collect();
    for (input, (code, expected)) in inputs.iter().zip(native(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(execute(&mut actual), code);
        assert_eq!(actual, expected, "input {input:02x?}");
    }
}

// The unknown-selector branch belongs to 0x2c2b0 and has no Rust setter
// equivalent. Observe its native EAX and untouched output/stack separately.
#[test]
#[ignore = "requires x86 Control device-mode oracle and GOG Control.dll"]
fn native_only_dispatcher_selector_misses() {
    let case = fixed().remove(1);
    let stack = seeded_stack(&case.seed);
    let mut expected_stack = [0_u8; STACK_BYTES];
    put_stack(&mut expected_stack, 0, &stack);
    let observations = [
        (0, 0xffff_fb00),
        (2, 0xffff_fb00),
        (0x601, 0x600),
        (0x701, 0x700),
        (u32::MAX, 0xffff_ff00),
    ];
    let inputs: Vec<_> = observations
        .iter()
        .map(|&(selector, _)| {
            let mut packet = encode(case.clone());
            put(&mut packet, (1 + 2 * ROW_WORDS) * 4, 0);
            put(&mut packet, STACK_OFFSET - 4, selector);
            packet
        })
        .collect();
    for ((_, (code, packet)), (selector, eax)) in
        inputs.iter().zip(native(&inputs)).zip(observations)
    {
        assert_eq!(code, 0);
        let output = &packet[REQUEST..];
        let at = STEPS * STEP_BYTES;
        assert!(output[..at].iter().all(|&byte| byte == 0));
        assert_eq!(word(output, at), eax, "selector {selector:#010x}");
        assert_eq!(word(output, at + 4), 0x8765_4321);
        assert_eq!(&output[at + 8..], &expected_stack);
    }
}

#[test]
#[ignore = "requires x86 Control device-mode oracle and GOG Control.dll"]
fn turret_generated_matches_original() {
    let bits = || {
        prop_oneof![
            2 => any::<u32>(),
            4 => proptest::sample::select(vec![0, 1, 0x200, 0x10000, 0x8000_0000,
                0x7f80_0000, 0x7fc0_1234, 0x7f80_1234, u32::MAX]),
        ]
    };
    let row = (
        bits(),
        bits(),
        proptest::array::uniform3(bits()),
        proptest::array::uniform3(bits()),
        bits(),
        bits(),
        bits(),
        bits(),
        bits(),
    )
        .prop_map(
            |(mode, flags, raw, cache, elapsed, ec, f0, ready, current_tag)| Row {
                mode,
                flags,
                raw,
                cache,
                elapsed,
                aim: TurretAimReset { ec, f0 },
                ready,
                current_tag,
            },
        );
    let strategy = (
        any::<u32>(),
        proptest::array::uniform2(row),
        proptest::collection::vec((0u32..2, bits(), any::<bool>()), 1..=STEPS),
        proptest::collection::vec(bits(), 0..=3),
    )
        .prop_map(|(pattern, rows, mut requests, seed)| {
            if requests.len() > 1 && pattern & 1 != 0 {
                requests[1] = requests[0];
            }
            Scenario {
                pattern,
                rows,
                requests,
                seed,
            }
        });
    property::compare(
        "Control.dll RVA 0x28c10 / 0x2ed30 / 0x2c2b0 turret",
        property::seed(0x28c10),
        1024,
        strategy,
        encode,
        native,
        execute,
    );
}
