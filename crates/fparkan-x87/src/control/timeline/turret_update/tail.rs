//! Control.dll timeline adjustment and publication after the phase update.

use super::super::{
    binding_at,
    gun_alignment::{gun_alignment_28200, GunAlignmentInput},
    target_publication::{
        publish_28130, AuxiliaryTargetView, ChildAxis, CptColumn, PublicationView,
        TargetPublicationError, TurretTargetHost,
    },
    tracking_target::{locate_28c40, TrackingTargetError, TrackingTargetHost, TrackingTargetState},
    TimelineBinding, TimelineError, TimelineTrack, ONE, ZERO,
};
use super::TimelinePoseState;
use crate::X87Stack;

/// Additional fields of the authored and effective bindings, in binding order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimelineTailBinding {
    pub cpt_a: u32,
    pub cpt_b: u32,
    pub span: u32,
}

/// Values retained by the phase portion and by the previous publication.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimelineTailState {
    pub effective_mode: u32,
    pub mode_0_axis_scale: u32,
    /// Device +0xb0 and +0xb4.
    pub cached_target: [u32; 2],
}

/// Mutable arithmetic state shared by the timeline and its providers.
pub struct TimelineTailArithmetic<'a> {
    pub stack: &'a mut X87Stack,
    pub mxcsr: &'a mut u32,
    pub scratch: &'a mut u32,
    pub errno: &'a mut u32,
}

/// Fields accessed on each primary auxiliary device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimelineAuxiliary {
    pub speed: u32,           // +0x94
    pub gravity_factor: u32,  // +0x98
    pub target: [u32; 2],     // +0x108, +0x10c
    pub cpt_b: u32,           // +0x110
    pub cpt_a: u32,           // +0x114
    pub phase_result: u8,     // +0x118
    pub state: u32,           // +0x11c
    pub selector_sample: u32, // +0x170
    pub indicator: u32,       // +0x17c
}

pub trait TimelineTailHost: TrackingTargetHost {
    type Auxiliary: Copy;

    /// Owner +0x44, slot +0x10. Read the word addressed by its result.
    fn gravity(&mut self, arithmetic: &mut TimelineTailArithmetic<'_>) -> Result<u32, Self::Error>;
    /// Control.dll 0x1b4f0. Request the point and direction in mode 2.
    fn tail_cpt(
        &mut self,
        index: u32,
        mode: u32,
        arithmetic: &mut TimelineTailArithmetic<'_>,
    ) -> Result<([u32; 3], [u32; 3]), Self::Error>;
    /// The live count at device +0xcc.
    fn auxiliary_count(&self) -> u32;
    /// Physical primary slot at +0xc8. A handle stays valid through its callbacks.
    fn auxiliary_at(&self, index: u32) -> Option<Self::Auxiliary>;
    fn auxiliary(&mut self, auxiliary: Self::Auxiliary) -> Option<&mut TimelineAuxiliary>;
    /// Read secondary +0x94, with `None` for a null entry at +0xd8.
    fn secondary_weight(&self, index: u32) -> Result<Option<u32>, Self::Error>;
    /// Auxiliary virtual slot +0x10, selector 9. Leave the result in ST(0).
    fn selector_9(
        &mut self,
        auxiliary: Self::Auxiliary,
        arithmetic: &mut TimelineTailArithmetic<'_>,
    ) -> Result<(), Self::Error>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimelineTailError<E> {
    Timeline(TimelineError),
    Target(TrackingTargetError<E>),
    MissingAuxiliary { index: u32 },
    Host(E),
}

impl<E> From<TimelineError> for TimelineTailError<E> {
    fn from(error: TimelineError) -> Self {
        Self::Timeline(error)
    }
}

fn tail_binding(
    bindings: &[TimelineTailBinding],
    track: &TimelineTrack,
    row: usize,
) -> Result<TimelineTailBinding, TimelineError> {
    bindings
        .get(track.binding as usize)
        .copied()
        .ok_or(TimelineError::MissingBinding {
            row,
            binding: track.binding,
        })
}

struct TailPublication<'a, H> {
    host: &'a mut H,
    mode: &'a u32,
    target: &'a TrackingTargetState,
    cached: &'a mut [u32; 2],
    rows: &'a [TimelineTrack],
    bindings: &'a [TimelineTailBinding],
    mxcsr: &'a mut u32,
    scratch: &'a mut u32,
    errno: &'a mut u32,
}

impl<H: TimelineTailHost> TurretTargetHost for TailPublication<'_, H> {
    type Error = TimelineTailError<H::Error>;
    type Turret = ();
    type Auxiliary = H::Auxiliary;
    type SelectorReturn = ();

