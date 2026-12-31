use super::*;
use crate::input::manual_axis::{
    manual_axis_dispatch_fb40, ManualAxisAction, ManualAxisDispatchError, ManualAxisHost,
    ManualAxisRow, ManualAxisSources,
};
use fparkan_x87::control::manual_phase::{write_phase_2eb70, ManualPhaseTarget, TurretAimReset};
use std::path::PathBuf;

const HALF: u32 = 0x3f00_0000;
const READY_WORD: u32 = 0x1122_3385;

struct Expected {
    label: &'static str,
    elapsed: u32,
    publish: u32,
    pending: [i32; 2],
    committed: [i32; 2],
    filter: [u32; 2],
    turret: [u32; 2],
    view: [u32; 2],
    ready: [u32; 2],
}

// World3D/Control output vectors from world-manual-clock.tsv and
// world-manual-shift.tsv, including the six preceding rows in
// world-manual-routes-full.tsv. Both profiles produced the same outputs.
// The input sequence and initial state follow world_manual_routes.cpp.
const EXPECTED: [Expected; 14] = [
    Expected {
        label: "new-sample",
        elapsed: 40,
        publish: 0,
        pending: [0, 0],
        committed: [100, 100],
        filter: [0x42be0000, 0x42e40001],
        turret: [0x3f15e354, 0x3f37c791],
        view: [0x3f000000, 0x3f000000],
        ready: [0x11223300, 0x11223385],
    },
    Expected {
        label: "fast-idle-repeat",
        elapsed: 0,
        publish: 1,
        pending: [0, 0],
        committed: [100, 100],
        filter: [0x42c78000, 0x42ef6667],
        turret: [0x3f2cded3, 0x3f09d094],
        view: [0x3f000000, 0x3f000000],
        ready: [0x11223300, 0x11223385],
    },
    Expected {
        label: "fast-idle-flush",
        elapsed: 0,
        publish: 0,
        pending: [0, 0],
        committed: [0, 0],
        filter: [0x00000000, 0x00000000],
        turret: [0x3f2cded3, 0x3f09d094],
        view: [0x3f000000, 0x3f000000],
        ready: [0x11223385, 0x11223385],
    },
    Expected {
        label: "second-fast-idle",
        elapsed: 0,
        publish: 1,
        pending: [0, 0],
        committed: [0, 0],
        filter: [0x00000000, 0x00000000],
        turret: [0x3f2cded3, 0x3f09d094],
        view: [0x3f000000, 0x3f000000],
        ready: [0x11223385, 0x11223385],
    },
    Expected {
        label: "new-negative-sample",
        elapsed: 40,
        publish: 0,
        pending: [0, 0],
        committed: [-100, -100],
        filter: [0xc2be0000, 0xc2e40001],
        turret: [0x3f16fb7f, 0x3f35973c],
        view: [0x3f000000, 0x3f000000],
        ready: [0x11223300, 0x11223385],
    },
    Expected {
        label: "slow-idle-flush",
        elapsed: 40,
        publish: 0,
        pending: [0, 0],
        committed: [0, 0],
        filter: [0x00000000, 0x00000000],
        turret: [0x3f16fb7f, 0x3f35973c],
        view: [0x3f000000, 0x3f000000],
        ready: [0x11223385, 0x11223385],
    },
    Expected {
        label: "threshold-first",
        elapsed: 40,
        publish: 0,
        pending: [0, 0],
        committed: [100, 100],
        filter: [0x42be0000, 0x42e40001],
        turret: [0x3f15e354, 0x3f37c791],
        view: [0x3f000000, 0x3f000000],
        ready: [0x11223300, 0x11223385],
    },
    Expected {
        label: "threshold-25",
        elapsed: 25,
        publish: 1,
        pending: [0, 0],
        committed: [100, 100],
        filter: [0x42c78000, 0x42ef6667],
        turret: [0x3f2cded3, 0x3f09d094],
        view: [0x3f000000, 0x3f000000],
        ready: [0x11223300, 0x11223385],
    },
    Expected {
        label: "threshold-26",
        elapsed: 26,
        publish: 0,
        pending: [0, 0],
        committed: [0, 0],
        filter: [0x00000000, 0x00000000],
        turret: [0x3f2cded3, 0x3f09d094],
        view: [0x3f000000, 0x3f000000],
        ready: [0x11223385, 0x11223385],
    },
    Expected {
        label: "shift-press",
        elapsed: 40,
        publish: 0,
        pending: [0, 0],
        committed: [100, 100],
        filter: [0x42be0000, 0x42e40001],
        turret: [0x3f43da52, 0x3f35973c],
        view: [0x3f0e978d, 0x3ecb7803],
        ready: [0x11223385, 0x11223300],
    },
    Expected {
        label: "shift-right-press",
        elapsed: 40,
        publish: 0,
        pending: [0, 0],
        committed: [0, 0],
        filter: [0x00000000, 0x00000000],
        turret: [0x3f43da52, 0x3f35973c],
        view: [0x3f000000, 0x3f000000],
        ready: [0x11223385, 0x11223300],
    },
    Expected {
        label: "shift-hold",
        elapsed: 40,
        publish: 0,
        pending: [0, 0],
        committed: [100, 0],
        filter: [0x42be0000, 0x00000000],
        turret: [0x3f43da52, 0x3f35973c],
        view: [0x3f0e978d, 0x3f000000],
        ready: [0x11223385, 0x11223300],
    },
    Expected {
        label: "shift-release",
        elapsed: 40,
        publish: 0,
        pending: [0, 0],
        committed: [0, 0],
        filter: [0x00000000, 0x00000000],
        turret: [0x3f43da52, 0x3f35973c],
        view: [0x3f0e978d, 0x3f000000],
        ready: [0x11223385, 0x11223385],
    },
    Expected {
        label: "shift-release-next",
        elapsed: 40,
        publish: 0,
        pending: [0, 0],
        committed: [0, 0],
        filter: [0x00000000, 0x00000000],
        turret: [0x3f43da52, 0x3f35973c],
        view: [0x3f000000, 0x3f000000],
        ready: [0x11223385, 0x11223300],
    },
];

