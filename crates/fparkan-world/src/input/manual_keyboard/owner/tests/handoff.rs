use super::*;
use crate::input::manual_keyboard::{
    dispatch_pending_manual_keyboard, latch_manual_keyboard_event,
    modifiers::{manual_modifiers_f950, ManualModifierLink, ManualModifierRow, ManualModifierRows},
    ManualKeyboardModifier,
};

const SCANS: [usize; 4] = [2, 4, 0x2a, 0x201];
const SCHEDULE_WORDS: usize = 7;
const SNAPSHOT_WORDS: usize = 99;
const SNAPSHOTS: usize = 9;

fn schedule(owner: &ManualOwnerState) -> [u32; SCHEDULE_WORDS] {
    [
        owner.owner_time,
        owner.input_serial,
        owner.timer_34,
        owner.timer_38,
        owner.permit.into(),
        owner.axis.into(),
        owner.dispatch.into(),
    ]
}

fn key(scan: u32) -> ManualKeyboardBinding<()> {
    ManualKeyboardBinding {
        code: scan,
        event_state: 1,
        required_modifier: 0,
        excluded_modifiers: Box::new([]),
        active: 0,
        stamped_at: 0,
        command: (),
    }
}

type Binding = ManualKeyboardBinding<()>;
type TestProfile<'a> = ManualOwnerProfile<'a, Binding, Binding, Binding>;

struct ModifierWithoutActionRows;

impl ManualModifierRows for ModifierWithoutActionRows {
    fn modifier_row(&mut self, _: ManualModifierLink) -> Option<ManualModifierRow<'_>> {
        None
    }
}

struct KeyboardHost {
    token: u32,
    cached_token: u32,
    epoch: u32,
    modifier: ManualKeyboardModifier,
    dispatched: Vec<(u32, [u32; SCHEDULE_WORDS])>,
}

impl ManualOwnerTickHost<TestProfile<'_>> for KeyboardHost {
    type Error = ();

    fn clear_keyboard_11830(
        &mut self,
        context: &mut ManualOwnerContext<'_, TestProfile<'_>>,
    ) -> Result<(), Self::Error> {
        // Replay the release records from the tested keyboard and mouse inputs.
        // The OS message queues are outside the Rust snapshot.
        for event in &mut context.input.manual_events {
            event[0] = 0;
        }
        for (scan, key) in context.input.keys.iter_mut().enumerate() {
            if std::mem::take(key) != 0 {
                let device = u32::from((0x1fe..=0x203).contains(&scan));
                context.input.manual_events.push([0, scan as u32, device]);
            }
        }
        Ok(())
    }

    fn dispatch_f100(
        &mut self,
        context: &mut ManualOwnerContext<'_, TestProfile<'_>>,
    ) -> Result<(), Self::Error> {
        // Compose the available F100 keyboard leaves at the real EC80 callback.
        if self.cached_token != self.token {
            self.cached_token = self.token;
            reset_manual_owner_eb70(context).unwrap();
        }
        let no_links = [&[] as &[ManualModifierLink]];
        manual_modifiers_f950(
            context.input,
            std::slice::from_mut(&mut self.modifier),
            &no_links,
            &mut ModifierWithoutActionRows,
            &self.epoch,
        )
        .unwrap();
        let observed = schedule(context.owner);
        dispatch_pending_manual_keyboard(context.rows.keyboard, |binding| {
            self.dispatched.push((binding.code, observed));
            binding.active = 0;
            Ok(())
        })?;
        for &event in &context.input.manual_events {
            latch_manual_keyboard_event(
                context.rows.keyboard,
                std::slice::from_ref(&self.modifier),
                event,
                self.epoch,
            );
        }
        Ok(())
    }

    fn event_b300(
        &mut self,
        _: &mut ManualOwnerContext<'_, TestProfile<'_>>,
        _: u32,
    ) -> Result<(), Self::Error> {
        unreachable!("handoff is a selector-one event");
    }
}

#[derive(Debug, Eq, PartialEq)]
struct Dispatch {
    scan: u32,
    timers: [u32; 2],
    gates: [u32; 2],
}

#[derive(Debug, Eq, PartialEq)]
struct Snapshot {
    owners: [[u32; SCHEDULE_WORDS]; 2],
    cached_token: u32,
    shift: u32,
    keys: [u32; 4],
    pending: [u32; 4],
    queue: Vec<[u32; 3]>,
    dispatch: Vec<Dispatch>,
}