    fn publication_view(&mut self, _: ()) -> Option<PublicationView<'_>> {
        let [cached_id, cached_part] = &mut self.cached;
        Some(PublicationView {
            mode: self.mode,
            current: [&self.target.target_id, &self.target.part],
            published: [cached_id, cached_part],
        })
    }

    fn auxiliary_count(&mut self, _: ()) -> Result<u32, Self::Error> {
        Ok(self.host.auxiliary_count())
    }

    fn auxiliary_at(&mut self, _: (), index: u32) -> Result<Option<Self::Auxiliary>, Self::Error> {
        Ok(self.host.auxiliary_at(index))
    }

    fn auxiliary_view(&mut self, child: Self::Auxiliary) -> Option<AuxiliaryTargetView<'_>> {
        let device = self.host.auxiliary(child)?;
        let [id, node] = &mut device.target;
        Some(AuxiliaryTargetView {
            target: [id, node],
            cpt_b: &mut device.cpt_b,
            cpt_a: &mut device.cpt_a,
            state: &mut device.state,
            selector_sample: &mut device.selector_sample,
            indicator: &mut device.indicator,
        })
    }

    fn selector_9(
        &mut self,
        child: Self::Auxiliary,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        self.host
            .selector_9(
                child,
                &mut TimelineTailArithmetic {
                    stack,
                    mxcsr: self.mxcsr,
                    scratch: self.scratch,
                    errno: self.errno,
                },
            )
            .map_err(TimelineTailError::Host)
    }

    fn axis_cpt(
        &mut self,
        _: (),
        axis: ChildAxis,
        column: CptColumn,
    ) -> Result<Option<u32>, Self::Error> {
        let row = match axis {
            ChildAxis::First => 0,
            ChildAxis::Second => 1,
        };
        let track = self.rows.get(row).ok_or(TimelineError::MissingRow {
            row_position: row as u32,
        })?;
        let binding = tail_binding(self.bindings, track, row)?;
        Ok(Some(match column {
            CptColumn::A => binding.cpt_a,
            CptColumn::B => binding.cpt_b,
        }))
    }
}

/// Control.dll RVA 0x27470, common tail at 0x27dd6. The input pose and
/// target pair are the values after the phase and target-validation paths.
pub fn update_tail_27470<H: TimelineTailHost>(
    pose: &mut TimelinePoseState,
    state: &mut TimelineTailState,
    target: &TrackingTargetState,
    rows: &mut [TimelineTrack],
    bindings: &[TimelineBinding],
    tail_bindings: &[TimelineTailBinding],
    host: &mut H,
    arithmetic: &mut TimelineTailArithmetic<'_>,
) -> Result<(), TimelineTailError<H::Error>> {
    let first = rows
        .first()
        .ok_or(TimelineError::MissingRow { row_position: 0 })?;
    let second = rows
        .get(1)
        .ok_or(TimelineError::MissingRow { row_position: 1 })?;
    let axes = [
        tail_binding(tail_bindings, first, 0)?,
        tail_binding(tail_bindings, second, 1)?,
    ];
    if host.auxiliary_count() != 0 {
        let gravity = host.gravity(arithmetic).map_err(TimelineTailError::Host)?;
        let mut displacement = pose.raw;
        let mut axis_scale = if state.effective_mode == 0x400 {
            state.mode_0_axis_scale
        } else {
            ZERO
        };
        let mut target_position = [0; 3];
        if locate_28c40(target, &mut target_position, host, arithmetic.stack)
            .map_err(TimelineTailError::Target)?
            .is_some()
        {
            let (origin, direction) = host
                .tail_cpt(axes[0].cpt_a, 2, arithmetic)
                .map_err(TimelineTailError::Host)?;
            axis_scale = direction[2];
            if state.effective_mode != 0x400 {
                displacement = target_position;
            }
            for (component, origin) in displacement.iter_mut().zip(origin) {
                arithmetic.stack.fld_m32(*component);
                arithmetic.stack.fsub_m32(origin);
                *component = arithmetic.stack.fstp_m32();
            }
        }

        let tracking = u8::from(state.effective_mode != 0x200);
        let mut index = 0;
        for row in 2..rows.len() {
            let child_binding = *binding_at(bindings, &rows[row], row)?;
            if child_binding.binding_flags & 0x40 != 0 {
                continue;
            }
            let parent_flags = binding_at(bindings, &rows[1], 1)?.binding_flags;
            let mut input = GunAlignmentInput {
                parent_target: rows[1].target,
                parent_flags,
                child_binding,
                span: tail_binding(tail_bindings, &rows[row], row)?.span,
                displacement,
                tracking,
                axis_scale,
                coefficient: ZERO,
                velocity: ZERO,
                weight: ONE,
            };
            let missing = || TimelineTailError::MissingAuxiliary { index };
            let auxiliary = if child_binding.binding_flags & 0x2000 != 0 {
                None
            } else {
                input.weight = host
                    .secondary_weight(index)
                    .map_err(TimelineTailError::Host)?
                    .unwrap_or(ONE);
                let auxiliary = host.auxiliary_at(index).ok_or_else(missing)?;
                let state = host.auxiliary(auxiliary).ok_or_else(missing)?;
                input.velocity = state.speed;
                arithmetic.stack.fld_m32(gravity);
                arithmetic.stack.fmul_m32(state.gravity_factor);
                input.coefficient = arithmetic.stack.fstp_m32();
                Some(auxiliary)
            };
            let al = gun_alignment_28200(
                &mut pose.clock,
                &mut rows[row],
                &input,
                arithmetic.stack,
                arithmetic.mxcsr,
                arithmetic.scratch,
                arithmetic.errno,
            );
            if let Some(auxiliary) = auxiliary {
                host.auxiliary(auxiliary).ok_or_else(missing)?.phase_result = al;
                index += 1;
            }
        }
    }
    let pair = [target.target_id, target.part];
    if state.cached_target != pair {
        let mut publication = TailPublication {
            host,
            mode: &pose.mode,
            target,
            cached: &mut state.cached_target,
            rows,
            bindings: tail_bindings,
            mxcsr: arithmetic.mxcsr,
            scratch: arithmetic.scratch,
            errno: arithmetic.errno,
        };
        publish_28130(&mut publication, (), arithmetic.stack).map_err(|error| match error {
            TargetPublicationError::Host(error) => error,
            TargetPublicationError::MissingAuxiliary { index } => {
                TimelineTailError::MissingAuxiliary { index }
            }
            _ => unreachable!("the tail supplies its turret and resolves both axes"),
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
