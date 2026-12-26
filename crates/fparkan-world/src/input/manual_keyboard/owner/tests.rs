use super::*;

mod handoff;
use std::{path::PathBuf, process::Command};

#[path = "../../../../../../tools/oracle/property.rs"]
mod property;

const COUNTS: [[usize; 3]; 3] = [[26, 8, 4], [31, 8, 4], [35, 8, 4]];
const DEVICES: [ManualOwnerDevice; 3] = [
    ManualOwnerDevice::Keyboard,
    ManualOwnerDevice::Mouse,
    ManualOwnerDevice::Joystick,
];
const SCALARS: usize = 17;
const SNAPSHOT: usize = SCALARS + 70 + 2 * 128;
const STEP: usize = SNAPSHOT;
const STEPS: usize = 4;
const REQUEST: usize = 4 * (19 + 11 * STEPS);
const RESPONSE: usize = 4 * (SNAPSHOT + STEPS * STEP);

#[derive(Clone, Copy, Debug)]
struct Operation {
    selector: u32,
    argument: u32,
    serial: u32,
    mutations: u32,
    clear_serial: u32,
    clear_profile: i32,
    clear_pose: u32,
    dispatch_timers: [u32; 2],
    dispatch_gates: [u8; 3],
    dispatch_serial: u32,
}

#[derive(Clone, Debug)]
struct Case {
    stock: u32,
    profile: i32,
    time: u32,
    serial: u32,
    world_serial: u32,
    gates: [u8; 3],
    timers: [u32; 2],
    pose_words: [u32; 2],
    pose_bytes: [u8; 2],
    pose_reference: u32,
    device_pose_pending: u8,
    shared: [u32; 3],
    seed: u32,
    operations: [Operation; STEPS],
}

fn word(bytes: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(bytes[4 * index..4 * index + 4].try_into().unwrap())
}

fn put_words(bytes: &mut [u8], words: impl IntoIterator<Item = u32>) {
    for (slot, value) in bytes.chunks_exact_mut(4).zip(words) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
}

fn packed_gates(gates: [u8; 3]) -> u32 {
    u32::from(gates[0]) | (u32::from(gates[1]) << 8) | (u32::from(gates[2]) << 16)
}

fn packet(case: Case) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    let mut words = vec![
        case.stock,
        case.profile as u32,
        case.time,
        case.serial,
        case.world_serial,
        u32::from(case.gates[0]),
        u32::from(case.gates[1]),
        u32::from(case.gates[2]),
        case.timers[0],
        case.timers[1],
        case.pose_words[0],
        case.pose_words[1],
        u32::from(u16::from_le_bytes(case.pose_bytes)),
        case.pose_reference,
        u32::from(case.device_pose_pending),
        case.shared[0],
        case.shared[1],
        case.shared[2],
        case.seed,
    ];
    for op in case.operations {
        words.extend([
            op.selector,
            op.argument,
            op.serial,
            op.mutations,
            op.clear_serial,
            op.clear_profile as u32,
            op.clear_pose,
            op.dispatch_timers[0],
            op.dispatch_timers[1],
            packed_gates(op.dispatch_gates),
            op.dispatch_serial,
        ]);
    }
    assert_eq!(4 * words.len(), REQUEST);
    put_words(&mut bytes[..REQUEST], words);
    bytes
}

// Native calls use the real 0x11830 and 0xf100. For a nonnegative profile,
// keep the dispatch gate closed. A negative profile makes 0xf100 return.
fn native_case(mut case: Case) -> Case {
    if case.profile >= 0 {
        case.gates[2] = 0;
    }
    for op in &mut case.operations {
        op.mutations = 0;
    }
    case
}

fn operation(argument: u32, serial: u32) -> Operation {
    Operation {
        selector: 1,
        argument,
        serial,
        mutations: 0,
        clear_serial: serial,
        clear_profile: 0,
        clear_pose: 0,
        dispatch_timers: [0; 2],
        dispatch_gates: [0; 3],
        dispatch_serial: serial,
    }
}

