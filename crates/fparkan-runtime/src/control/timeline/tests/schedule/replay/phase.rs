//! Check the phase writer and first sample on the same loaded physical turret.

use super::super::super::super::OwnerTimeline;
use crate::{control::device_mode::turret::phase::phase_device_5c8, EffectiveControlDevice};
use fparkan_assets::PreparedComponentControl;
use fparkan_x87::{
    control::{
        pose::phase_leaves::{movement_rate_28990, sample_offset_294b0},
        timeline::{try_timeline_sample_on_stack_21a30, TimelineCall},
    },
    X87Stack,
};

pub(super) fn check(
    timeline: &OwnerTimeline,
    devices: &mut [EffectiveControlDevice],
    controls: &[Option<PreparedComponentControl>],
    slot: usize,
    now: u32,
) {
    assert_eq!(timeline.physical_turret_5c8(), Some(slot as u32));
    let device = &mut devices[slot];
    assert_eq!(device.factory_tag, 1);
    let binding = device.timeline_tracks[0].binding;
    let source = timeline.source(binding).unwrap().resolve(controls).unwrap();
    let divisor = source.raw_parameters[3];
    assert_eq!(
        timeline.bindings().unwrap()[binding as usize].rate,
        source.raw_parameters[2]
    );
    assert_ne!(
        source.raw_parameters[2], divisor,
        "the fixture must distinguish +0x18 from +0x1c"
    );
    assert!(f32::from_bits(divisor).is_finite() && f32::from_bits(divisor) != 0.0);

    let flags = device.descriptor.fixed_words[2];
    let original_rate;
    let original_phase;
    let mut stack = X87Stack::EMPTY;
    {
        let phase = phase_device_5c8(device, timeline, controls).unwrap();
        assert_eq!((phase.flags, phase.divisor), (flags, divisor));
        original_rate = *phase.rate;
        original_phase = *phase.phase;
        // A divisor divided by itself gives one. +0x28990 applies the sign first.
        *phase.rate = movement_rate_28990(divisor, phase.flags, phase.divisor, &mut stack);
        assert_eq!(
            *phase.rate,
            if flags & 0x0400_0000 == 0 {
                0xbf80_0000
            } else {
                0x3f80_0000
            }
        );
        *phase.phase = 0x3e80_0000;
    }
    let Some(crate::control::device_mode::DeviceModeFields::Turret(fields)) =
        device.device_mode_fields.as_ref()
    else {
        panic!("missing loaded turret");
    };
    assert_eq!(fields.raw[0], 0x3e80_0000);
    let rate = fields.sample_offset;
    let mut rows = device.timeline_tracks.clone();
    let mut seen = false;
    let result = try_timeline_sample_on_stack_21a30(
        device.timeline_schedule.clock,
        timeline.bindings().unwrap(),
        &mut rows,
        now,
        &mut stack,
        |call, stack| {
            if call == TimelineCall::Offset {
                let mut expected = *stack;
                expected.fld_m32(rate);
                sample_offset_294b0(rate, stack);
                assert_eq!(*stack, expected);
                seen = true;
                Ok(())
            } else if seen {
                Err(())
            } else {
                panic!("unexpected callback before the first offset: {call:?}");
            }
        },
    );
    assert!(seen && result.is_err());
    let phase = phase_device_5c8(device, timeline, controls).unwrap();
    *phase.rate = original_rate;
    *phase.phase = original_phase;
}
