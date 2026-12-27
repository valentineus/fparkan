//! Control.dll's physical child lists for a factory-1 turret.

use super::TurretModeFields;
use crate::control::timeline::{DeviceTimelineError, OwnerTimeline};
use fparkan_x87::control::timeline::target_publication::{ChildAxis, CptColumn};
use fparkan_x87::control::timeline::{TimelineBinding, TimelineTrack};
use fparkan_x87::X87Stack;

/// Control.dll RVA 0x293f0 initializes the three turret axis globals.
#[cfg(test)]
pub(in crate::control) fn initialize_turret_axes_293f0(axes: &mut [u32; 3]) {
    axes[0] = 0x3f80_0000;
    axes[1] = 0x3f80_0000;
    axes[2] = 0x3f80_0000;
}

/// The +0xac initialization byte and the two pointer arrays at +0xc4/+0xd4.
/// Entries identify physical devices in the owning Control table. A null
/// pointer remains an entry, including after a failed tag search.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TurretChildren {
    pub initialized: u8,
    primary: Vec<Option<u32>>,
    secondary: Vec<Option<u32>>,
}

/// The calls at the current owner Control's IID 204 interface.
pub trait TurretChildrenHost {
    type Error;

    /// Slot +0x44, with the tag in EDX and the inclusive cursor on the stack.
    /// Control+0x2c3c0 returns -1 for a miss.
    fn find(&mut self, tag: u32, cursor: u32) -> Result<u32, Self::Error>;
    /// Read the physical device pointer at owner +0x5bc. A null pointer is
    /// represented by None. The caller never requests the -1 sentinel.
    fn device_at(&mut self, physical: u32) -> Result<Option<u32>, Self::Error>;
}

#[derive(Debug, Eq, PartialEq)]
pub enum TurretChildrenError<E> {
    Timeline(DeviceTimelineError),
    MissingTrack { index: usize },
    MissingBinding { binding: u32 },
    MissingSource { binding: u32 },
    Host(E),
}

impl TurretChildren {
    pub fn primary(&self) -> &[Option<u32>] {
        &self.primary
    }

    pub fn secondary(&self) -> &[Option<u32>] {
        &self.secondary
    }

    /// Control.dll RVA 0x27170. `axes` are the live words at +0x48070,
    /// +0x48074 and +0x48078. The descriptor flags are the turret's current
    /// descriptor word at +8. The x87 stack is shared with the caller.
    ///
    /// Errors leave earlier writes and completed appends in place.
    pub fn rebuild_27170<H: TurretChildrenHost>(
        &mut self,
        fields: &mut TurretModeFields,
        owner: &OwnerTimeline,
        tracks: &[TimelineTrack],
        descriptor_flags: u32,
        axes: [u32; 3],
        host: &mut H,
        stack: &mut X87Stack,
    ) -> Result<(), TurretChildrenError<H::Error>> {
        let bindings = owner.bindings().map_err(TurretChildrenError::Timeline)?;
        self.rebuild_bindings_27170(
            fields,
            bindings,
            tracks,
            descriptor_flags,
            axes,
            host,
            stack,
        )
    }

