use super::*;
use crate::control::camera_motion::{camera_motion_update_23ab0, CameraMotion};

const ZERO: u32 = 0;
const ONE: u32 = 0x3f80_0000;
const TWO: u32 = 0x4000_0000;
const THREE: u32 = 0x4040_0000;
const FOUR: u32 = 0x4080_0000;
const FIVE: u32 = 0x40a0_0000;
const SIX: u32 = 0x40c0_0000;
const MINUS_ONE: u32 = 0xbf80_0000;
const MINUS_FOUR: u32 = 0xc080_0000;
const CURRENT: [u32; 16] = [
    ZERO, ONE, ZERO, THREE, MINUS_ONE, ZERO, ZERO, MINUS_FOUR, ZERO, ZERO, ONE, FIVE, ZERO, ZERO,
    ZERO, ONE,
];
const PRIOR: [u32; 16] = [
    ZERO, ONE, ZERO, ONE, MINUS_ONE, ZERO, ZERO, TWO, ZERO, ZERO, ONE, MINUS_ONE, ZERO, ZERO, ZERO,
    ONE,
];

#[test]
fn rotated_velocity_and_signal_use_stored_components() {
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let velocity =
        camera_motion_velocity_c591(&mut stack, &mut mxcsr, &CURRENT, &PRIOR, 0x447a_0000);
    assert_eq!(
        velocity,
        CameraMotionVelocity {
            velocity: [SIX, TWO, SIX],
            inverse_duration: ONE
        }
    );
    assert_eq!(
        camera_motion_signal_c68d(&mut stack, velocity, [0x4120_0000, MINUS_ONE, ZERO]),
        [FOUR, 0xc040_0000, 0xc0c0_0000]
    );
    assert_eq!(stack.tags, X87Stack::EMPTY.tags);
    assert_eq!(stack.status & 0x3f, 0x20);
    assert_eq!(mxcsr, 0x1f80);

    let velocity =
        camera_motion_velocity_c591(&mut stack, &mut mxcsr, &CURRENT, &PRIOR, 0x44fa_0000);
    assert_eq!(
        velocity,
        CameraMotionVelocity {
            velocity: [THREE, ONE, THREE],
            inverse_duration: 0x3f00_0000,
        }
    );
    assert_eq!(
        camera_motion_signal_c68d(&mut stack, velocity, [0x4120_0000, MINUS_ONE, ZERO]),
        [0x4060_0000, MINUS_ONE, 0xbfc0_0000]
    );
}

#[derive(Debug, PartialEq, Eq)]
enum Event {
    Count,
    Tag(u32),
    Set(u32, [u32; 3]),
}

struct Devices {
    tags: [u32; 4],
    count: u32,
    events: Vec<Event>,
}

impl CameraMotionDevices for Devices {
    fn count(&mut self, _: &mut X87Stack, _: &mut u32) -> u32 {
        self.events.push(Event::Count);
        self.count
    }
    fn tag(&mut self, index: u32, _: &mut X87Stack, _: &mut u32) -> u32 {
        self.events.push(Event::Tag(index));
        self.tags[index as usize]
    }
    fn set(&mut self, index: u32, signal: [u32; 3], stack: &mut X87Stack, _: &mut u32) {
        self.events.push(Event::Set(index, signal));
        stack.status |= 1;
    }
}

#[test]
fn provider_gate_reverse_order_and_cache_publication() {
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let original = [0x4120_0000, MINUS_ONE, ZERO];
    let mut cached = original;
    camera_motion_physics_c591(
        &mut stack,
        &mut mxcsr,
        &CURRENT,
        &PRIOR,
        0,
        &mut cached,
        None,
    );
    assert_eq!((stack, mxcsr, cached), (X87Stack::EMPTY, 0x1f80, original));

    let mut devices = Devices {
        tags: [4, 0, 4, 4],
        count: 4,
        events: Vec::new(),
    };
    camera_motion_physics_c591(
        &mut stack,
        &mut mxcsr,
        &CURRENT,
        &PRIOR,
        0x447a_0000,
        &mut cached,
        Some(&mut devices),
    );
    let signal = [FOUR, 0xc040_0000, 0xc0c0_0000];
    assert_eq!(
        devices.events,
        [
            Event::Count,
            Event::Tag(3),
            Event::Set(3, signal),
            Event::Tag(2),
            Event::Set(2, signal),
            Event::Tag(1),
            Event::Tag(0),
            Event::Set(0, signal)
        ]
    );
    assert_eq!(cached, [SIX, TWO, SIX]);
    assert_eq!(stack.status & 1, 1);

    devices.events.clear();
    devices.count = 0;
    cached = original;
    camera_motion_physics_c591(
        &mut stack,
        &mut mxcsr,
        &CURRENT,
        &PRIOR,
        0x447a_0000,
        &mut cached,
        Some(&mut devices),
    );
    assert_eq!(devices.events, [Event::Count]);
    assert_eq!(cached, [SIX, TWO, SIX]);
}

