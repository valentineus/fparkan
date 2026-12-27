//! Stop the physical turret update at its first gravity provider.

use super::super::super::super::OwnerTimeline;
use crate::{
    control::device_mode::{target::TargetDeviceState, DeviceModeFields},
    EffectiveControlDevice,
};
use fparkan_assets::PreparedComponentControl;
use fparkan_x87::{
    control::timeline::{
        tracking_target::{
            InterfaceReply, PositionDescriptor, TrackingTargetHost, TrackingTargetState,
        },
        turret_update::{
            tail::{
                TimelineAuxiliary, TimelineTailArithmetic, TimelineTailBinding, TimelineTailError,
                TimelineTailHost, TimelineTailState,
            },
            update_27470, TimelinePoseState, TimelineUpdateError, TimelineUpdateHost,
            TimelineUpdateInput,
        },
    },
    X87Stack,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Boundary {
    Gravity,
    Unexpected(&'static str),
}

struct Host {
    primary_count: u32,
}

// A zero target ID returns before any target provider is called. Unexpected
// calls fail the test instead of supplying data for an unobserved path.
impl TrackingTargetHost for Host {
    type Object = ();
    type Position = ();
    type Parts = ();
    type Motion = ();
    type Error = Boundary;

    fn owner_identity(&mut self, _: &mut X87Stack) -> Result<u32, Boundary> {
        Err(Boundary::Unexpected("owner identity"))
    }
    fn lookup(&mut self, _: u32, _: &mut X87Stack) -> Result<Option<()>, Boundary> {
        Err(Boundary::Unexpected("world lookup"))
    }
    fn query_position(&mut self, _: (), _: &mut X87Stack) -> Result<InterfaceReply<()>, Boundary> {
        Err(Boundary::Unexpected("position interface"))
    }
    fn read_position(
        &mut self,
        _: (),
        _: [u32; 2],
        _: PositionDescriptor,
        _: &mut X87Stack,
    ) -> Result<[u32; 3], Boundary> {
        Err(Boundary::Unexpected("position"))
    }
    fn world_translation(&mut self, _: (), _: u32, _: &mut X87Stack) -> Result<[u32; 3], Boundary> {
        Err(Boundary::Unexpected("translation"))
    }
    fn query_parts(&mut self, _: (), _: &mut X87Stack) -> Result<InterfaceReply<()>, Boundary> {
        Err(Boundary::Unexpected("parts interface"))
    }
    fn part_kind(&mut self, _: (), _: &mut X87Stack) -> Result<u32, Boundary> {
        Err(Boundary::Unexpected("part kind"))
    }
    fn part_sample(&mut self, _: (), _: u32, _: u32, _: &mut X87Stack) -> Result<u32, Boundary> {
        Err(Boundary::Unexpected("part sample"))
    }
    fn query_motion(&mut self, _: (), _: &mut X87Stack) -> Result<InterfaceReply<()>, Boundary> {
        Err(Boundary::Unexpected("motion interface"))
    }
    fn velocity(&mut self, _: (), _: u32, _: &mut X87Stack) -> Result<[u32; 3], Boundary> {
        Err(Boundary::Unexpected("velocity"))
    }
    fn cpt_origin(&mut self, _: u32, _: u32, _: &mut X87Stack) -> Result<[u32; 3], Boundary> {
        Err(Boundary::Unexpected("target CPT"))
    }
}

impl TimelineTailHost for Host {
    type Auxiliary = u32;

    fn gravity(&mut self, _: &mut TimelineTailArithmetic<'_>) -> Result<u32, Boundary> {
        Err(Boundary::Gravity)
    }
    fn tail_cpt(
        &mut self,
        _: u32,
        _: u32,
        _: &mut TimelineTailArithmetic<'_>,
    ) -> Result<([u32; 3], [u32; 3]), Boundary> {
        Err(Boundary::Unexpected("tail CPT"))
    }
    fn auxiliary_count(&self) -> u32 {
        self.primary_count
    }
    fn auxiliary_at(&self, _: u32) -> Option<u32> {
        None
    }
    fn auxiliary(&mut self, _: u32) -> Option<&mut TimelineAuxiliary> {
        None
    }
    fn secondary_weight(&self, _: u32) -> Result<Option<u32>, Boundary> {
        Err(Boundary::Unexpected("secondary weight"))
    }
    fn selector_9(&mut self, _: u32, _: &mut TimelineTailArithmetic<'_>) -> Result<(), Boundary> {
        Err(Boundary::Unexpected("selector 9"))
    }
}

impl TimelineUpdateHost for Host {
    fn pose_cpt(
        &mut self,
        _: u32,
        _: bool,
        _: &mut TimelineTailArithmetic<'_>,
    ) -> Result<([u32; 3], [u32; 3]), Boundary> {
        Err(Boundary::Unexpected("pose CPT"))
    }
    fn pose_source(&mut self) -> Result<([u32; 4], [u32; 16]), Boundary> {
        Err(Boundary::Unexpected("pose source"))
    }
}

pub(super) fn check(
    timeline: &OwnerTimeline,
    device: &mut EffectiveControlDevice,
    controls: &[Option<PreparedComponentControl>],
    owner_start: u32,
    owner_end: u32,
    elapsed: u32,
    stack: &mut X87Stack,
) {
    assert_eq!(device.factory_tag, 1);
    assert_eq!(device.native_word_50_bits, Some(0x400));
    let Some(DeviceModeFields::Turret(fields)) = device.device_mode_fields.as_mut() else {
        panic!("missing loaded turret fields");
    };
    let Some(TargetDeviceState::Turret(target)) = device.target.as_mut() else {
        panic!("missing loaded turret target");
    };
    assert_eq!(target.current[0], 0);
    let primary_count = target
        .children()
        .expect("bound physical children")
        .primary()
        .len() as u32;
    assert_eq!(primary_count, 2);

    let bindings = timeline.bindings().unwrap();
    let metadata: Vec<_> = (0..bindings.len())
        .map(|index| {
            let source = timeline.source(index as u32).unwrap();
            let row = source.resolve(controls).unwrap();
            TimelineTailBinding {
                cpt_a: source.points[0],
                cpt_b: source.points[1],
                span: row.raw_parameters[3],
            }
        })
        .collect();
    let mut pose = TimelinePoseState {
        clock: device.timeline_schedule.clock,
        flags: fields.flags,
        mode: device.native_word_50_bits.unwrap(),
        raw: fields.raw,
        cache: fields.cache,
        cache_elapsed_ms: fields.cache_elapsed_ms,
        validity: fields.aim.ec,
        readiness: fields.aim.f0,
    };
    let initial_clock = pose.clock;
    assert_eq!(initial_clock.start_ms, initial_clock.end_ms);
    let initial_rows = [device.timeline_tracks[0], device.timeline_tracks[1]];
    let initial_phases = initial_rows.map(|row| bindings[row.binding as usize].initial);
    let complement = device.descriptor.fixed_words[2] & 0x0400_0000 != 0;
    assert!(complement);
    assert!(initial_phases.iter().all(|&phase| phase <= 0x3f80_0000));
    let inverted = initial_phases.map(|phase| (1.0 - f32::from_bits(phase)).to_bits());
    let phase_targets = inverted.map(|phase| (1.0 - f32::from_bits(phase)).to_bits());
    let mut tracking = TrackingTargetState {
        target_id: target.current[0],
        part: target.current[1],
        position: pose.raw,
        // +0xa8 is not read when the target ID is zero.
        speed: 0,
        validity: pose.validity,
    };
    let mut tail = TimelineTailState {
        effective_mode: 0,
        mode_0_axis_scale: 0,
        cached_target: target.published,
    };
    let mut mxcsr = 0x1f80;
    let mut scratch = 0;
    let mut errno = 0;
    let result = update_27470(
        &mut pose,
        &mut tail,
        &mut tracking,
        &mut device.timeline_tracks,
        bindings,
        &metadata,
        TimelineUpdateInput {
            owner_start_ms: owner_start,
            owner_end_ms: owner_end,
            // This flag is only read on an accepted 0x400 target.
            hold_end: false,
            complement,
            delta_ms: elapsed,
            owner_velocity: [0; 3],
        },
        &mut Host { primary_count },
        &mut TimelineTailArithmetic {
            stack,
            mxcsr: &mut mxcsr,
            scratch: &mut scratch,
            errno: &mut errno,
        },
    );
    assert_eq!(
        result,
        Err(TimelineUpdateError::Tail(TimelineTailError::Host(
            Boundary::Gravity
        )))
    );
    assert_eq!(
        (pose.mode, tail.effective_mode, pose.validity),
        (0x400, 0x100, 2)
    );
    assert_eq!(pose.raw, [inverted[0], inverted[1], 0x3f80_0000]);
    assert_eq!(pose.clock.start_ms, initial_clock.start_ms);
    assert!(f32::from_bits(pose.clock.end_ms) >= f32::from_bits(initial_clock.end_ms));
    for (axis, initial) in initial_rows.iter().enumerate() {
        let row = &device.timeline_tracks[axis];
        let phase = phase_targets[axis];
        let target = if initial.wrap != 0 && phase == 0x3f80_0000 {
            0
        } else {
            phase
        };
        assert_eq!((row.previous, row.target), (initial.current, target));
    }
    assert_eq!(
        (tracking.target_id, tracking.part),
        (target.current[0], target.current[1])
    );
    assert_eq!(tracking.position, pose.raw);
    device.timeline_schedule.clock = pose.clock;
    fields.flags = pose.flags;
    fields.raw = pose.raw;
    fields.cache = pose.cache;
    fields.cache_elapsed_ms = pose.cache_elapsed_ms;
    fields.aim.ec = pose.validity;
    fields.aim.f0 = pose.readiness;
    target.current = [tracking.target_id, tracking.part];
    target.published = tail.cached_target;
}
