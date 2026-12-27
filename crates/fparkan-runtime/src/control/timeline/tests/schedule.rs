//! Borrowed Control tables at the +0x2dc50 and +0x2d260 boundaries.
//!
//! This module stays test-only until the physical update and finish receivers
//! are connected. Missing virtual calls stop at their actual RVA.

use super::super::{EffectiveControlDevice, OwnerTimeline};
use fparkan_msh::{
    animesh_pose::{assembly::OwnedPoseMesh, set_node_metric_56a0, set_node_sample_5630},
    change_node_flags_5500, MshError,
};
use fparkan_x87::{
    control::timeline::{
        tag2::{finish_29be0, Tag2FinishHost, Tag2FinishState},
        try_timeline_sample_on_stack_21a30, TimelineCall, TimelineSampleError,
        TimelineScheduleOwner as Schedule, TimelineScheduleState,
    },
    X87Stack,
};

#[derive(Debug)]
enum ReceiverError {
    Missing { device: usize, rva: u32 },
    Selector { device: usize, selector: u32 },
    Node(MshError),
}

#[derive(Debug)]
enum Error {
    Sample(TimelineSampleError<ReceiverError>),
    Receiver(ReceiverError),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sample(TimelineSampleError::Layout(error)) => write!(f, "{error:?}"),
            Self::Sample(TimelineSampleError::Callback(error)) | Self::Receiver(error) => {
                match error {
                    ReceiverError::Missing { device, rva } => {
                        write!(f, "device {device} needs RVA {rva:#x}")
                    }
                    ReceiverError::Selector { device, selector } => {
                        write!(f, "device {device} needs selector {selector}")
                    }
                    ReceiverError::Node(error) => write!(f, "{error}"),
                }
            }
        }
    }
}

struct FinishReceiver {
    device: usize,
    state: Tag2FinishState,
}

impl Tag2FinishHost for FinishReceiver {
    type Error = ReceiverError;

    fn finish_state(&mut self) -> &mut Tag2FinishState {
        &mut self.state
    }

