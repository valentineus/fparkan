use super::*;
use crate::input::{
    manual_axis::{ManualAxisManager, ManualAxisOverride},
    manual_flags::ManualFlagState,
    manual_keyboard::owner::{manual_owner_event_ec80, ManualOwnerDevice, ManualOwnerTickHost},
    InputSnapshot,
};
use std::convert::Infallible;

const RIGHT_MOUSE: ManualModifierLink = ManualModifierLink {
    source: ManualOwnerDevice::Mouse,
    physical_index: 0,
};
const FIRST_KEY: ManualModifierLink = ManualModifierLink {
    source: ManualOwnerDevice::Keyboard,
    physical_index: 0,
};
const TBL: &[u8] = concat!(
    "MOUSE SCAN_LSHIFT SCAN_RMOUSE 1 CICLS_CAMERA MCMD_ANGLE_X 1 1 MAN_WRAP 0 0\n",
    "MOUSE SCAN_NULL SCAN_RMOUSE 1 CICLS_CAMERA MCMD_ANGLE_Y 1 1 MAN_WRAP 0 0\n",
    "KEY SCAN_NULL SCAN_W_1 1 CICLS_MULTIGUN MCMD_SELECT 1 1 MAN_WRAP 0 0\n",
)
.as_bytes();

fn manual_owner() -> ManualOwnerState {
    ManualOwnerState::from_b270(ManualFlagState {
        rows: [[0; 4]; 0x46],
        owner_pose_words: [0; 2],
        owner_pose_bytes: [0; 2],
        owner_pose_reference: 0,
        device_pose_pending: 0,
    })
}

struct TestTick<'a, 'frame> {
    token: u32,
    frame: &'a mut ManualProfileFrame<'frame>,
    calls: &'a mut Vec<ManualModifierLink>,
}

impl ManualOwnerTickHost<ManualProfileCache> for TestTick<'_, '_> {
    type Error = ManualProfileFrameError<Infallible>;

    fn clear_keyboard_11830(
        &mut self,
        _: &mut ManualOwnerContext<'_, ManualProfileCache>,
    ) -> Result<(), Self::Error> {
        unreachable!("the input serial stays adjacent")
    }

    fn dispatch_f100(
        &mut self,
        context: &mut ManualOwnerContext<'_, ManualProfileCache>,
    ) -> Result<(), Self::Error> {
        manual_profile_frame_f100(
            context,
            self.token,
            self.frame,
            || unreachable!("inactive input never samples WinMM"),
            |_, dispatch, link| {
                self.calls.push(link);
                let row = dispatch.row_mut(link).unwrap();
                assert_eq!(&row[0x80 / 4..], &[1, 100]);
                row[0x80 / 4] = 0;
                *dispatch.game_epoch = 101;
                Ok(())
            },
        )
    }

    fn event_b300(
        &mut self,
        _: &mut ManualOwnerContext<'_, ManualProfileCache>,
        _: u32,
    ) -> Result<(), Self::Error> {
        unreachable!("the fixture sends the cycle event")
    }
}

