//! Control.dll timeline sampling, initialization, target updates and clock timing.

use crate::X87Stack;

pub mod gun_alignment;
pub mod limited_target;
pub mod mesh_setup;
pub mod planar_angle;
pub mod tag2;
pub mod target_publication;
pub mod tracking_options;
pub mod tracking_target;
pub mod turret_geometry;
pub mod turret_update;
pub mod weapon_fire;

const ZERO: u32 = 0;
const ONE: u32 = 0x3f80_0000;
const HALF: u32 = 0x3f00_0000;
const MINUS_ONE: u32 = 0xbf80_0000;
const C0: u16 = 0x0100;
const C3: u16 = 0x4000;

fn normalize_rendered_phase(mut phase: u32, flags: u32, stack: &mut X87Stack) -> u32 {
    if flags & 1 != 0 {
        stack.fld_m32(phase);
        if stack.fcomp_m32(ONE) & (C0 | C3) == 0 {
            stack.fld_m32(phase);
            stack.fsub_m32(ONE);
            phase = stack.fstp_m32();
        }
        stack.fld_m32(phase);
        if stack.fcomp_m32(ZERO) & C0 != 0 {
            stack.fld_m32(phase);
            stack.fadd_m32(ONE);
            phase = stack.fstp_m32();
        }
    } else {
        stack.fld_m32(ONE);
        let selected = if stack.fcomp_m32(phase) & C0 != 0 {
            ONE
        } else {
            phase
        };
        stack.fld_m32(ZERO);
        phase = if stack.fcomp_m32(selected) & (C0 | C3) != 0 {
            selected
        } else {
            ZERO
        };
    }
    if flags & 2 != 0 {
        stack.fld_m32(ONE);
        stack.fsub_m32(phase);
        phase = stack.fstp_m32();
    }
    phase
}

/// Device +0x0c, +0x10 and +0x14. Start and end are milliseconds,
/// and inverse is the reciprocal interval in 1/ms. All are binary32 words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimelineClock {
    pub start_ms: u32,
    pub end_ms: u32,
    pub inverse_ms: u32,
}

impl TimelineClock {
    /// Control.dll RVA 0x22120. Extend the shared deadline by the selected
    /// track's travel time. The authored rate and the effective binding's
    /// cyclic flag are independent of the track's runtime wrap byte.
    pub fn extend_end_22120(
        &mut self,
        bindings: &[TimelineBinding],
        rows: &[TimelineTrack],
        row_position: u32,
        multiplier: u32,
        stack: &mut X87Stack,
    ) -> Result<(), TimelineError> {
        let row = rows
            .get(row_position as usize)
            .ok_or(TimelineError::MissingRow { row_position })?;
        let binding = binding_at(bindings, row, row_position as usize)?;

        stack.fld_m32(row.target);
        stack.fsub_m32(row.previous);
        stack.fcom_m32(ZERO);
        if stack.status & C0 != 0 {
            stack.fchs();
        }
        if binding.binding_flags & 1 != 0 {
            stack.fcom_m32(HALF);
            if stack.status & (C0 | C3) == 0 {
                stack.fsubr_m32(ONE);
            }
        }
        stack.fld_m32(0x447a_0000); // 1000 milliseconds per second
        stack.fmul_st0_st1();
        stack.fld_m32(multiplier);
        stack.fmul_m32(binding.rate);
        stack.fdivp_st1();
        stack.fadd_m32(self.start_ms);
        let candidate = stack.fstp_m32();
        stack.fstp_st0();

        stack.fld_m32(self.end_ms);
        if stack.fcomp_m32(candidate) & (C0 | C3) != 0 {
            self.end_ms = candidate;
        }
        Ok(())
    }