struct Control {
    turret: [u32; 3],
    view: [u32; 3],
    ready: [u8; 2],
    accumulator: u32,
    aim: TurretAimReset,
    errno: u32,
    dispatch: u8,
    axis: u8,
}

impl Control {
    fn new() -> Self {
        Self {
            turret: [HALF, 0x3f63_8e39, HALF],
            view: [HALF; 3],
            ready: [0x85; 2],
            accumulator: HALF,
            aim: TurretAimReset { ec: 0, f0: 0 },
            errno: 0,
            dispatch: 1,
            axis: 1,
        }
    }
}

// A bounded Control interface with one turret and one camera. The actual
// setter, including its ready byte and turret reset, runs on every write.
impl ManualAxisHost for Control {
    type Error = Infallible;

    fn dispatch_enabled(&self) -> u8 {
        self.dispatch
    }

    fn slot_enabled(&self, physical: u32) -> Result<u8, Self::Error> {
        Ok(u8::from(matches!(physical, 6 | 8)))
    }

    fn axis_enabled(&self) -> u8 {
        self.axis
    }

    fn find(&mut self, start: u32, tag: u32) -> Result<i32, Self::Error> {
        Ok(match tag {
            1 if start <= 6 => 6,
            4 if start <= 8 => 8,
            _ => -1,
        })
    }

    fn read_phase(
        &mut self,
        physical: u32,
        _: &mut X87Stack,
    ) -> Result<Option<[u32; 3]>, Self::Error> {
        Ok(match physical {
            6 => Some(self.turret),
            8 => Some(self.view),
            _ => None,
        })
    }

    fn write_phase(
        &mut self,
        physical: u32,
        phase: [u32; 3],
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        let target = match physical {
            6 => ManualPhaseTarget::Turret {
                phase: &mut self.turret,
                ready: &mut self.ready[0],
                accumulator: &mut self.accumulator,
                aim: &mut self.aim,
            },
            8 => ManualPhaseTarget::View {
                phase: &mut self.view,
                ready: &mut self.ready[1],
            },
            _ => ManualPhaseTarget::Unsupported,
        };
        write_phase_2eb70(target, phase, stack, &mut self.errno);
        Ok(())
    }
}