fn replay(scenario: u32, epoch: u32) -> Vec<Snapshot> {
    let mut owners: [ManualOwnerState; 2] = std::array::from_fn(|_| {
        ManualOwnerState::from_b270(ManualFlagState {
            rows: [[0; 4]; 0x46],
            owner_pose_words: [0; 2],
            owner_pose_bytes: [0; 2],
            owner_pose_reference: 0,
            device_pose_pending: 0,
        })
    });
    for owner in &mut owners {
        owner.profile_id = 0;
    }
    let mut world = ManualOwnerWorld {
        input_serial: 0,
        shared_input_words: [0; 3],
    };
    let mut input = InputSnapshot::default();
    let mut keys = [key(2), key(4)];
    let mut rows = ManualOwnerProfile {
        id: 0,
        keyboard: &mut keys,
        mouse: &mut [],
        joystick: &mut [],
    };
    let mut host = KeyboardHost {
        token: 0,
        cached_token: 0,
        epoch,
        modifier: ManualKeyboardModifier {
            code: 0x2a,
            active: 0,
        },
        dispatched: Vec::new(),
    };
    let send = |step: u32,
                owner: &mut ManualOwnerState,
                world: &mut ManualOwnerWorld,
                input: &mut InputSnapshot,
                rows: &mut TestProfile<'_>,
                host: &mut KeyboardHost,
                serial: u32,
                time: u32| {
        world.input_serial = serial;
        host.epoch = epoch + step;
        let mut context = ManualOwnerContext {
            owner,
            world,
            input,
            rows,
        };
        manual_owner_event_ec80(&mut context, 1, time, host).unwrap();
    };

    let mut snapshots = Vec::new();
    for step in 0..SNAPSHOTS {
        let serial_b = if scenario == 0 { 1 } else { 3 };
        match step {
            0 => {}
            1 => {
                // The native probe calls MAN's F070 and F040 slots.
                let b = &mut owners[1];
                (b.permit, b.axis, b.timer_34, b.timer_38) = (0, 0, 2, 2);
            }
            2 => {
                input.clear_manual_input_prefix_11200();
                if scenario == 0 {
                    input.queue_manual_key_down_10e90(2);
                } else {
                    let right_down = |input: &mut InputSnapshot| {
                        input.keys[0x201] = 1;
                        input.manual_events.push([1, 0x201, 1]);
                    };
                    if scenario == 2 {
                        right_down(&mut input);
                    }
                    input.queue_manual_key_down_10e90(0x2a);
                    if scenario == 1 {
                        right_down(&mut input);
                    }
                }
                host.token = 0x11;
                send(
                    2,
                    &mut owners[0],
                    &mut world,
                    &mut input,
                    &mut rows,
                    &mut host,
                    1,
                    1,
                );
            }
            3 | 5 | 6 | 7 | 8 => {
                if matches!(step, 3 | 7 | 8) {
                    input.clear_manual_input_prefix_11200();
                }
                let (serial, time) = match step {
                    3 => {
                        if scenario == 0 {
                            input.queue_manual_key_down_10e90(4);
                        }
                        (serial_b, 2)
                    }
                    5 => (serial_b + 1, 2),
                    6 => (serial_b + 1, 3),
                    7 => {
                        input.queue_manual_key_up_10e90(2);
                        input.queue_manual_key_down_10e90(2);
                        (serial_b + 2, 4)
                    }
                    8 => (serial_b + 3, 5),
                    _ => unreachable!(),
                };
                host.token = 0x22;
                send(
                    step as u32,
                    &mut owners[1],
                    &mut world,
                    &mut input,
                    &mut rows,
                    &mut host,
                    serial,
                    time,
                );
            }
            4 => input.clear_manual_input_prefix_11200(),
            _ => unreachable!(),
        }
        snapshots.push(Snapshot {
            owners: [schedule(&owners[0]), schedule(&owners[1])],
            cached_token: host.cached_token,
            shift: host.modifier.active,
            keys: SCANS.map(|scan| input.keys[scan].into()),
            pending: std::array::from_fn(|word| {
                let binding = &rows.keyboard[word / 2];
                if word % 2 == 0 {
                    binding.active
                } else {
                    binding.stamped_at
                }
            }),
            queue: input.manual_events.clone(),
            dispatch: std::mem::take(&mut host.dispatched)
                .into_iter()
                .map(|(scan, state)| Dispatch {
                    scan,
                    timers: [state[2], state[3]],
                    gates: [state[4], state[5]],
                })
                .collect(),
        });
    }
    snapshots
}

