use super::super::device_index;
use super::*;
use crate::input::manual_keyboard::modifiers::apply_manual_modifiers_f950;
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

#[path = "../../../../../../../tools/oracle/property.rs"]
mod property;

const ROWS: usize = 4;
const EVENTS: usize = 4;
const CALLS: usize = 64;
const PROFILE: usize = super::super::PROFILE_WORDS;
const STEP: usize = 19;
const REQUEST: usize = (PROFILE + 2 * STEP) * 4;
const REPLY_STEP: usize = PROFILE + 17 + CALLS * 4;
const REPLY: usize = 2 * REPLY_STEP * 4;

fn word(bytes: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(bytes[index * 4..index * 4 + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], index: usize, value: u32) {
    bytes[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
}

#[derive(Clone, Copy, Debug)]
struct Row {
    required: u32,
    excluded: [u32; 2],
    exclusions: u32,
    scan: u32,
    state: u32,
    active: u32,
    stamp: u32,
}

#[derive(Clone, Copy, Debug)]
struct Step {
    mouse: u32,
    joy: u32,
    epoch: u32,
    count: u32,
    events: [[u32; 3]; EVENTS],
    mutation: u32,
    target: u32,
    value: u32,
}

#[derive(Clone, Debug)]
struct Scenario {
    counts: [u32; 3],
    modifiers: [u32; 2],
    rows: [Row; 3 * ROWS],
    steps: [Step; 2],
}

fn fixture() -> Scenario {
    let row = Row {
        required: 0,
        excluded: [0; 2],
        exclusions: 0,
        scan: 2,
        state: 1,
        active: 0,
        stamp: 0xcafe,
    };
    let step = Step {
        mouse: 1,
        joy: 1,
        epoch: 7000,
        count: 0,
        events: [[1, 2, 0]; EVENTS],
        mutation: 0,
        target: 0,
        value: 0,
    };
    Scenario {
        counts: [ROWS as u32; 3],
        modifiers: [0, 0],
        rows: [row; 3 * ROWS],
        steps: [step; 2],
    }
}

fn encode(scenario: Scenario) -> Vec<u8> {
    let mut packet = vec![0; REQUEST + REPLY];
    let mut table = ManualProfileTable::default();
    table.words[0x20 / 4] = 0x101;
    table.words[MOD_COUNT] = 2;
    table.words[MOD_CODE..MOD_CODE + 2].copy_from_slice(&[0x2a, 0x1d]);
    table.words[MOD_STATE..MOD_STATE + 2].copy_from_slice(&scenario.modifiers);
    for (device, &count) in scenario.counts.iter().enumerate() {
        table.words[super::super::TABLE_COUNTS[device]] = count;
        for index in 0..ROWS {
            let ordinal = device * ROWS + index;
            let row = scenario.rows[ordinal];
            let first = row_at(device, index);
            let out = &mut table.words[first..first + ROW_WORDS];
            out[0] = device as u32;
            out[1] = row.required;
            out[2..4].copy_from_slice(&row.excluded);
            out[EXCLUDED_COUNT] = row.exclusions;
            out[SCAN] = row.scan;
            out[EVENT_STATE] = row.state;
            out[0x64 / 4] = 2;
            out[0x68 / 4] = 13;
            out[0x70 / 4] = ordinal as u32 + 1;
            out[ACTIVE] = row.active;
            out[STAMP] = row.stamp;
        }
    }
    for (index, &value) in table.words().iter().enumerate() {
        put(&mut packet, index, value);
    }
    for (index, step) in scenario.steps.into_iter().enumerate() {
        let offset = PROFILE + index * STEP;
        for (i, value) in [step.mouse, step.joy, step.epoch, step.count]
            .into_iter()
            .enumerate()
        {
            put(&mut packet, offset + i, value);
        }
        for (i, value) in step.events.into_iter().flatten().enumerate() {
            put(&mut packet, offset + 4 + i, value);
        }
        for (i, value) in [step.mutation, step.target, step.value]
            .into_iter()
            .enumerate()
        {
            put(&mut packet, offset + 16 + i, value);
        }
    }
    packet
}

fn decode_step(packet: &[u8], index: usize) -> Step {
    let offset = PROFILE + index * STEP;
    Step {
        mouse: word(packet, offset),
        joy: word(packet, offset + 1),
        epoch: word(packet, offset + 2),
        count: word(packet, offset + 3),
        events: std::array::from_fn(|event| {
            std::array::from_fn(|field| word(packet, offset + 4 + event * 3 + field))
        }),
        mutation: word(packet, offset + 16),
        target: word(packet, offset + 17),
        value: word(packet, offset + 18),
    }
}

fn decode_table(packet: &[u8]) -> ManualProfileTable {
    let mut table = ManualProfileTable::default();
    for (index, slot) in table.words.iter_mut().enumerate() {
        *slot = word(packet, index);
    }
    table
}

fn simulate(packet: &mut [u8]) -> u32 {
    let mut table = decode_table(packet);
    for owner in 0..2 {
        let step = decode_step(packet, owner);
        let mut input = InputSnapshot {
            mouse_state: step.mouse,
            manual_events: step.events[..step.count as usize].to_vec(),
            ..InputSnapshot::default()
        };
        let mut joy = step.joy;
        let mut epoch = step.epoch;
        let token = if owner == 0 { 0x101 } else { 0x202 };
        if table.owner_token() != token {
            table.set_owner_token(token);
            for device in DEVICES {
                let kind = device_index(device);
                for index in 0..table.row_count(device) {
                    let active = row_at(kind, index) + ACTIVE;
                    if table.words[active] == 1 {
                        table.words[active] = 0;
                    }
                }
            }
        }
        // F100 calls F950 before the row passes. The synthetic modifiers
        // have no links, so only their state words can change here.
        apply_manual_modifiers_f950(&input, &mut table, &epoch).unwrap();
        let mut trace = Vec::new();
        dispatch_manual_rows_f100(
            &mut ManualProfileDispatchContext {
                table: &mut table,
                input: &mut input,
                joystick_state: &mut joy,
                game_epoch: &mut epoch,
            },
            |context, link| {
                let ordinal = device_index(link.source) * ROWS + link.physical_index as usize;
                let epoch = *context.game_epoch;
                let row = context.row_mut(link).unwrap();
                trace.push([ordinal as u32, epoch, row[ACTIVE], row[STAMP]]);
                if trace.len() == 1 {
                    match step.mutation {
                        0 => {}
                        1 => *context.game_epoch = step.value,
                        2 => {
                            let device = step.target as usize / ROWS;
                            let index = step.target as usize % ROWS;
                            context.table.words[row_at(device, index) + ACTIVE] = step.value;
                        }
                        3 => {
                            context.table.words[super::super::TABLE_COUNTS[step.target as usize]] =
                                step.value
                        }
                        4 => {
                            context.input.manual_events =
                                step.events[..step.value as usize].to_vec()
                        }
                        5 => context.input.mouse_state = step.value,
                        6 => *context.joystick_state = step.value,
                        7 => context.table.words[MOD_STATE + step.target as usize] = step.value,
                        _ => unreachable!(),
                    }
                }
                // The controlled FB40 has a zero duration and leaves analog
                // rows active. All other dispatched rows are cleared.
                let row = context.row_mut(link).unwrap();
                if row[ACTIVE] != 2 {
                    row[ACTIVE] = 0;
                }
                Ok::<_, ()>(())
            },
        )
        .unwrap();
        assert!(trace.len() <= CALLS);
        let offset = REQUEST / 4 + owner * REPLY_STEP;
        for (i, &value) in table.words().iter().enumerate() {
            put(packet, offset + i, value);
        }
        for (i, value) in [
            input.mouse_state,
            joy,
            epoch,
            input.manual_events.len() as u32,
        ]
        .into_iter()
        .enumerate()
        {
            put(packet, offset + PROFILE + i, value);
        }
        let mut events = step.events;
        events[..input.manual_events.len()].copy_from_slice(&input.manual_events);
        for (i, value) in events.into_iter().flatten().enumerate() {
            put(packet, offset + PROFILE + 4 + i, value);
        }
        put(packet, offset + PROFILE + 16, trace.len() as u32);
        for (i, value) in trace.into_iter().flatten().enumerate() {
            put(packet, offset + PROFILE + 17 + i, value);
        }
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_WORLD3D_MANUAL_PROFILE_DISPATCH_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/world3d_manual_profile_rows.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut command = Command::new(exe);
    command.current_dir(&root).arg(root.join("World3D.dll"));
    crate::oracle::standalone_results(command, REQUEST, REPLY, inputs)
}

#[test]
fn row_order_gates_and_live_callback() {
    let mut scenario = fixture();
    scenario.rows[0].active = 1;
    scenario.rows[1].active = 2;
    scenario.rows[ROWS].active = 2;
    scenario.rows[2 * ROWS].active = 2;
    scenario.rows[2 * ROWS + 1].active = 1;
    scenario.rows[ROWS].required = 0x2a;
    scenario.modifiers[0] = 1;
    scenario.steps[0].mutation = 1;
    scenario.steps[0].value = 8000;
    scenario.steps[0].count = 2;
    scenario.steps[0].events[1] = [0, 2, 0];
    let mut packet = encode(scenario);
    simulate(&mut packet);
    let out = REQUEST / 4;
    let calls = out + PROFILE + 16;
    assert_eq!(word(&packet, calls), 4);
    let trace: Vec<_> = (0..4).map(|i| word(&packet, calls + 1 + 4 * i)).collect();
    assert_eq!(trace, [8, 4, 0, 9]);
    assert_eq!(word(&packet, calls + 2), 7000);
    assert_eq!(word(&packet, calls + 6), 8000);
}

#[test]
fn modifiers_use_first_match_and_exclusions_allow_missing_codes() {
    let mut table = decode_table(&encode(fixture()));
    let first = row_at(1, 0);
    let mut input = InputSnapshot::default();
    let mut joy = 0;
    let mut epoch = 0;
    let mut context = ManualProfileDispatchContext {
        table: &mut table,
        input: &mut input,
        joystick_state: &mut joy,
        game_epoch: &mut epoch,
    };
    context.words_mut()[MOD_CODE + 1] = 0x2a;
    context.words_mut()[MOD_STATE..MOD_STATE + 2].copy_from_slice(&[0, 1]);
    context.words_mut()[first + 1] = 0x2a;
    assert_eq!(permitted::<()>(&context, 1, 0), Ok(false));
    context.words_mut()[MOD_STATE] = 7;
    assert_eq!(permitted::<()>(&context, 1, 0), Ok(true));
    context.words_mut()[first + 1] = 0x99;
    assert_eq!(permitted::<()>(&context, 1, 0), Ok(false));
    context.words_mut()[first + 1] = 0;
    context.words_mut()[first + EXCLUDED_COUNT] = 2;
    context.words_mut()[first + EXCLUDED_FIRST..first + EXCLUDED_FIRST + 2]
        .copy_from_slice(&[0x99, 0x1d]);
    assert_eq!(permitted::<()>(&context, 1, 0), Ok(true));
    context.words_mut()[first + EXCLUDED_FIRST + 1] = 0x2a;
    assert_eq!(permitted::<()>(&context, 1, 0), Ok(false));
    context.words_mut()[first + EXCLUDED_FIRST + 1] = 0;
    assert_eq!(permitted::<()>(&context, 1, 0), Ok(false));
}

#[test]
fn live_counts_and_queue_are_read_after_each_callback() {
    let mut scenario = fixture();
    scenario.rows[2 * ROWS].active = 2;
    scenario.rows[2 * ROWS + 1].active = 2;
    scenario.rows[ROWS].active = 2;
    scenario.rows[0].active = 1;
    let mut table = decode_table(&encode(scenario));
    let mut input = InputSnapshot {
        manual_events: vec![[1, 2, 1], [1, 2, 2]],
        mouse_state: 1,
        ..InputSnapshot::default()
    };
    let mut joy = 1;
    let mut epoch = 11;
    let mut calls = Vec::new();
    dispatch_manual_rows_f100(
        &mut ManualProfileDispatchContext {
            table: &mut table,
            input: &mut input,
            joystick_state: &mut joy,
            game_epoch: &mut epoch,
        },
        |context, row| {
            calls.push(row);
            if calls.len() == 1 {
                context.words_mut()[super::super::TABLE_COUNTS[2]] = 1;
                context.input.mouse_state = 0;
                *context.game_epoch = 22;
            } else if calls.len() == 3 {
                context.words_mut()[super::super::TABLE_COUNTS[1]] = 2;
                context.input.manual_events.clear();
            }
            Ok::<_, ()>(())
        },
    )
    .unwrap();
    assert_eq!(calls, [link(2, 0), link(0, 0), link(1, 1)]);
    let first = table.physical_row(link(1, 1)).unwrap();
    assert_eq!(first[ACTIVE], 1);
    assert_eq!(first[STAMP], 22);
    assert!(input.manual_events.is_empty());
}

#[test]
fn invalid_counts_and_host_errors_stop_at_the_observed_boundary() {
    let mut scenario = fixture();
    scenario.rows[0].active = 1;
    let mut table = decode_table(&encode(scenario));
    let mut input = InputSnapshot::default();
    let mut joy = 0;
    let mut epoch = 0;
    let mut context = ManualProfileDispatchContext {
        table: &mut table,
        input: &mut input,
        joystick_state: &mut joy,
        game_epoch: &mut epoch,
    };
    context.words_mut()[super::super::TABLE_COUNTS[2]] = 65;
    assert_eq!(
        dispatch_manual_rows_f100(&mut context, |_, _| Ok::<_, ()>(())),
        Err(ManualProfileDispatchError::RowCount {
            device: ManualOwnerDevice::Joystick,
            count: 65,
        })
    );
    context.words_mut()[super::super::TABLE_COUNTS[2]] = u32::MAX;
    assert_eq!(
        dispatch_manual_rows_f100(&mut context, |_, row| {
            assert_eq!(row, link(0, 0));
            Err("host")
        }),
        Err(ManualProfileDispatchError::Host("host"))
    );
    let first = row_at(0, 0);
    context.words_mut()[first + EXCLUDED_FIRST..first + EXCLUDED_COUNT].fill(0x99);
    context.words_mut()[first + EXCLUDED_COUNT] = 21;
    assert_eq!(
        permitted::<()>(&context, 0, 0),
        Err(ManualProfileDispatchError::ExclusionCount {
            row: link(0, 0),
            count: 21,
        })
    );
    context.words_mut()[first + 1] = 0x2a;
    context.words_mut()[MOD_COUNT] = 21;
    assert_eq!(
        permitted::<()>(&context, 0, 0),
        Err(ManualProfileDispatchError::ModifierCount(21))
    );
}

#[test]
#[ignore = "requires x86 dispatch oracle and original GOG World3D.dll"]
fn native_branch_vectors() {
    let mut cases = Vec::new();
    for mutation in 0..=7 {
        let mut scenario = fixture();
        for (i, row) in scenario.rows.iter_mut().enumerate() {
            row.active = (i % 3) as u32;
            row.required = if i % 4 == 0 { 0x2a } else { 0 };
            row.exclusions = u32::from(i % 4 == 1);
            row.excluded[0] = if i % 2 == 0 { 0x1d } else { 0 };
        }
        scenario.modifiers = [1, 0];
        for step in &mut scenario.steps {
            step.count = 4;
            step.events = [[1, 2, 0], [1, 2, 1], [0, 2, 2], [1, 0x2a, 0]];
            step.mutation = mutation;
            step.target = match mutation {
                2 => 3,
                3 => 1,
                _ => 0,
            };
            step.value = match mutation {
                1 => 0x1234_5678,
                2 => 1,
                3 | 4 => 2,
                _ => 0,
            };
        }
        cases.push(encode(scenario));
    }
    for (index, (expected, bytes)) in original(&cases).into_iter().enumerate() {
        let mut actual = cases[index].clone();
        assert_eq!(simulate(&mut actual), expected);
        for i in REQUEST / 4..(REQUEST + REPLY) / 4 {
            assert_eq!(
                word(&actual, i),
                word(&bytes, i),
                "case {index}, reply word {}",
                i - REQUEST / 4
            );
        }
    }
}

fn scan() -> impl Strategy<Value = u32> + Clone {
    proptest::sample::select(vec![0, 2, 3, 0x1d, 0x2a, 0x201, 0x204, 0x1fe, 0x24e])
}

fn modifier_code() -> impl Strategy<Value = u32> + Clone {
    proptest::sample::select(vec![0, 0x1d, 0x2a, 0x99])
}

fn generated_row() -> impl Strategy<Value = Row> + Clone {
    (
        modifier_code(),
        [modifier_code(), modifier_code()],
        0u32..=2,
        scan(),
        0u32..=2,
        0u32..=3,
        any::<u32>(),
    )
        .prop_map(
            |(required, excluded, exclusions, scan, state, active, stamp)| Row {
                required,
                excluded,
                exclusions,
                scan,
                state,
                active,
                stamp,
            },
        )
}

fn generated_step() -> impl Strategy<Value = Step> + Clone {
    let event =
        (0u32..=2, scan(), 0u32..=4).prop_map(|(state, scan, device)| [state, scan, device]);
    (
        0u32..=2,
        0u32..=2,
        any::<u32>(),
        0u32..=EVENTS as u32,
        proptest::collection::vec(event, EVENTS),
        0u32..=7,
        any::<u32>(),
        any::<u32>(),
    )
        .prop_map(
            |(mouse, joy, epoch, count, events, mutation, target, value)| {
                let (target, value) = match mutation {
                    2 => (target % (3 * ROWS as u32), value % 4),
                    3 => (target % 3, value % (ROWS as u32 + 1)),
                    4 => (0, value % (EVENTS as u32 + 1)),
                    7 => (target % 2, value),
                    _ => (0, value),
                };
                Step {
                    mouse,
                    joy,
                    epoch,
                    count,
                    events: events.try_into().expect("fixed event slots"),
                    mutation,
                    target,
                    value,
                }
            },
        )
}

fn generated_scenario() -> impl Strategy<Value = Scenario> + Clone {
    (
        [0u32..=ROWS as u32, 0u32..=ROWS as u32, 0u32..=ROWS as u32],
        [0u32..=2, 0u32..=2],
        proptest::collection::vec(generated_row(), 3 * ROWS),
        [generated_step(), generated_step()],
    )
        .prop_map(|(counts, modifiers, rows, steps)| Scenario {
            counts,
            modifiers,
            rows: rows.try_into().expect("fixed physical rows"),
            steps,
        })
}

#[test]
#[ignore = "requires x86 dispatch oracle and original GOG World3D.dll"]
fn generated_live_rows_match_original() {
    for seed in [property::seed(0xf2c3), 0, 26, u64::MAX] {
        property::compare(
            "World3D.dll RVA 0xf2c3..0xf8d4, shared live profile rows",
            seed,
            128,
            generated_scenario(),
            encode,
            original,
            simulate,
        );
    }
}