#[test]
fn modifiers_act_before_pending_and_other_owner_cancels_the_new_key_latch() {
    let mut owner_a = manual_owner();
    let mut owner_b = manual_owner();
    let mut profiles = ManualProfileCache::default();
    let mut input = InputSnapshot {
        active: 0,
        ..InputSnapshot::default()
    };
    let mut world = ManualOwnerWorld {
        input_serial: 1,
        shared_input_words: [0; 3],
    };
    let zero = ManualAxisOverride {
        enabled: 0,
        baseline: 0,
        magnitude: 0,
        duration: 0,
    };
    let mut axis = ManualAxisManager {
        command_19_20: zero,
        command_4: zero,
    };
    for (owner, token) in [(&mut owner_a, 0x12), (&mut owner_b, 0x34)] {
        let mut context = ManualOwnerContext {
            owner,
            world: &mut world,
            input: &mut input,
            rows: &mut profiles,
        };
        super::super::bind_manual_profile_b3e0(
            &mut context,
            Some(b"typed.tbl"),
            token,
            &mut axis,
            |name, table| table.load_b4d0(name, TBL, 0),
        )
        .unwrap();
    }
    input.keys[0x201] = 1;
    input.queue_manual_key_down_10e90(0x2a);
    input.queue_manual_key_down_10e90(2);

    let mut mouse = ManualMouseState::default();
    let mut stack = X87Stack::EMPTY;
    let mut epoch = 100;
    let mut joy = 0;
    let mut frame = ManualProfileFrame {
        game_epoch: &mut epoch,
        joystick_state: &mut joy,
        mouse: &mut mouse,
        mouse_sensitivity: 0x3f80_0000,
        stack: &mut stack,
    };
    let mut calls = Vec::new();
    for (index, (owner, token)) in [(&mut owner_a, 0x12), (&mut owner_b, 0x34)]
        .into_iter()
        .enumerate()
    {
        if index == 1 {
            input.clear_manual_input_prefix_11200();
        }
        let mut context = ManualOwnerContext {
            owner,
            world: &mut world,
            input: &mut input,
            rows: &mut profiles,
        };
        let mut tick = TestTick {
            token,
            frame: &mut frame,
            calls: &mut calls,
        };
        manual_owner_event_ec80(&mut context, 1, 1, &mut tick).unwrap();
        let keyboard = context
            .rows
            .profile(0)
            .unwrap()
            .physical_row(FIRST_KEY)
            .unwrap();
        assert_eq!(
            &keyboard[0x80 / 4..],
            &[if index == 0 { 1 } else { 0 }, 101],
        );
    }
    assert_eq!(calls, [RIGHT_MOUSE]);
}

#[test]
fn mouse_cadence_publishes_analog_input_before_any_command_consumes_it() {
    let mut owner = manual_owner();
    let mut world = ManualOwnerWorld {
        input_serial: 1,
        shared_input_words: [0; 3],
    };
    let mut input = InputSnapshot::default();
    let mut profiles = ManualProfileCache::default();
    let mut context = ManualOwnerContext {
        owner: &mut owner,
        world: &mut world,
        input: &mut input,
        rows: &mut profiles,
    };
    let mut mouse = ManualMouseState::default();
    let mut stack = X87Stack::EMPTY;
    let mut epoch = 7000;
    let mut joy = 0;
    let mut frame = ManualProfileFrame {
        game_epoch: &mut epoch,
        joystick_state: &mut joy,
        mouse: &mut mouse,
        mouse_sensitivity: 0x3f80_0000,
        stack: &mut stack,
    };
    manual_profile_frame_f100(
        &mut context,
        1,
        &mut frame,
        || unreachable!("no profile returns before sampling WinMM"),
        |_, _, _| -> Result<(), Infallible> { unreachable!() },
    )
    .unwrap();
    let zero = ManualAxisOverride {
        enabled: 0,
        baseline: 0,
        magnitude: 0,
        duration: 0,
    };
    let mut axis = ManualAxisManager {
        command_19_20: zero,
        command_4: zero,
    };
    super::super::bind_manual_profile_b3e0(
        &mut context,
        Some(b"typed.tbl"),
        1,
        &mut axis,
        |name, profile| {
            profile.load_b4d0(
                name,
                b"MOUSE SCAN_NULL SCAN_MOUSE_X 1 CICLS_CAMERA MCMD_ANGLE_X 1 1 MAN_WRAP 0 0\n",
                0,
            )
        },
    )
    .unwrap();
    context.input.mouse_shift = [100, 100, 0];
    let mut consumed = 0;
    manual_profile_frame_f100(
        &mut context,
        1,
        &mut frame,
        || 40,
        |host, dispatch, link| {
            consumed += 1;
            assert_eq!(link, RIGHT_MOUSE);
            assert_eq!(host.mouse.last_ms, 40);
            assert_eq!(host.mouse.filtered, [0x42be_0000, 0x42e4_0001]);
            assert_eq!(*dispatch.game_epoch, 7000);
            Ok::<_, Infallible>(())
        },
    )
    .unwrap();
    assert_eq!(consumed, 1);
}

mod replay;