fn axis_row(active: u32, started: u32) -> ManualAxisRow {
    ManualAxisRow {
        scan: 0,
        transition_kind: 0,
        command: 0,
        value: 0,
        baseline: 0,
        duration: 0,
        active,
        started,
    }
}

struct Profile {
    keyboard: Vec<ManualKeyboardBinding<()>>,
    mouse: Vec<ManualAxisRow>,
    joystick: Vec<ManualAxisRow>,
}

struct Profiles([Profile; 3]);

impl Profiles {
    fn new(seed: u32) -> Self {
        let mut ordinal = 0u32;
        let mut next = || {
            let pattern = (seed.wrapping_add(5u32.wrapping_mul(ordinal))) & 7;
            let active = match pattern {
                0 | 1 => 1,
                2 => 2,
                3 => u32::MAX,
                _ => 0,
            };
            let stamp = seed ^ 0x9e37_79b9u32.wrapping_mul(ordinal + 1);
            ordinal += 1;
            (active, stamp)
        };
        let profiles = std::array::from_fn(|id| {
            let keyboard = (0..COUNTS[id][0])
                .map(|_| {
                    let (active, stamped_at) = next();
                    ManualKeyboardBinding {
                        code: 0,
                        event_state: 0,
                        required_modifier: 0,
                        excluded_modifiers: Box::new([]),
                        active,
                        stamped_at,
                        command: (),
                    }
                })
                .collect();
            let mouse = (0..COUNTS[id][1])
                .map(|_| {
                    let (active, stamp) = next();
                    axis_row(active, stamp)
                })
                .collect();
            let joystick = (0..COUNTS[id][2])
                .map(|_| {
                    let (active, stamp) = next();
                    axis_row(active, stamp)
                })
                .collect();
            Profile {
                keyboard,
                mouse,
                joystick,
            }
        });
        assert_eq!(ordinal, 128);
        Self(profiles)
    }

    fn append_snapshot(&self, words: &mut Vec<u32>) {
        for profile in &self.0 {
            for row in &profile.keyboard {
                words.extend([row.active, row.stamped_at]);
            }
            for rows in [&profile.mouse, &profile.joystick] {
                for row in rows {
                    words.extend([row.active, row.started]);
                }
            }
        }
    }
}

impl ManualOwnerRows for Profiles {
    fn visit_pending(
        &mut self,
        profile: i32,
        device: ManualOwnerDevice,
        visit: &mut dyn FnMut(&mut u32),
    ) -> bool {
        let Some(profile_rows) = self.0.get_mut(profile as usize) else {
            return false;
        };
        ManualOwnerProfile {
            id: profile,
            keyboard: &mut profile_rows.keyboard,
            mouse: &mut profile_rows.mouse,
            joystick: &mut profile_rows.joystick,
        }
        .visit_pending(profile, device, visit)
    }
}

fn scalars(owner: &ManualOwnerState, world: &ManualOwnerWorld) -> [u32; SCALARS] {
    [
        owner.profile_id as u32,
        owner.owner_time,
        owner.input_serial,
        world.input_serial,
        u32::from(owner.permit),
        u32::from(owner.axis),
        u32::from(owner.dispatch),
        owner.timer_34,
        owner.timer_38,
        owner.flags.owner_pose_words[0],
        owner.flags.owner_pose_words[1],
        u32::from(u16::from_le_bytes(owner.flags.owner_pose_bytes)),
        owner.flags.owner_pose_reference,
        u32::from(owner.flags.device_pose_pending),
        world.shared_input_words[0],
        world.shared_input_words[1],
        world.shared_input_words[2],
    ]
}

fn snapshot(owner: &ManualOwnerState, world: &ManualOwnerWorld, profiles: &Profiles) -> Vec<u32> {
    let mut words = Vec::with_capacity(SNAPSHOT);
    words.extend(scalars(owner, world));
    words.extend(owner.flags.rows.map(u32::from_le_bytes));
    profiles.append_snapshot(&mut words);
    assert_eq!(words.len(), SNAPSHOT);
    words
}