    /// Control.dll RVA 0x221b0. The difference stays live on x87 through
    /// division, including when it exceeds the binary32 exponent range.
    pub fn update_inverse_221b0(&mut self, stack: &mut X87Stack) {
        stack.fld_m32(self.end_ms);
        stack.fsub_m32(self.start_ms);
        if stack.fcom_m32(ZERO) & (C0 | C3) != 0 {
            stack.fstp_st0();
            self.inverse_ms = ONE;
        } else {
            stack.fld_m32(ONE);
            stack.fdiv_st0_st1();
            self.inverse_ms = stack.fstp_m32();
            stack.fstp_st0();
        }
    }
}

/// The mutable clock words and ready byte owned by one timeline device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimelineScheduleState {
    pub clock: TimelineClock,
    pub ready: u8,
}

/// Access to the live owner list and its devices. Device identities must remain
/// stable across callbacks while the corresponding device exists.
pub trait TimelineScheduleOwner {
    type Device: Copy;
    type Error;

    /// Current owner +0x5c0, reread after each finish.
    fn device_count(&self) -> u32;
    /// Physical slot lookup, independent of the current count. In 0x2dc50
    /// the slot is reloaded after sampling even if the count has decreased.
    fn device_at(&self, position: u32) -> Option<Self::Device>;
    /// Current owner +0xd4, read after the device's update loop.
    fn publish_after_update(&self) -> bool;
    /// Lookup only. This operation must not invoke a callback.
    fn device_state(&mut self, device: Self::Device) -> Option<&mut TimelineScheduleState>;
    /// Sample at a binary32 millisecond clock word.
    fn sample(
        &mut self,
        device: Self::Device,
        now_ms: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
    fn update(
        &mut self,
        device: Self::Device,
        elapsed_ms: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
    fn finish(
        &mut self,
        device: Self::Device,
        now_ms: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimelineScheduleError<D, E> {
    MissingSlot { position: u32 },
    MissingDevice { device: D },
    Callback(E),
}

fn schedule_device<O: TimelineScheduleOwner>(
    owner: &mut O,
    device: O::Device,
) -> Result<&mut TimelineScheduleState, TimelineScheduleError<O::Device, O::Error>> {
    owner
        .device_state(device)
        .ok_or(TimelineScheduleError::MissingDevice { device })
}

fn schedule_slot<O: TimelineScheduleOwner>(
    owner: &O,
    position: u32,
) -> Result<O::Device, TimelineScheduleError<O::Device, O::Error>> {
    owner
        .device_at(position)
        .ok_or(TimelineScheduleError::MissingSlot { position })
}

/// Control.dll RVA 0x2d260. The current device is retained across its update
/// loop. The owner count and publication flag are read again after callbacks.
pub fn schedule_2d260<O: TimelineScheduleOwner>(
    owner: &mut O,
    now_ms: u32,
    stack: &mut X87Stack,
) -> Result<(), TimelineScheduleError<O::Device, O::Error>> {
    let mut updated_any = false;
    let mut position = 0;
    while position < owner.device_count() {
        let device = schedule_slot(owner, position)?;
        loop {
            let state = *schedule_device(owner, device)?;
            stack.fld_m32(now_ms);
            let expired = stack.fcomp_m32(state.clock.end_ms) & (C0 | C3) == 0;
            if !expired && state.ready != 0 {
                break;
            }

            owner
                .sample(device, now_ms, stack)
                .map_err(TimelineScheduleError::Callback)?;
            let state = schedule_device(owner, device)?;
            stack.fld_m32(state.clock.end_ms);
            stack.fsub_m32(state.clock.start_ms);
            let mut elapsed = stack.fstp_m32();
            stack.fld_m32(state.clock.end_ms);
            if stack.fcomp_m32(state.clock.start_ms) & C3 != 0 || state.ready == 0 {
                stack.fld_m32(now_ms);
                stack.fsub_m32(state.clock.start_ms);
                state.clock.end_ms = now_ms;
                elapsed = stack.fstp_m32();
            }
            state.clock.start_ms = state.clock.end_ms;
            owner
                .update(device, elapsed, stack)
                .map_err(TimelineScheduleError::Callback)?;
            let state = schedule_device(owner, device)?;
            state.ready = 1;
            state.clock.update_inverse_221b0(stack);
            updated_any = true;
        }

        if owner.publish_after_update() && updated_any {
            owner
                .sample(device, now_ms, stack)
                .map_err(TimelineScheduleError::Callback)?;
        }
        schedule_device(owner, device)?;
        owner
            .finish(device, now_ms, stack)
            .map_err(TimelineScheduleError::Callback)?;
        position += 1;
    }
    Ok(())
}

/// Control.dll RVA 0x2dc50. Finish uses the slot reloaded after sampling.
pub fn sample_all_2dc50<O: TimelineScheduleOwner>(
    owner: &mut O,
    now_ms: u32,
    stack: &mut X87Stack,
) -> Result<(), TimelineScheduleError<O::Device, O::Error>> {
    let mut position = 0;
    while position < owner.device_count() {
        let device = schedule_slot(owner, position)?;
        schedule_device(owner, device)?;
        owner
            .sample(device, now_ms, stack)
            .map_err(TimelineScheduleError::Callback)?;
        let device = schedule_slot(owner, position)?;
        schedule_device(owner, device)?;
        owner
            .finish(device, now_ms, stack)
            .map_err(TimelineScheduleError::Callback)?;
        position += 1;
    }
    Ok(())
}

/// Binding data shared by source tracks. The flag words belong to separate
/// native objects and remain unchanged during sampling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimelineBinding {
    pub node: u32,
    pub binding_flags: u32,
    pub authored_flags: u32,
    pub initial: u32,
    /// Authored track rate at +0x18, as a binary32 word.
    pub rate: u32,
}

/// One source track. The binding index addresses the owner's binding table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimelineTrack {
    pub binding: u32,
    pub current: u32,
    pub previous: u32,
    pub target: u32,
    pub wrap: u8,
}

impl TimelineTrack {
    /// Control.dll RVA 0x2b370. The current and target words are copied
    /// before the target is wrapped or clamped.
    pub fn set_target_2b370(&mut self, target: u32, stack: &mut X87Stack) {
        self.previous = self.current;
        self.target = target;
        if self.wrap != 0 {
            stack.fld_m32(target);
            if stack.fcomp_m32(ONE) & (C0 | C3) == 0 {
                stack.fld_m32(target);
                stack.fsub_m32(ONE);
                self.target = stack.fstp_m32();
            }
            stack.fld_m32(self.target);
            if stack.fcomp_m32(ZERO) & C0 != 0 {
                stack.fld_m32(self.target);
                stack.fadd_m32(ONE);
                self.target = stack.fstp_m32();
            }
        } else {
            stack.fld_m32(ONE);
            let selected = if stack.fcomp_m32(target) & C0 != 0 {
                ONE
            } else {
                target
            };
            stack.fld_m32(ZERO);
            self.target = if stack.fcomp_m32(selected) & (C0 | C3) != 0 {
                selected
            } else {
                ZERO
            };
        }
    }
}

/// Calls made to the device or its AniMesh provider, in native order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimelineCall {
    Raw { node: u32, current: u32 },
    Offset,
    Pose { node: u32, phase: u32, weight: u32 },
    Event { node: u32, code: u32, mask: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimelineError {
    /// A linked first row would read before the native track array.
    FirstRowLinked,
    /// The requested track position is outside the device's track array.
    MissingRow { row_position: u32 },
    /// The source track refers outside the owner's binding table.
    MissingBinding { row: usize, binding: u32 },
}

/// A source layout error or an interrupted device/mesh callback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimelineSampleError<E> {
    Layout(TimelineError),
    Callback(E),
}

impl<E> From<TimelineError> for TimelineSampleError<E> {
    fn from(error: TimelineError) -> Self {
        Self::Layout(error)
    }
}

fn binding_at<'a>(
    bindings: &'a [TimelineBinding],
    row: &TimelineTrack,
    index: usize,
) -> Result<&'a TimelineBinding, TimelineError> {
    bindings
        .get(row.binding as usize)
        .ok_or(TimelineError::MissingBinding {
            row: index,
            binding: row.binding,
        })
}