struct PublishingDevices {
    motions: [CameraMotion; 4],
    events: Vec<Event>,
}

impl CameraMotionDevices for PublishingDevices {
    fn count(&mut self, _: &mut X87Stack, _: &mut u32) -> u32 {
        self.events.push(Event::Count);
        4
    }

    fn tag(&mut self, index: u32, _: &mut X87Stack, _: &mut u32) -> u32 {
        self.events.push(Event::Tag(index));
        [4, 0, 4, 4][index as usize]
    }

    fn set(&mut self, index: u32, signal: [u32; 3], stack: &mut X87Stack, _: &mut u32) {
        self.events.push(Event::Set(index, signal));
        camera_motion_update_23ab0(
            &mut self.motions[index as usize],
            stack,
            0x4480_0000,
            signal,
        );
    }
}

fn check_nested_publication(occupied: bool, reset: bool) {
    const OFFSET: [u32; 3] = [ONE, 0x8000_0000, TWO];
    let initial = CameraMotion {
        time_origin: 0,
        power: 0,
        frequency: 0,
        transition_seconds: 0,
        target: [0; 3],
        offset: OFFSET,
        previous: [0; 3],
        transitioning: u8::from(reset),
    };
    let mut devices = PublishingDevices {
        motions: [initial; 4],
        events: Vec::new(),
    };
    let mut stack = X87Stack::EMPTY;
    if occupied {
        stack.fld_m32(ONE);
        stack.fld_m32(ZERO);
    }
    let live = [stack.st[0], stack.st[1]];
    let mut mxcsr = 0x1f80;
    let mut cached = [0x4120_0000, MINUS_ONE, ZERO];
    camera_motion_physics_c591(
        &mut stack,
        &mut mxcsr,
        &CURRENT,
        &PRIOR,
        if reset { 0 } else { 0x447a_0000 },
        &mut cached,
        Some(&mut devices),
    );

    let signal = if reset {
        [0xffc0_0000; 3]
    } else {
        [FOUR, 0xc040_0000, 0xc0c0_0000]
    };
    assert_eq!(
        devices.events,
        [
            Event::Count,
            Event::Tag(3),
            Event::Set(3, signal),
            Event::Tag(2),
            Event::Set(2, signal),
            Event::Tag(1),
            Event::Tag(0),
            Event::Set(0, signal),
        ]
    );
    let expected_motion = CameraMotion {
        time_origin: 0x3f83_126f,
        target: if reset {
            OFFSET
        } else {
            [TWO, 0xbfc0_0000, 0xc040_0000]
        },
        previous: OFFSET,
        transitioning: u8::from(!reset),
        ..initial
    };
    assert_eq!(
        devices.motions,
        [expected_motion, initial, expected_motion, expected_motion]
    );
    assert_eq!(
        cached,
        if reset {
            [0xffc0_0000; 3]
        } else {
            [SIX, TWO, SIX]
        }
    );
    let (status, tags, expected_mxcsr) = if reset {
        (0x4505, 0xffff, 0x1f81)
    } else {
        (0x3020, 0x1fff, 0x1f80)
    };
    assert_eq!(
        (stack.status, stack.tags, mxcsr),
        (status, tags, expected_mxcsr)
    );
    if occupied {
        assert_eq!([stack.st[0], stack.st[1]], live);
    }
}

// Native Control.dll 0xc586..0xc710 with two live x87 registers.
#[test]
fn occupied_stack_survives_nested_camera_setters() {
    check_nested_publication(true, false);
}

// Native Control.dll 0xc586..0xc710 with zero duration and D4 initially set.
#[test]
fn zero_duration_nan_finishes_nested_camera_transition() {
    check_nested_publication(false, true);
}