struct Host {
    operation: Operation,
    traces: Vec<Vec<u32>>,
    fail: Option<u32>,
}

impl Host {
    fn new(operation: Operation) -> Self {
        Self {
            operation,
            traces: Vec::new(),
            fail: None,
        }
    }

    fn record<Rows: ManualOwnerRows + ?Sized>(
        &mut self,
        kind: u32,
        context: &mut ManualOwnerContext<'_, Rows>,
    ) -> Result<(), &'static str> {
        let mut trace = vec![0; 1 + SCALARS + 9];
        trace[0] = kind;
        trace[1..1 + SCALARS].copy_from_slice(&scalars(context.owner, context.world));
        let mut pos = 1 + SCALARS;
        for profile in 0..3 {
            for device in DEVICES {
                let mut first = None;
                assert!(context.rows.visit_pending(profile, device, &mut |pending| {
                    if first.is_none() {
                        first = Some(*pending);
                    }
                }));
                trace[pos] = first.unwrap();
                pos += 1;
            }
        }
        self.traces.push(trace);
        if self.fail == Some(kind) {
            Err("host failure")
        } else {
            Ok(())
        }
    }
}

impl<Rows: ManualOwnerRows + ?Sized> ManualOwnerTickHost<Rows> for Host {
    type Error = &'static str;

    fn clear_keyboard_11830(
        &mut self,
        context: &mut ManualOwnerContext<'_, Rows>,
    ) -> Result<(), Self::Error> {
        self.record(1, context)?;
        let op = self.operation;
        if op.mutations & 1 != 0 {
            context.world.input_serial = op.clear_serial;
            context.owner.profile_id = op.clear_profile;
            context.owner.flags.owner_pose_reference = op.clear_pose;
            context.input.mouse_state = op.clear_pose;
            context.input.manual_events.push([op.clear_serial, 0, 0]);
        }
        Ok(())
    }

    fn dispatch_f100(
        &mut self,
        context: &mut ManualOwnerContext<'_, Rows>,
    ) -> Result<(), Self::Error> {
        self.record(2, context)?;
        let op = self.operation;
        if op.mutations & 2 != 0 {
            [context.owner.timer_34, context.owner.timer_38] = op.dispatch_timers;
            [
                context.owner.permit,
                context.owner.axis,
                context.owner.dispatch,
            ] = op.dispatch_gates;
            context.world.input_serial = op.dispatch_serial;
        }
        Ok(())
    }

    fn event_b300(
        &mut self,
        context: &mut ManualOwnerContext<'_, Rows>,
        argument: u32,
    ) -> Result<(), Self::Error> {
        self.record(3, context)?;
        // The native fixture selects B300's nonzero argument, negative-profile branch.
        assert_eq!(argument, 1);
        assert!(context.owner.profile_id < 0);
        context.owner.flags.rows.fill([1, 1, 1, 0]);
        Ok(())
    }
}