    fn resource_value(&mut self, selector: u32, _: &mut X87Stack) -> Result<(), Self::Error> {
        Err(ReceiverError::Selector {
            device: self.device,
            selector,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Sample(usize),
    Update(usize, u32),
    Finish(usize),
}

struct TimelineScheduleOwner<'a> {
    timeline: &'a OwnerTimeline,
    devices: &'a mut [EffectiveControlDevice],
    /// Captures may contain only selected physical slots.
    slots: Option<&'a [usize]>,
    publish: u32,
    mesh: Option<&'a mut OwnedPoseMesh>,
    steps: Vec<Step>,
    calls: Vec<(usize, TimelineCall)>,
}

fn update_rva(tag: u32) -> Option<u32> {
    match tag {
        1 => Some(0x27470),
        4 => Some(0x234c0),
        2 => Some(0x29ca0),
        _ => None,
    }
}

fn finish_rva(tag: u32) -> Option<u32> {
    match tag {
        1 | 4 => Some(0x22970),
        2 => Some(0x29be0),
        _ => None,
    }
}

impl Schedule for TimelineScheduleOwner<'_> {
    type Device = usize;
    type Error = Error;

    fn device_count(&self) -> u32 {
        self.slots.map_or(self.devices.len(), <[usize]>::len) as u32
    }

    fn device_at(&self, position: u32) -> Option<usize> {
        let index = match self.slots {
            Some(slots) => *slots.get(position as usize)?,
            None => position as usize,
        };
        self.devices.get(index).map(|_| index)
    }

    fn publish_after_update(&self) -> bool {
        self.publish != 0
    }

    fn device_state(&mut self, index: usize) -> Option<&mut TimelineScheduleState> {
        self.devices
            .get_mut(index)
            .map(|d| &mut d.timeline_schedule)
    }

    fn sample(&mut self, index: usize, now: u32, stack: &mut X87Stack) -> Result<(), Error> {
        self.steps.push(Step::Sample(index));
        let bindings = self.timeline.bindings().expect("validated owner bindings");
        let device = &mut self.devices[index];
        let tag = device.factory_tag;
        let mesh = &mut self.mesh;
        let mode_fields = device.device_mode_fields.as_ref();
        let calls = &mut self.calls;
        try_timeline_sample_on_stack_21a30(
            device.timeline_schedule.clock,
            bindings,
            &mut device.timeline_tracks,
            now,
            stack,
            |call, stack| {
                calls.push((index, call));
                if call == TimelineCall::Offset {
                    match tag {
                        1 => {
                            let offset = match mode_fields {
                                Some(crate::control::device_mode::DeviceModeFields::Turret(
                                    fields,
                                )) => fields.sample_offset,
                                _ => {
                                    return Err(ReceiverError::Missing {
                                        device: index,
                                        rva: 0x294b0,
                                    })
                                }
                            };
                            fparkan_x87::control::pose::phase_leaves::sample_offset_294b0(
                                offset, stack,
                            );
                        }
                        2 | 4 => {
                            fparkan_x87::control::pose::phase_leaves::zero_sample_offset_21810(
                                stack,
                            )
                        }
                        _ => {
                            return Err(ReceiverError::Missing {
                                device: index,
                                rva: 0x21a30,
                            })
                        }
                    }
                    return Ok(());
                }
                let rva = match call {
                    TimelineCall::Raw { .. } => 0x56a0,
                    TimelineCall::Pose { .. } => 0x5630,
                    TimelineCall::Event { .. } => 0x5500,
                    TimelineCall::Offset => unreachable!(),
                };
                let mesh = mesh
                    .as_deref_mut()
                    .ok_or(ReceiverError::Missing { device: index, rva })?;
                let mesh = mesh.view();
                match call {
                    TimelineCall::Raw { node, current } => {
                        set_node_metric_56a0(mesh.phases, stack, node, current, 0)
                            .map_err(ReceiverError::Node)?;
                    }
                    TimelineCall::Pose {
                        node,
                        phase,
                        weight,
                    } => {
                        set_node_sample_5630(
                            mesh.interpolation,
                            mesh.caches,
                            mesh.phases,
                            stack,
                            node,
                            phase,
                            weight,
                        )
                        .map_err(ReceiverError::Node)?;
                    }
                    TimelineCall::Event { node, code, mask } => {
                        let node = node as usize;
                        if node >= mesh.properties.len()
                            || mesh.properties.len() != mesh.caches.len()
                        {
                            return Err(ReceiverError::Missing { device: index, rva });
                        }
                        change_node_flags_5500(
                            mesh.properties,
                            mesh.caches,
                            mesh.interpolation,
                            mesh.visible,
                            node,
                            code,
                            mask,
                        )
                        .map_err(|_| ReceiverError::Missing { device: index, rva })?;
                    }
                    TimelineCall::Offset => unreachable!(),
                }
                Ok(())
            },
        )
        .map_err(Error::Sample)
    }

    fn update(&mut self, index: usize, elapsed_ms: u32, _: &mut X87Stack) -> Result<(), Error> {
        self.steps.push(Step::Update(index, elapsed_ms));
        Err(Error::Receiver(ReceiverError::Missing {
            device: index,
            rva: update_rva(self.devices[index].factory_tag).unwrap_or(0x2d260),
        }))
    }

    fn finish(&mut self, index: usize, now: u32, stack: &mut X87Stack) -> Result<(), Error> {
        self.steps.push(Step::Finish(index));
        match finish_rva(self.devices[index].factory_tag) {
            // Both physical vtables point to the three-byte +0x22970 ret 4.
            Some(0x22970) => Ok(()),
            Some(0x29be0) => {
                let device = &mut self.devices[index];
                let clock = device.timeline_schedule.clock;
                let Some(crate::control::device_mode::DeviceModeFields::Weapon(fields)) =
                    device.device_mode_fields.as_mut()
                else {
                    return Err(Error::Receiver(ReceiverError::Missing {
                        device: index,
                        rva: 0x29be0,
                    }));
                };
                let mut host = FinishReceiver {
                    device: index,
                    state: Tag2FinishState {
                        mode: fields.activation_state,
                        start_ms: clock.start_ms,
                        inverse_ms: clock.inverse_ms,
                        // The loaded value is unused in mode 0. The capture
                        // does not establish the original +0x170 word.
                        charge: fields.prime_value_bits,
                        indicator: fields.step_word,
                    },
                };
                finish_29be0(&mut host, now, stack).map_err(Error::Receiver)?;
                fields.step_word = host.state.indicator;
                Ok(())
            }
            rva => Err(Error::Receiver(ReceiverError::Missing {
                device: index,
                rva: rva.unwrap_or(0x2d260),
            })),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::synthetic_effective_control_device;
    use fparkan_x87::control::timeline::{sample_all_2dc50, schedule_2d260, TimelineClock};

    fn device(tag: u32) -> EffectiveControlDevice {
        let mut device = synthetic_effective_control_device(tag, tag, 0, None, None);
        device.timeline_schedule = TimelineScheduleState {
            clock: TimelineClock {
                start_ms: 0x447a_0000,
                end_ms: 0x447a_8000,
                inverse_ms: 0x3f80_0000,
            },
            ready: 1,
        };
        device
    }

    #[test]
    fn two_ticks_keep_physical_slots_and_finish_order() {
        let timeline = OwnerTimeline::default();
        let mut devices = [device(1), device(4)];
        let mut owner = TimelineScheduleOwner {
            timeline: &timeline,
            devices: &mut devices,
            slots: None,
            publish: 0,
            mesh: None,
            steps: Vec::new(),
            calls: Vec::new(),
        };
        let mut stack = X87Stack::EMPTY;
        for now in [0x447a_0000, 0x447a_4000] {
            sample_all_2dc50(&mut owner, now, &mut stack).unwrap();
            schedule_2d260(&mut owner, now, &mut stack).unwrap();
        }
        let tick = [
            Step::Sample(0),
            Step::Finish(0),
            Step::Sample(1),
            Step::Finish(1),
            Step::Finish(0),
            Step::Finish(1),
        ];
        assert_eq!(owner.steps, tick.repeat(2));
        assert!(owner.calls.is_empty());
    }

    #[test]
    fn expired_device_stops_at_its_real_update_boundary() {
        let timeline = OwnerTimeline::default();
        let mut devices = [device(1), device(2)];
        devices[0].timeline_schedule.ready = 0;
        let mut owner = TimelineScheduleOwner {
            timeline: &timeline,
            devices: &mut devices,
            slots: None,
            publish: 0,
            mesh: None,
            steps: Vec::new(),
            calls: Vec::new(),
        };
        let mut stack = X87Stack::EMPTY;
        let result = schedule_2d260(&mut owner, 0x447a_4000, &mut stack);
        assert!(matches!(
            result,
            Err(
                fparkan_x87::control::timeline::TimelineScheduleError::Callback(Error::Receiver(
                    ReceiverError::Missing {
                        device: 0,
                        rva: 0x27470
                    }
                ))
            )
        ));
        assert_eq!(owner.steps, [Step::Sample(0), Step::Update(0, 0x3f80_0000)]);
        assert_eq!(owner.devices[0].timeline_schedule.ready, 0);
    }
}

mod replay;