fn dispatch_axis(
    host: &mut ManualProfileCommandHost<'_>,
    context: &mut ManualProfileDispatchContext<'_>,
    link: ManualModifierLink,
    control: &mut Control,
    manager: &ManualAxisManager,
) -> Result<(), ManualAxisDispatchError<Infallible>> {
    let row = *context.row_mut(link).expect("physical profile row");
    let mut action = ManualAxisAction {
        source: row[0],
        tag: row[0x64 / 4],
        ordinal: row[0x70 / 4] as i32,
        clamp: row[0x74 / 4],
        row: ManualAxisRow {
            scan: row[0x5c / 4],
            transition_kind: row[0x60 / 4],
            command: row[0x68 / 4],
            value: row[0x6c / 4],
            baseline: row[0x78 / 4],
            duration: row[0x7c / 4],
            active: row[0x80 / 4],
            started: row[0x84 / 4],
        },
    };
    assert!(matches!(action.tag, 1 | 4), "unexpected target {link:?}");
    assert!(
        matches!(action.row.command, 5 | 6),
        "unexpected command {link:?}"
    );
    let sources = ManualAxisSources {
        now_ms: *context.game_epoch,
        filtered: host.mouse.filtered,
        mouse_sign: [0x3f80_0000, 0xbf80_0000],
        joystick: [0; 6],
        joystick_sign: [0x3f80_0000; 2],
        joystick_sensitivity: 0x3f80_0000,
    };
    control.dispatch = host.owner.dispatch;
    control.axis = host.owner.axis;
    manual_axis_dispatch_fb40(&mut action, manager, &sources, control, host.stack)?;
    context.row_mut(link).unwrap()[0x80 / 4] = action.row.active;
    Ok(())
}