fn run_packet(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let b = &bytes[..REQUEST];
    let mut owner = ManualOwnerState {
        flags: ManualFlagState {
            rows: std::array::from_fn(|row| {
                (word(b, 18) ^ 0x0101_0101u32.wrapping_mul(row as u32 + 1)).to_le_bytes()
            }),
            owner_pose_words: [word(b, 10), word(b, 11)],
            owner_pose_bytes: (word(b, 12) as u16).to_le_bytes(),
            owner_pose_reference: word(b, 13),
            device_pose_pending: word(b, 14) as u8,
        },
        profile_id: word(b, 1) as i32,
        owner_time: word(b, 2),
        input_serial: word(b, 3),
        permit: word(b, 5) as u8,
        axis: word(b, 6) as u8,
        dispatch: word(b, 7) as u8,
        timer_34: word(b, 8),
        timer_38: word(b, 9),
    };
    let mut world = ManualOwnerWorld {
        input_serial: word(b, 4),
        shared_input_words: [word(b, 15), word(b, 16), word(b, 17)],
    };
    let mut profiles = Profiles::new(word(b, 18));
    let mut input = InputSnapshot::default();
    let operations: [Operation; STEPS] = std::array::from_fn(|i| {
        let n = 19 + i * 11;
        let gates = word(b, n + 9).to_le_bytes();
        Operation {
            selector: word(b, n),
            argument: word(b, n + 1),
            serial: word(b, n + 2),
            mutations: word(b, n + 3),
            clear_serial: word(b, n + 4),
            clear_profile: word(b, n + 5) as i32,
            clear_pose: word(b, n + 6),
            dispatch_timers: [word(b, n + 7), word(b, n + 8)],
            dispatch_gates: [gates[0], gates[1], gates[2]],
            dispatch_serial: word(b, n + 10),
        }
    });
    let mut output = vec![0; RESPONSE / 4];
    output[..SNAPSHOT].copy_from_slice(&snapshot(&owner, &world, &profiles));
    for (i, op) in operations.into_iter().enumerate() {
        world.input_serial = op.serial;
        let mut host = Host::new(op);
        let mut context = ManualOwnerContext {
            owner: &mut owner,
            world: &mut world,
            input: &mut input,
            rows: &mut profiles,
        };
        if op.selector == u32::MAX {
            reset_manual_owner_eb70(&mut context).unwrap();
        } else {
            manual_owner_event_ec80(&mut context, op.selector, op.argument, &mut host).unwrap();
        }
        let step = &mut output[SNAPSHOT + i * STEP..][..STEP];
        // Native calls remain real. Host tests separately check callback ordering.
        step.copy_from_slice(&snapshot(&owner, &world, &profiles));
    }
    put_words(&mut bytes[REQUEST..], output);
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
        .arg("--owner");
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn base(stock: u32) -> Case {
    let mut first = operation(101, 53);
    first.mutations = 3;
    first.clear_serial = 54;
    first.clear_profile = ((stock + 1) % 3) as i32;
    first.clear_pose = 0xfeed_beef;
    first.dispatch_timers = [1, 2];
    first.dispatch_gates = [2, 0, 255];
    first.dispatch_serial = 55;
    Case {
        stock,
        profile: stock as i32,
        time: 0,
        serial: 50,
        world_serial: 50,
        gates: [0, 0, 0],
        timers: [2, 2],
        pose_words: [0x1122_3344, 0x5566_7788],
        pose_bytes: [0x99, 0xaa],
        pose_reference: 0x1234_5678,
        device_pose_pending: 0x71,
        shared: [0x1111, 0x2222, 0x3333],
        seed: 0x1234_5678,
        operations: [
            operation(100, 50),
            operation(100, 51),
            first,
            Operation {
                selector: u32::MAX,
                ..operation(0, 55)
            },
        ],
    }
}

fn fixed_cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for stock in 0..3 {
        // Closed dispatch, duplicate time with changed serial, a gap and callbacks.
        cases.push(base(stock));
        let mut wrap = base(stock);
        wrap.serial = u32::MAX;
        wrap.world_serial = u32::MAX;
        wrap.gates = [2, 255, 2];
        wrap.timers = [0, u32::MAX];
        wrap.operations = [
            operation(1, 0),
            operation(2, 2),
            operation(2, u32::MAX),
            Operation {
                selector: u32::MAX,
                ..operation(3, 0)
            },
        ];
        cases.push(wrap);

        let mut negative = base(stock);
        negative.profile = -1;
        negative.gates = [1, 1, 1];
        negative.operations = [
            Operation {
                selector: 4,
                ..operation(1, 50)
            },
            Operation {
                selector: u32::MAX,
                ..operation(0, 50)
            },
            Operation {
                selector: 2,
                ..operation(0, 99)
            },
            operation(1, 52),
        ];
        cases.push(negative);

        let mut reread = base(stock);
        reread.gates = [255, 2, 1];
        reread.timers = [1, 1];
        reread.operations[0] = reread.operations[2];
        reread.operations[0].argument = 1;
        reread.operations[0].serial = 52;
        reread.operations[0].clear_serial = u32::MAX;
        reread.operations[0].clear_profile = -1;
        reread.operations[0].dispatch_timers = [0, 1];
        reread.operations[0].dispatch_gates = [0, 2, 0];
        reread.operations[1] = operation(1, 0);
        reread.operations[2] = operation(2, 0);
        reread.operations[3] = operation(3, 2);
        cases.push(reread);
    }
    cases.into_iter().map(native_case).collect()
}

