//! Control.dll 0x27470, joining target tracking, pose phases and publication.

use super::{
    tail::{
        update_tail_27470, TimelineTailArithmetic, TimelineTailBinding, TimelineTailError,
        TimelineTailHost, TimelineTailState,
    },
    update_phases_27470, TimelinePoseError, TimelinePoseInput, TimelinePoseState,
};
use crate::control::timeline::{
    tracking_target::{
        track_28640_with_owner, TrackingOwnerMotion, TrackingTargetError, TrackingTargetState,
    },
    turret_geometry::{point_in_pose_space, pose_matrix_15f20, TimelinePoseGeometry},
    TimelineBinding, TimelineError, TimelineTrack, ZERO,
};

/// Owner words read by the update, in their original binary32 representation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimelineUpdateInput {
    pub owner_start_ms: u32,
    pub owner_end_ms: u32,
    pub hold_end: bool,
    pub complement: bool,
    pub delta_ms: u32,
    pub owner_velocity: [u32; 3],
}

/// Providers needed in addition to the target and publication interfaces.
pub trait TimelineUpdateHost: TimelineTailHost {
    /// Read owner fields without invoking a native callback. Override when the
    /// target providers can change the owner during a call.
    fn owner_motion(
        &mut self,
        snapshot: TrackingOwnerMotion,
    ) -> Result<TrackingOwnerMotion, Self::Error> {
        Ok(snapshot)
    }
    /// Read the owner timing and device flags after target tracking, without
    /// invoking a native callback. The elapsed argument remains the original
    /// input to 0x27470. The binding records must stay stable during the call.
    fn owner_timing(
        &mut self,
        snapshot: TimelineUpdateInput,
    ) -> Result<TimelineUpdateInput, Self::Error> {
        Ok(snapshot)
    }
    /// Control.dll 0x1b4f0, mode 0. The second call omits the direction output.
    fn pose_cpt(
        &mut self,
        index: u32,
        direction: bool,
        arithmetic: &mut TimelineTailArithmetic<'_>,
    ) -> Result<([u32; 3], [u32; 3]), Self::Error>;
    /// Owner +0x244 quaternion and +0x264 body matrix, read after both CPT calls.
    fn pose_source(&mut self) -> Result<([u32; 4], [u32; 16]), Self::Error>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimelineUpdateError<E> {
    Timeline(TimelineError),
    Host(E),
    Tracking(TrackingTargetError<E>),
    Pose(TimelinePoseError<E>),
    Tail(TimelineTailError<E>),
}

fn axis_metadata(
    rows: &[TimelineTrack],
    bindings: &[TimelineTailBinding],
    axis: usize,
) -> Result<TimelineTailBinding, TimelineError> {
    let row = rows.get(axis).ok_or(TimelineError::MissingRow {
        row_position: axis as u32,
    })?;
    bindings
        .get(row.binding as usize)
        .copied()
        .ok_or(TimelineError::MissingBinding {
            row: axis,
            binding: row.binding,
        })
}

/// Control.dll RVA 0x27470. The local effective mode can differ from device
/// +0x50. The target's position and validity alias the pose's +0x9c and +0xec.
pub fn update_27470<H: TimelineUpdateHost>(
    pose: &mut TimelinePoseState,
    tail: &mut TimelineTailState,
    target: &mut TrackingTargetState,
    rows: &mut [TimelineTrack],
    bindings: &[TimelineBinding],
    tail_bindings: &[TimelineTailBinding],
    input: TimelineUpdateInput,
    host: &mut H,
    arithmetic: &mut TimelineTailArithmetic<'_>,
) -> Result<(), TimelineUpdateError<H::Error>> {
    let first = axis_metadata(rows, tail_bindings, 0).map_err(TimelineUpdateError::Timeline)?;
    let second = axis_metadata(rows, tail_bindings, 1).map_err(TimelineUpdateError::Timeline)?;
    target.position = pose.raw;
    target.validity = pose.validity;
    let accepted = if pose.mode == 0x400 {
        let snapshot = TrackingOwnerMotion {
            velocity: input.owner_velocity,
            cpt_index: first.cpt_a,
        };
        let result = track_28640_with_owner(target, host, arithmetic.stack, |host| {
            host.owner_motion(snapshot)
        });
        // These fields alias +0x9c/+0xec even when a provider fails.
        pose.raw = target.position;
        pose.validity = target.validity;
        result.map_err(TimelineUpdateError::Tracking)?
    } else {
        false
    };

    let timing = if matches!(pose.mode, 0x100 | 0x200 | 0x400) {
        host.owner_timing(input)
            .map_err(TimelineUpdateError::Host)?
    } else {
        input
    };
    let geometry = if accepted {
        if !timing.hold_end {
            pose.clock.end_ms = timing.owner_end_ms;
        }
        let (origin, normal) = host
            .pose_cpt(first.cpt_a, true, arithmetic)
            .map_err(TimelineUpdateError::Host)?;
        let (reference, _) = host
            .pose_cpt(first.cpt_b, false, arithmetic)
            .map_err(TimelineUpdateError::Host)?;
        let (quaternion, body) = host.pose_source().map_err(TimelineUpdateError::Host)?;
        let matrix = pose_matrix_15f20(quaternion, &body, arithmetic.mxcsr, arithmetic.stack);
        let mut point = pose.raw;
        point_in_pose_space(&matrix, &mut point, arithmetic.mxcsr);
        tail.mode_0_axis_scale = normal[2];
        Some(TimelinePoseGeometry {
            origin,
            normal,
            reference,
            point,
        })
    } else {
        tail.mode_0_axis_scale = ZERO;
        None
    };
    tail.effective_mode = if pose.mode == 0x400 && !accepted {
        0x100
    } else {
        pose.mode
    };
    update_phases_27470(
        pose,
        TimelinePoseInput {
            owner_start_ms: timing.owner_start_ms,
            owner_end_ms: timing.owner_end_ms,
            hold_end: timing.hold_end,
            complement: timing.complement,
            mode_400_accepted: accepted,
            spans: [first.span, second.span],
            delta_ms: input.delta_ms,
        },
        bindings,
        rows,
        arithmetic.stack,
        arithmetic.mxcsr,
        arithmetic.errno,
        |axis, stack, mxcsr, errno| {
            let geometry = geometry.as_ref().expect("accepted pose has geometry");
            if axis == 0 {
                geometry.yaw(stack, mxcsr, errno);
            } else {
                geometry.pitch(stack, mxcsr, errno);
            }
            Ok(())
        },
    )
    .map_err(TimelineUpdateError::Pose)?;
    target.position = pose.raw;
    target.validity = pose.validity;
    update_tail_27470(
        pose,
        tail,
        target,
        rows,
        bindings,
        tail_bindings,
        host,
        arithmetic,
    )
    .map_err(TimelineUpdateError::Tail)
}