/// Control.dll RVA 0x219b0. Each track retains nonnegative phase words and
/// receives the low wrap byte from its effective binding flags.
pub fn initialize_tracks_219b0(
    bindings: &[TimelineBinding],
    rows: &mut [TimelineTrack],
    stack: &mut X87Stack,
) -> Result<(), TimelineError> {
    for (index, row) in rows.iter_mut().enumerate() {
        let binding = binding_at(bindings, row, index)?;
        stack.fld_m32(binding.initial);
        stack.fld_m32(row.current);
        if stack.fcomp_m32(ZERO) & C0 != 0 {
            row.current = stack.fst_m32();
        }
        stack.fld_m32(row.previous);
        if stack.fcomp_m32(ZERO) & C0 != 0 {
            row.previous = stack.fst_m32();
        }
        stack.fld_m32(row.target);
        if stack.fcomp_m32(ZERO) & C0 != 0 {
            row.target = stack.fstp_m32();
        } else {
            stack.fstp_st0();
        }
        row.wrap = (binding.binding_flags & 1) as u8;
    }
    Ok(())
}

/// Control.dll RVA 0x21a30. The callback returns the device offset word for
/// `Offset`; its return value is ignored for all other calls.
pub fn timeline_sample_21a30(
    clock: TimelineClock,
    bindings: &[TimelineBinding],
    rows: &mut [TimelineTrack],
    now_ms: u32,
    stack: &mut X87Stack,
    mut call: impl FnMut(TimelineCall) -> u32,
) -> Result<(), TimelineError> {
    match try_timeline_sample_21a30(clock, bindings, rows, now_ms, stack, |event, _| {
        Ok::<_, std::convert::Infallible>(call(event))
    }) {
        Ok(()) => Ok(()),
        Err(TimelineSampleError::Layout(error)) => Err(error),
        Err(TimelineSampleError::Callback(never)) => match never {},
    }
}