#[test]
fn b270_initializes_schedule_without_replacing_flag_state() {
    let flags = ManualFlagState {
        rows: [[0x91; 4]; 0x46],
        owner_pose_words: [7, 8],
        owner_pose_bytes: [9, 10],
        owner_pose_reference: 11,
        device_pose_pending: 12,
    };
    let owner = ManualOwnerState::from_b270(flags);
    assert_eq!(owner.profile_id, -1);
    assert_eq!(
        (
            owner.owner_time,
            owner.input_serial,
            owner.timer_34,
            owner.timer_38
        ),
        (0, 0, 0, 0)
    );
    assert_eq!((owner.permit, owner.axis, owner.dispatch), (1, 1, 1));
    assert_eq!(owner.flags.rows[0], [0x91; 4]);
    assert_eq!(owner.flags.owner_pose_words, [7, 8]);
    assert_eq!(owner.flags.owner_pose_bytes, [9, 10]);
    assert_eq!(owner.flags.owner_pose_reference, 11);
}

#[test]
fn callbacks_share_rows_input_and_resampled_owner_state() {
    let mut owner = ManualOwnerState::from_b270(ManualFlagState {
        rows: [[4; 4]; 0x46],
        owner_pose_words: [7, 8],
        owner_pose_bytes: [9, 10],
        owner_pose_reference: 11,
        device_pose_pending: 12,
    });
    owner.profile_id = 0;
    owner.input_serial = 50;
    owner.timer_34 = 3;
    owner.timer_38 = 3;
    let mut world = ManualOwnerWorld {
        input_serial: 52,
        shared_input_words: [1, 2, 3],
    };
    let mut profiles = Profiles::new(0);
    let mut input = InputSnapshot::default();
    let mut op = operation(1, 52);
    op.mutations = 3;
    op.clear_serial = u32::MAX;
    op.clear_profile = 2;
    op.clear_pose = 0xfeed_beef;
    op.dispatch_timers = [1, 2];
    op.dispatch_gates = [2, 0, 255];
    op.dispatch_serial = 55;
    let mut host = Host::new(op);
    manual_owner_event_ec80(
        &mut ManualOwnerContext {
            owner: &mut owner,
            world: &mut world,
            input: &mut input,
            rows: &mut profiles,
        },
        1,
        1,
        &mut host,
    )
    .unwrap();
    assert_eq!(host.traces.len(), 2);
    assert_eq!(&host.traces[0][..5], &[1, 0, 1, 50, 52]);
    assert_eq!(&host.traces[1][..5], &[2, 2, 1, u32::MAX, u32::MAX]);
    assert_eq!(owner.flags.owner_pose_reference, 0);
    assert_eq!(world.shared_input_words, [0; 3]);
    assert_eq!(world.input_serial, 55);
    assert_eq!(owner.input_serial, u32::MAX);
    assert_eq!((owner.timer_34, owner.timer_38), (0, 1));
    assert_eq!((owner.permit, owner.axis, owner.dispatch), (1, 0, 255));
    assert_eq!(input.mouse_state, 0xfeed_beef);
    assert_eq!(input.manual_events, [[u32::MAX, 0, 0]]);
}