    fn rebuild_bindings_27170<H: TurretChildrenHost>(
        &mut self,
        fields: &mut TurretModeFields,
        bindings: &[TimelineBinding],
        tracks: &[TimelineTrack],
        descriptor_flags: u32,
        axes: [u32; 3],
        host: &mut H,
        stack: &mut X87Stack,
    ) -> Result<(), TurretChildrenError<H::Error>> {
        if self.initialized == 0 {
            for axis in 0..2 {
                let track = tracks
                    .get(axis)
                    .ok_or(TurretChildrenError::MissingTrack { index: axis })?;
                let binding = bindings.get(track.binding as usize).ok_or(
                    TurretChildrenError::MissingBinding {
                        binding: track.binding,
                    },
                )?;
                fields.raw[axis] = binding.initial;
            }
            if descriptor_flags & 0x0400_0000 != 0 {
                // Native stores each subtraction to a local binary32 before
                // writing any of the three turret words.
                let mut inverted = [0; 3];
                for axis in 0..3 {
                    stack.fld_m32(axes[axis]);
                    stack.fsub_m32(fields.raw[axis]);
                    inverted[axis] = stack.fstp_m32();
                }
                fields.raw = inverted;
            }
            self.initialized = 1;
            fields.cache = fields.raw;
        }

        // 0x0a7a0(0) clears the live counts and retains the allocations.
        self.primary.clear();
        self.secondary.clear();
        let mut primary_cursor = 0;
        let mut secondary_cursor = 0;
        for track in tracks.iter().skip(2) {
            let binding = bindings.get(track.binding as usize).ok_or(
                TurretChildrenError::MissingBinding {
                    binding: track.binding,
                },
            )?;
            if binding.binding_flags & (0x40 | 0x2000) != 0 {
                continue;
            }
            let tag30 = host
                .find(30, primary_cursor)
                .map_err(TurretChildrenError::Host)?;
            let tag2 = host
                .find(2, primary_cursor)
                .map_err(TurretChildrenError::Host)?;
            let primary = tag30.min(tag2);
            let pointer = if primary == u32::MAX {
                None
            } else {
                host.device_at(primary).map_err(TurretChildrenError::Host)?
            };
            self.primary.push(pointer);
            primary_cursor = primary.wrapping_add(1);

            let secondary = host
                .find(24, secondary_cursor)
                .map_err(TurretChildrenError::Host)?;
            let pointer = if secondary == u32::MAX {
                None
            } else {
                host.device_at(secondary)
                    .map_err(TurretChildrenError::Host)?
            };
            self.secondary.push(pointer);
            secondary_cursor = secondary.wrapping_add(1);
        }
        Ok(())
    }
}

/// Owner-global CPT indices written to the child by Control.dll RVA 0x28130.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TurretChildPoints {
    pub child_110: u32,
    pub child_114: u32,
}

/// Resolve the two raw CPT indices at the time of the 0x28130 write. The
/// native -1 sentinel remains a valid raw value.
/// Native writes +0x114 before reading the second binding for +0x110.
/// A caller that models invalid bindings and partial writes must preserve
/// that ordering when applying these resolved values.
pub fn child_points_28130(
    owner: &OwnerTimeline,
    tracks: &[TimelineTrack],
) -> Result<TurretChildPoints, TurretChildrenError<core::convert::Infallible>> {
    resolve_child_points_28130(tracks, |binding| {
        owner.source(binding).map(|source| source.points)
    })
}

fn resolve_child_points_28130(
    tracks: &[TimelineTrack],
    source: impl Fn(u32) -> Option<[u32; 2]>,
) -> Result<TurretChildPoints, TurretChildrenError<core::convert::Infallible>> {
    let child_114 = resolve_child_axis_point(tracks, ChildAxis::First, CptColumn::A, &source)?;
    let child_110 = resolve_child_axis_point(tracks, ChildAxis::Second, CptColumn::B, &source)?;
    Ok(TurretChildPoints {
        child_110,
        child_114,
    })
}

/// Resolve one CPT read in 0x28130 before the caller performs its store.
pub(in crate::control) fn child_axis_point_28130(
    owner: &OwnerTimeline,
    tracks: &[TimelineTrack],
    axis: ChildAxis,
    column: CptColumn,
) -> Result<u32, TurretChildrenError<core::convert::Infallible>> {
    resolve_child_axis_point(tracks, axis, column, |binding| {
        owner.source(binding).map(|source| source.points)
    })
}

fn resolve_child_axis_point(
    tracks: &[TimelineTrack],
    axis: ChildAxis,
    column: CptColumn,
    source: impl FnOnce(u32) -> Option<[u32; 2]>,
) -> Result<u32, TurretChildrenError<core::convert::Infallible>> {
    let index = match axis {
        ChildAxis::First => 0,
        ChildAxis::Second => 1,
    };
    let track = tracks
        .get(index)
        .ok_or(TurretChildrenError::MissingTrack { index })?;
    let points = source(track.binding).ok_or(TurretChildrenError::MissingSource {
        binding: track.binding,
    })?;
    Ok(match column {
        CptColumn::A => points[0],
        CptColumn::B => points[1],
    })
}

#[cfg(test)]
mod tests;