/// Word-returning adapter for the fallible timeline sampler.
/// For `Offset` the returned word is loaded into ST(0).
pub fn try_timeline_sample_21a30<E>(
    clock: TimelineClock,
    bindings: &[TimelineBinding],
    rows: &mut [TimelineTrack],
    now_ms: u32,
    stack: &mut X87Stack,
    mut call: impl FnMut(TimelineCall, &mut X87Stack) -> Result<u32, E>,
) -> Result<(), TimelineSampleError<E>> {
    try_timeline_sample_on_stack_21a30(clock, bindings, rows, now_ms, stack, |event, stack| {
        let value = call(event, stack)?;
        if event == TimelineCall::Offset {
            stack.fld_m32(value);
        }
        Ok(())
    })
}

/// Control.dll RVA 0x21a30 with callbacks on the same live x87 stack.
/// The `Offset` callback leaves the device's result in ST(0), as the native
/// virtual getter does. Other callbacks leave their own x87 effects intact.
/// Callbacks must leave the track and binding tables' addresses, lengths, and
/// contents unchanged. The sampler itself writes each track's current phase.
/// Native code retains the track base and current binding across each callback
/// and reloads the count and binding table for subsequent rows. Replacing or
/// resizing those tables requires a host that can resolve their live addresses.
/// An error stops at the callback and retains all earlier track writes.
pub fn try_timeline_sample_on_stack_21a30<E>(
    clock: TimelineClock,
    bindings: &[TimelineBinding],
    rows: &mut [TimelineTrack],
    now_ms: u32,
    stack: &mut X87Stack,
    mut call: impl FnMut(TimelineCall, &mut X87Stack) -> Result<(), E>,
) -> Result<(), TimelineSampleError<E>> {
    if let Some(row) = rows.first() {
        if binding_at(bindings, row, 0)?.binding_flags & 0x40 != 0 {
            return Err(TimelineError::FirstRowLinked.into());
        }
    }

    stack.fld_m32(now_ms);
    let factor = if stack.fcomp_m32(clock.end_ms) & C0 != 0 {
        stack.fld_m32(now_ms);
        stack.fsub_m32(clock.start_ms);
        stack.fmul_m32(clock.inverse_ms);
        stack.fstp_m32()
    } else {
        ONE
    };

    for i in 0..rows.len() {
        let row = rows[i];
        let binding = binding_at(bindings, &row, i)?;
        let current = if binding.binding_flags & 0x40 != 0 {
            rows[i - 1].current
        } else {
            stack.fld_m32(row.target);
            stack.fsub_m32(row.previous);
            if binding.binding_flags & 1 != 0 {
                stack.fcom_m32(ZERO);
                stack.fld_st(0);
                if stack.status & C0 != 0 {
                    stack.fchs();
                }
                if stack.fcomp_m32(HALF) & C0 == 0 {
                    let correction = if stack.fcom_m32(ZERO) & C3 != 0 {
                        ZERO
                    } else if stack.fcom_m32(ZERO) & (C0 | C3) != 0 {
                        MINUS_ONE
                    } else {
                        ONE
                    };
                    stack.fld_m32(correction);
                    stack.fxch(1);
                    stack.fsub_st0_st(1);
                    stack.fxch(1);
                    stack.fstp_st0();
                }
                stack.fmul_m32(factor);
                stack.fadd_m32(row.previous);
                let mut value = stack.fst_m32();
                // The upper test uses the live sum. The lower test reloads
                // the stored binary32 value.
                if stack.fcomp_m32(ONE) & (C0 | C3) == 0 {
                    stack.fld_m32(value);
                    stack.fsub_m32(ONE);
                    value = stack.fstp_m32();
                }
                stack.fld_m32(value);
                if stack.fcomp_m32(ZERO) & C0 != 0 {
                    stack.fld_m32(value);
                    stack.fadd_m32(ONE);
                    value = stack.fstp_m32();
                }
                value
            } else {
                stack.fmul_m32(factor);
                stack.fadd_m32(row.previous);
                let value = stack.fstp_m32();
                stack.fld_m32(ZERO);
                let selected = if stack.fcomp_m32(value) & (C0 | C3) != 0 {
                    value
                } else {
                    ZERO
                };
                stack.fld_m32(ONE);
                if stack.fcomp_m32(selected) & C0 != 0 {
                    ONE
                } else {
                    selected
                }
            }
        };
        rows[i].current = current;
        if binding.binding_flags & 0x10 != 0 {
            call(
                TimelineCall::Raw {
                    node: binding.node,
                    current,
                },
                stack,
            )
            .map_err(TimelineSampleError::Callback)?;
        }

        if binding.binding_flags & 4 == 0 {
            stack.fld_m32(ZERO);
            if i == 0 {
                stack.fstp_st0();
                call(TimelineCall::Offset, stack).map_err(TimelineSampleError::Callback)?;
            }
            stack.fadd_m32(current);
            let rendered = stack.fstp_m32();
            let rendered = normalize_rendered_phase(rendered, binding.authored_flags, stack);
            call(
                TimelineCall::Pose {
                    node: binding.node,
                    phase: rendered,
                    weight: ONE,
                },
                stack,
            )
            .map_err(TimelineSampleError::Callback)?;
        }

        if binding.binding_flags & 0x100 != 0 {
            stack.fld_m32(current);
            let code = if stack.fcomp_m32(ZERO) & C3 != 0 {
                0x100
            } else {
                0x101
            };
            call(
                TimelineCall::Event {
                    node: binding.node,
                    code,
                    mask: 0x20,
                },
                stack,
            )
            .map_err(TimelineSampleError::Callback)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