fn replay_profile(name: &str, contents: &[u8], key_count: usize) {
    let mut owner = manual_owner();
    let mut world = ManualOwnerWorld {
        input_serial: 1,
        shared_input_words: [0; 3],
    };
    let mut input = InputSnapshot::default();
    let mut profiles = ManualProfileCache::default();
    let zero = ManualAxisOverride {
        enabled: 0,
        baseline: 0,
        magnitude: 0,
        duration: 0,
    };
    let mut manager = ManualAxisManager {
        command_19_20: zero,
        command_4: zero,
    };
    let mut context = ManualOwnerContext {
        owner: &mut owner,
        world: &mut world,
        input: &mut input,
        rows: &mut profiles,
    };
    super::super::super::bind_manual_profile_b3e0(
        &mut context,
        Some(name.as_bytes()),
        1,
        &mut manager,
        |name, table| table.load_b4d0(name, contents, 0),
    )
    .unwrap();
    let table = context.rows.profile(0).unwrap();
    assert_eq!(
        table.row_count(ManualOwnerDevice::Keyboard),
        key_count,
        "{name}"
    );
    assert_eq!(table.row_count(ManualOwnerDevice::Mouse), 8, "{name}");
    for (index, tag, command, scan, value, clamp) in [
        (0, 1, 5, 0x1fe, 0x3e19_999a, 0),
        (1, 1, 6, 0x1ff, 0x3e80_0000, 1),
        (2, 4, 5, 0x1fe, 0x3dcc_cccd, 0),
        (3, 4, 6, 0x1ff, 0x3e19_999a, 1),
        (4, 4, 5, 0x201, HALF, 1),
        (5, 4, 6, 0x201, HALF, 1),
    ] {
        let row = table
            .physical_row(ManualModifierLink {
                source: ManualOwnerDevice::Mouse,
                physical_index: index,
            })
            .unwrap();
        assert_eq!(
            [
                row[0x64 / 4],
                row[0x68 / 4],
                row[0x5c / 4],
                row[0x6c / 4],
                row[0x74 / 4]
            ],
            [tag, command, scan, value, clamp],
            "{name} mouse row {index}",
        );
        assert_eq!([row[0x70 / 4], row[0x7c / 4]], [1, 0]);
    }

    let mut mouse = ManualMouseState::default();
    let mut stack = X87Stack::EMPTY;
    let mut epoch = 7000;
    let mut joy = 0;
    let mut now = 0u32;
    let mut control = Control::new();
    let mut frame = ManualProfileFrame {
        game_epoch: &mut epoch,
        joystick_state: &mut joy,
        mouse: &mut mouse,
        mouse_sensitivity: 0x3f80_0000,
        stack: &mut stack,
    };

    for (index, expected) in EXPECTED.iter().enumerate() {
        // world_manual_routes.cpp restores the turret and owner accumulator
        // before the threshold sequence, but only the turret before Shift.
        // All mouse, profile, view and remaining Control state stays live.
        if index == 6 {
            control.turret[0] = HALF;
            control.turret[1] = 0x3f63_8e39;
            control.accumulator = HALF;
        }
        if index == 9 {
            control.turret[0] = 0x3f43_da52;
            control.turret[1] = 0x3f35_973c;
            // The fixture calls clearKeyboard(0x11830) here. No keys have
            // been pressed in the preceding frames, so its key state is zero.
            assert!(context.input.keys.iter().all(|&key| key == 0));
        }
        control.ready = [0x85; 2];
        // The fixture overwrites the event count for each Shift edge and
        // sets it to zero before the last frame. No mouse history is cleared.
        context.input.manual_events.clear();
        match index {
            9 => context.input.queue_manual_key_down_10e90(0x2a),
            10 | 11 => {
                let down = u32::from(index == 10);
                context.input.keys[0x201] = down as u8;
                context.input.manual_events.push([down, 0x201, 1]);
            }
            12 => context.input.queue_manual_key_up_10e90(0x2a),
            _ => {}
        }
        context.input.mouse_shift = match index {
            0 | 6 | 9 => [100, 100, 0],
            4 => [-100, -100, 0],
            11 => [100, 0, 0],
            _ => [0; 3],
        };
        let before = now;
        now = now.wrapping_add(expected.elapsed);
        *frame.game_epoch = 7000 + index as u32;
        manual_profile_frame_f100(
            &mut context,
            1,
            &mut frame,
            || now,
            |host, dispatch, link| dispatch_axis(host, dispatch, link, &mut control, &manager),
        )
        .unwrap_or_else(|error| panic!("{name} {}: {error:?}", expected.label));

        let state = &*frame.mouse;
        let label = format!("{name} {}", expected.label);
        assert_eq!(
            state.last_ms.wrapping_sub(before),
            expected.elapsed,
            "{label} elapsed"
        );
        assert_eq!(state.publish_flag, expected.publish, "{label} publish");
        assert_eq!(
            state.pending,
            [expected.pending[0], expected.pending[1], 0],
            "{label} pending"
        );
        assert_eq!(
            state.committed,
            [expected.committed[0], expected.committed[1], 0],
            "{label} committed",
        );
        assert_eq!(state.filtered, expected.filter, "{label} filter");
        assert_eq!(
            control.turret,
            [expected.turret[0], expected.turret[1], HALF],
            "{label} turret"
        );
        assert_eq!(
            control.view,
            [expected.view[0], expected.view[1], HALF],
            "{label} view"
        );
        assert_eq!(
            control
                .ready
                .map(|byte| (READY_WORD & !0xff) | u32::from(byte)),
            expected.ready,
            "{label} ready",
        );
    }
}

/// This composes the Rust F100 and FB40 paths with recorded outputs and a
/// bounded Control owner. It does not establish the game's actual owner call.
#[test]
#[ignore = "requires the original GOG m1.tbl and m2.tbl profiles"]
fn stock_manual_clock_and_shift_replay() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    for (name, key_count) in [("m1.tbl", 31), ("m2.tbl", 35)] {
        let contents = std::fs::read(root.join(name)).expect("read original control profile");
        replay_profile(name, &contents, key_count);
    }
}