#[test]
fn missing_profile_preserves_the_reset_prefix() {
    let mut owner = ManualOwnerState::from_b270(ManualFlagState {
        rows: [[4; 4]; 0x46],
        owner_pose_words: [7, 8],
        owner_pose_bytes: [9, 10],
        owner_pose_reference: 11,
        device_pose_pending: 12,
    });
    owner.profile_id = 0;
    owner.input_serial = 50;
    let mut world = ManualOwnerWorld {
        input_serial: 52,
        shared_input_words: [1, 2, 3],
    };
    let mut profiles = Profiles::new(0);
    let mut input = InputSnapshot::default();
    let mut op = operation(1, 52);
    op.mutations = 1;
    op.clear_serial = 53;
    op.clear_profile = 9;
    let mut host = Host::new(op);
    let result = manual_owner_event_ec80(
        &mut ManualOwnerContext {
            owner: &mut owner,
            world: &mut world,
            input: &mut input,
            rows: &mut profiles,
        },
        1,
        1,
        &mut host,
    );
    assert_eq!(
        result,
        Err(ManualOwnerTickError::Profile(MissingManualOwnerProfile {
            profile: 9,
            device: ManualOwnerDevice::Keyboard,
        }))
    );
    assert_eq!(host.traces.len(), 1);
    assert_eq!(owner.input_serial, 50);
    assert_eq!(owner.flags.owner_pose_words, [0; 2]);
    assert_eq!(world.shared_input_words, [0; 3]);
}

#[test]
fn host_failures_leave_exactly_the_stores_before_the_call() {
    for failure in [1, 2, 3] {
        let mut owner = ManualOwnerState {
            flags: ManualFlagState {
                rows: [[4; 4]; 0x46],
                owner_pose_words: [7, 8],
                owner_pose_bytes: [9, 10],
                owner_pose_reference: 11,
                device_pose_pending: 12,
            },
            profile_id: if failure == 3 { -1 } else { 0 },
            owner_time: 0,
            input_serial: 5,
            permit: 0,
            axis: 0,
            dispatch: 1,
            timer_34: 1,
            timer_38: 1,
        };
        let mut world = ManualOwnerWorld {
            input_serial: 7,
            shared_input_words: [1, 2, 3],
        };
        let mut profiles = Profiles::new(3);
        let mut input = InputSnapshot::default();
        let mut host = Host::new(operation(42, 7));
        host.fail = Some(failure);
        let selector = if failure == 3 { 4 } else { 1 };
        let result = manual_owner_event_ec80(
            &mut ManualOwnerContext {
                owner: &mut owner,
                world: &mut world,
                input: &mut input,
                rows: &mut profiles,
            },
            selector,
            1,
            &mut host,
        );
        assert_eq!(result, Err(ManualOwnerTickError::Host("host failure")));
        assert_eq!(host.traces.len(), if failure == 2 { 2 } else { 1 });
        assert_eq!((owner.timer_34, owner.timer_38), (1, 1));
        match failure {
            1 => {
                assert_eq!(owner.owner_time, 1);
                assert_eq!(owner.input_serial, 5);
                assert_eq!(owner.flags.owner_pose_words, [0; 2]);
                assert_eq!(owner.flags.owner_pose_bytes, [0; 2]);
                assert_eq!(owner.flags.owner_pose_reference, 0);
                assert_eq!(world.shared_input_words, [1, 2, 3]);
            }
            2 => {
                assert_eq!(owner.owner_time, 1);
                assert_eq!(owner.input_serial, 7);
                assert_eq!(owner.flags.owner_pose_reference, 0);
                assert_eq!(world.shared_input_words, [0; 3]);
            }
            3 => {
                assert_eq!(owner.owner_time, 0);
                assert_eq!(owner.input_serial, 5);
                assert_eq!(owner.flags.owner_pose_words, [7, 8]);
                assert_eq!(world.shared_input_words, [1, 2, 3]);
            }
            _ => unreachable!(),
        }
    }
}

#[test]
fn fixed_owner_vectors() {
    for case in fixed_cases() {
        let mut bytes = packet(case);
        assert_eq!(run_packet(&mut bytes), 0);
    }
}