#[test]
fn shared_profile_keeps_the_stamp_and_calls_the_pending_device_before_the_countdown() {
    let sequence = replay(0, 7000);
    assert_eq!(sequence[2].pending, [1, 7002, 0, 0]);
    assert_eq!(sequence[3].pending, [0, 7002, 1, 7003]);
    assert_eq!(sequence[3].keys, [1, 1, 0, 0]);
    assert_eq!(sequence[4], sequence[5]);
    assert_eq!(
        sequence[6].dispatch,
        [Dispatch {
            scan: 4,
            timers: [1, 1],
            gates: [0, 0]
        }]
    );
    assert_eq!(&sequence[6].owners[1][2..6], &[0, 0, 1, 1]);
    for scenario in [1, 2] {
        let sequence = replay(scenario, 7000);
        assert_eq!(sequence[2].shift, 1);
        assert_eq!(sequence[3].queue, [[0, 0x2a, 0], [0, 0x201, 1]]);
        assert_eq!(sequence[3].keys, [0; 4]);
        assert_eq!(sequence[3].shift, 0);
        assert!(sequence[4].queue.is_empty());
    }
}

#[test]
#[ignore = "requires the GOG World3D DLL, stock m1.tbl and the x86 keyboard oracle"]
fn owner_handoff_and_held_button_order_match_the_original() {
    const REQUEST: usize = 8;
    const RESPONSE: usize = 4 * SNAPSHOT_WORDS * SNAPSHOTS;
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
        .arg("--owner-handoff");
    let cases = [
        (0, 7000),
        (1, 7000),
        (2, 7000),
        (0, 0x1234_5670),
        (2, 0xffff_fff0),
    ];
    let packets: Vec<_> = cases
        .iter()
        .map(|&(scenario, epoch): &(u32, u32)| {
            let mut packet = [scenario, epoch]
                .into_iter()
                .flat_map(u32::to_le_bytes)
                .collect::<Vec<_>>();
            packet.resize(REQUEST + RESPONSE, 0);
            packet
        })
        .collect();
    let native = crate::oracle::standalone_results(command, REQUEST, RESPONSE, &packets);
    for ((scenario, epoch), (_, bytes)) in cases.into_iter().zip(native) {
        let rows = bytes[REQUEST..].chunks_exact(SNAPSHOT_WORDS * 4);
        for (step, (row, expected)) in rows.zip(replay(scenario, epoch)).enumerate() {
            let row: [u32; SNAPSHOT_WORDS] = std::array::from_fn(|index| word(row, index));
            let count = row[28] as usize;
            let queue = row[29..29 + 3 * count]
                .chunks_exact(3)
                .map(|event| event.try_into().unwrap())
                .collect();
            let callbacks = &row[42..42 + 7 * row[41] as usize];
            let dispatch = callbacks
                .chunks_exact(7)
                .filter(|call| call[0] == 0 && call[2] == 1)
                .map(|call| Dispatch {
                    scan: match call[1] {
                        0 => 2,
                        4 => 4,
                        other => panic!("unexpected physical read at row {other}"),
                    },
                    timers: [call[3], call[4]],
                    gates: [call[5], call[6]],
                })
                .collect();
            let actual = Snapshot {
                owners: [row[..7].try_into().unwrap(), row[7..14].try_into().unwrap()],
                cached_token: row[14],
                shift: row[15],
                keys: row[16..20].try_into().unwrap(),
                pending: row[20..24].try_into().unwrap(),
                queue,
                dispatch,
            };
            assert_eq!(actual, expected, "scenario {scenario}, step {step}");
            let mouse_stamp = if scenario != 0 && step >= 2 {
                epoch + 2
            } else {
                0
            };
            assert_eq!(&row[24..28], &[0, mouse_stamp, 0, mouse_stamp]);
            let expected_callbacks: &[[u32; 7]] = match (scenario, step) {
                (0, 6) => &[[0, 4, 1, 1, 1, 0, 0]],
                (_, 8) => &[
                    [0, 0, 1, 0, 0, 1, 1],
                    [1, 0, 0, 0, 0, 1, 1],
                    [1, 1, 2, 0, 0, 1, 1],
                ],
                _ => &[],
            };
            assert_eq!(
                callbacks,
                expected_callbacks.as_flattened(),
                "Control call order for scenario {scenario}, step {step}"
            );
        }
    }
}