#[test]
#[ignore = "requires the x86 keyboard oracle and GOG World3D.dll, MAN and TBL"]
fn fixed_owner_matches_original() {
    let cases = fixed_cases();
    let inputs: Vec<_> = cases.iter().cloned().map(packet).collect();
    for (i, (input, (code, expected))) in inputs.iter().zip(native(&inputs)).enumerate() {
        let mut actual = input.clone();
        assert_eq!(run_packet(&mut actual), code);
        if let Some(offset) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
            panic!(
                "owner case {i}, byte {offset:#x}, input {:?}, original {:#04x}, Rust {:#04x}",
                cases[i], expected[offset], actual[offset]
            );
        }
    }
}

#[test]
#[ignore = "requires the x86 keyboard oracle and GOG World3D.dll, MAN and TBL"]
fn generated_owner_matches_original() {
    use proptest::{array::uniform4, prelude::*, sample};

    let word = || {
        prop_oneof![
            4 => sample::select(vec![0, 1, 2, 3, u32::MAX, u32::MAX - 1, 0x8000_0000]),
            2 => any::<u32>(),
        ]
    };
    let byte = || prop_oneof![3 => sample::select(vec![0, 1, 2, 255]), 1 => any::<u8>()];
    let gates = || (byte(), byte(), byte()).prop_map(|(a, b, c)| [a, b, c]);
    let profile = || sample::select(vec![-1i32, 0, 1, 2]);
    let selector = || {
        prop_oneof![
            5 => Just(1), 2 => Just(u32::MAX), 2 => sample::select(vec![0, 2, 3, 5, 0x8000_0000]),
        ]
    };
    let op = || {
        (
            (selector(), word(), word(), 0u32..=3),
            (word(), profile(), word()),
            (word(), word(), gates(), word()),
        )
            .prop_map(
                |(
                    (selector, argument, serial, mutations),
                    (clear_serial, clear_profile, clear_pose),
                    (a, b, dispatch_gates, dispatch_serial),
                )| Operation {
                    selector,
                    argument,
                    serial,
                    mutations,
                    clear_serial,
                    clear_profile,
                    clear_pose,
                    dispatch_timers: [a, b],
                    dispatch_gates,
                    dispatch_serial,
                },
            )
            .boxed()
    };
    let operations = prop_oneof![
        3 => uniform4(op()),
        2 => (op(), word(), word()).prop_map(|(first, time, serial)| [
            Operation { selector: 1, argument: time, serial, ..first },
            Operation { selector: 1, argument: time, serial: serial.wrapping_add(2), ..first },
            Operation { selector: 1, argument: time.wrapping_add(1), serial: serial.wrapping_add(1), ..first },
            Operation { selector: 1, argument: time.wrapping_add(2), serial: serial.wrapping_add(3), ..first },
        ]),
    ].boxed();
    let strategy = (
        (
            0u32..3,
            profile(),
            word(),
            word(),
            word(),
            gates(),
            word(),
            word(),
        ),
        (
            word(),
            word(),
            byte(),
            byte(),
            word(),
            byte(),
            word(),
            word(),
            word(),
            word(),
        ),
        operations,
    )
        .prop_map(
            |(
                (stock, profile, time, serial, world_serial, gates, a, b),
                (p0, p1, b0, b1, pose_reference, device_pose_pending, s0, s1, s2, seed),
                operations,
            )| Case {
                stock,
                profile,
                time,
                serial,
                world_serial,
                gates,
                timers: [a, b],
                pose_words: [p0, p1],
                pose_bytes: [b0, b1],
                pose_reference,
                device_pose_pending,
                shared: [s0, s1, s2],
                seed,
                operations,
            },
        )
        .prop_map(native_case)
        .boxed();
    for seed in [property::seed(0xec80), 0, u64::MAX] {
        property::compare(
            "World3D.dll RVA 0xec80 and 0xeb70",
            seed,
            1024,
            strategy.clone(),
            packet,
            native,
            run_packet,
        );
    }
}
