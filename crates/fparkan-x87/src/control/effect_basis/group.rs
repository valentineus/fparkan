//! Control.dll effect group traversal and node and three-point placements.

use super::placement::type4_matrix_2800;
use crate::control::camera::points::CameraPoint;
use crate::X87Stack;

mod coordinates;
mod manager;
mod owner;
mod simple;
mod spatial;
use coordinates::effect_coordinates_2800;
pub use coordinates::EffectCoordinateSlot;
use manager::manager_command;
pub use manager::EffectManagerCommand;
pub use owner::EffectGroupOwnerState;
use owner::{clear_link_2800, schedule_2800};
pub use simple::{reset_body_motion_14400, EffectGroupMotion};
use spatial::spatial_matrix_2800;

/// A native 0x64-byte effect row, including its two fixed-width names.
pub type EffectRow = [u32; 25];

/// The owner +0x58 table has a 12-byte stride. The key is at +4 and
/// the node used when creating an effect is at +8.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EffectPoint {
    pub key: u32,
    /// Link-table word +8 used by the effect create call. The CPT's own
    /// node is stored separately in `point.node`.
    pub node: u32,
    pub point: CameraPoint,
}

/// Persistent owner fields touched by the supported group operations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectGroupState {
    /// Native bytes at +0x378..+0x387.
    pub conditions: [u8; 16],
    /// Low byte of owner +0x618, copied to +0x387 on group entry.
    pub condition_tail: u8,
    /// Owner +0x5e4, incremented for an automatic effect selector.
    pub serial: u32,
    /// Additional owner fields used by types 15 and 17.
    pub owner: EffectGroupOwnerState,
}

/// The tables and module constant read by Control.dll +0x2800.
pub struct EffectGroupInputs<'a> {
    pub groups: &'a [&'a [EffectRow]],
    /// One value per group from owner +0x460, used for selectors and point lookup.
    pub group_values: &'a [u32],
    pub points: &'a [EffectPoint],
    pub scale: [u32; 3],
    /// Control.dll global +0x41db0, passed to scene +0x0c.
    pub scene_reference: [u32; 4],
}

/// Shared arithmetic state at external call boundaries.
pub struct EffectArithmetic<'a> {
    pub stack: &'a mut X87Stack,
    pub mxcsr: &'a mut u32,
    pub normalize_cell: &'a mut u32,
}

/// Virtual calls used by effect groups. Implementations own the actual
/// scene and effect objects and may update the floating-point state.
pub trait EffectGroupHost {
    type Error;

    fn clock_present(&self) -> bool;
    /// Clock object +0x20 receives the three native stack arguments.
    fn clock_control(
        &mut self,
        args: [u32; 3],
        fp: &mut EffectArithmetic<'_>,
    ) -> Result<(), Self::Error>;
    fn manager_present(&self) -> bool;
    fn spatial_source_present(&self) -> bool;
    /// Owner +0x38 slot +0x30 receives mode 2 and an initially zero vec4.
    fn spatial_source(
        &mut self,
        mode: u32,
        output: &mut [u32; 4],
        fp: &mut EffectArithmetic<'_>,
    ) -> Result<(), Self::Error>;
    fn manager_command(
        &mut self,
        command: EffectManagerCommand,
        id: u32,
        fp: &mut EffectArithmetic<'_>,
    ) -> Result<(), Self::Error>;
    /// Manager +0x34 receives the scene clock and node pair with the effect ID.
    fn manager_context(
        &mut self,
        id: u32,
        context: [u32; 2],
        fp: &mut EffectArithmetic<'_>,
    ) -> Result<(), Self::Error>;
    /// Owner +0x34 is the optional recipient for the type 15 notification.
    fn schedule_target_present(&self) -> bool;
    /// The recipient's slot +0x08 receives selector 0x15 and a two-word payload.
    fn schedule_owner(
        &mut self,
        selector: u32,
        payload: [u32; 2],
        owner: &mut EffectGroupOwnerState,
        fp: &mut EffectArithmetic<'_>,
    ) -> Result<(), Self::Error>;
    /// Type 17 invokes the link vtable's +0x1c with the address of owner +0x04.
    fn release_owner_link(
        &mut self,
        owner: &mut EffectGroupOwnerState,
        fp: &mut EffectArithmetic<'_>,
    ) -> Result<(), Self::Error>;
    /// The owner itself receives the converted coordinates through +0x0c or
    /// +0x10. It may change the same owner fields used by subsequent rows.
    fn owner_coordinates(
        &mut self,
        slot: EffectCoordinateSlot,
        position: [u32; 3],
        state: &mut EffectGroupState,
        motion: &mut EffectGroupMotion<'_>,
        fp: &mut EffectArithmetic<'_>,
    ) -> Result<(), Self::Error>;
    fn find(&mut self, names: &[u8; 64], fp: &mut EffectArithmetic<'_>)
        -> Result<u32, Self::Error>;
    fn clock_index(
        &mut self,
        group: u32,
        fp: &mut EffectArithmetic<'_>,
    ) -> Result<u32, Self::Error>;
    /// Owner +0x590, read after the clock callback.
    fn node_amount(&mut self) -> Result<u32, Self::Error>;
    /// Control.dll 0x10f30 on the same owner and provider rows.
    fn node_delta(
        &mut self,
        ordinal: u32,
        delta: u32,
        accumulate: u32,
        fp: &mut EffectArithmetic<'_>,
    ) -> Result<(), Self::Error>;
    /// Owner +0x598 is read again after 0x10f30.
    fn node_stage_requested(&self) -> bool;
    /// Control.dll 0x11220 on the same owner, with effects enabled.
    fn node_stage(
        &mut self,
        ordinal: u32,
        effects: u32,
        fp: &mut EffectArithmetic<'_>,
    ) -> Result<(), Self::Error>;
    fn scene_clock(&mut self, fp: &mut EffectArithmetic<'_>) -> Result<u32, Self::Error>;
    fn create(
        &mut self,
        resource: u32,
        context: [u32; 2],
        selector: u32,
        fp: &mut EffectArithmetic<'_>,
    ) -> Result<(), Self::Error>;
    /// Scene +0x0c receives the clock/index pair, mode 1, an initially
    /// zero output and the Control.dll +0x41db0 reference.
    fn scene_position(
        &mut self,
        context: [u32; 2],
        output: &mut [u32; 4],
        reference: &[u32; 4],
        fp: &mut EffectArithmetic<'_>,
    ) -> Result<(), Self::Error>;
    fn position(
        &mut self,
        selector: u32,
        position: [u32; 3],
        fp: &mut EffectArithmetic<'_>,
    ) -> Result<(), Self::Error>;
    /// Effect +0x24 receives the four words returned by scene +0x0c.
    fn transform(
        &mut self,
        selector: u32,
        mode: u32,
        transform: [u32; 4],
        fp: &mut EffectArithmetic<'_>,
    ) -> Result<(), Self::Error>;
    /// Effect +0x28 receives the full affine matrix for type 4.
    fn matrix(
        &mut self,
        selector: u32,
        mode: u32,
        matrix: [u32; 16],
        fp: &mut EffectArithmetic<'_>,
    ) -> Result<(), Self::Error>;
}

#[derive(Debug, PartialEq, Eq)]
pub enum EffectGroupError<E> {
    Host(E),
    MissingGroupValue(u32),
    MissingPoint {
        row: usize,
        index: u32,
    },
    MissingOwnerLink {
        row: usize,
    },
    /// Other native switch arms remain to be implemented.
    Unsupported {
        row: usize,
        kind: u32,
    },
}

// Control.dll RVA 0x22c0. The caller tests AL, although the upper
// three bytes of EAX also depend on the selected branch.
pub fn effect_condition_22c0(conditions: &[u8; 16], row: &EffectRow) -> u32 {
    let flags = row[0];
    let mask = row[1] as u16;
    let desired = row[2] as u16;
    let actual = conditions
        .iter()
        .enumerate()
        .fold(0_u16, |bits, (i, &v)| bits | (u16::from(v != 0) << i));
    if flags & 0x4000_0000 != 0 {
        (row[1] & 0xffff_ff00) | u32::from((actual ^ desired) & mask != 0)
    } else if flags & 0x2000_0000 != 0 {
        let equal_bits = !(actual ^ desired) & mask;
        (row[1] & 0xffff_ff00) | u32::from(equal_bits == 0)
    } else {
        (flags & 0xffff_ff00) | 1
    }
}

fn selector(state: &mut EffectGroupState, group: u32, row: &EffectRow) -> u32 {
    let low = if row[7] == u32::MAX {
        state.serial = state.serial.wrapping_add(1);
        state.serial & 0xffff
    } else {
        row[7]
    };
    group.wrapping_shl(16) | low
}

// Control.dll RVA 0x1b640. A missing key returns -1.
fn point_base(points: &[EffectPoint], key: u32) -> u32 {
    points
        .iter()
        .position(|point| point.key == key)
        .map_or(u32::MAX, |i| i as u32)
}

/// Control.dll RVA 0x2800. Implements traversal and the supported switch arms.
/// Other in-range opcodes stop at their dispatch boundary. Earlier writes and
/// callbacks remain visible on errors. Group indices outside the table are ignored.
///
/// # Errors
/// Reports missing point storage, unimplemented switch arms, and host failures.
pub fn play_effect_group_2800<H: EffectGroupHost>(
    state: &mut EffectGroupState,
    motion: &mut EffectGroupMotion<'_>,
    inputs: &EffectGroupInputs<'_>,
    group: u32,
    fp: &mut EffectArithmetic<'_>,
    host: &mut H,
) -> Result<(), EffectGroupError<H::Error>> {
    let Some(rows) = inputs.groups.get(group as usize) else {
        return Ok(());
    };
    let group_value = *inputs
        .group_values
        .get(group as usize)
        .ok_or(EffectGroupError::MissingGroupValue(group))?;
    state.conditions[15] = state.condition_tail;
    let mut started = false;
    let mut pending = false;
    for (index, row) in rows.iter().enumerate() {
        if !pending && row[0] & 0x8000_0000 != 0 {
            pending = true;
            started = false;
        }
        let mut force = false;
        if row[0] & 0x1000_0000 != 0 {
            force = !started && pending;
            pending = false;
            started = false;
        }
        if effect_condition_22c0(&state.conditions, row) & 0xff == 0 && !force {
            continue;
        }
        started = true;
        let kind = row[3];
        if kind > 0x1b {
            continue;
        }
        match kind {
            0 => {
                reset_body_motion_14400(motion);
                continue;
            }
            1 | 2 => {
                if host.clock_present() {
                    host.clock_control([0, 0x1ff + kind, 1], fp)
                        .map_err(EffectGroupError::Host)?;
                }
                continue;
            }
            6 | 9 | 16 | 22..=26 => continue,
            7 => {
                let clock_index = host
                    .clock_index(group_value, fp)
                    .map_err(EffectGroupError::Host)?;
                let ordinal = row[4].wrapping_add(clock_index.saturating_sub(1));
                let amount = host.node_amount().map_err(EffectGroupError::Host)?;
                fp.stack.fld_m32(amount);
                fp.stack.fchs();
                let delta = fp.stack.fstp_m32();
                host.node_delta(ordinal, delta, 1, fp)
                    .map_err(EffectGroupError::Host)?;
                if host.node_stage_requested() {
                    host.node_stage(ordinal, 1, fp)
                        .map_err(EffectGroupError::Host)?;
                }
                continue;
            }
            12 | 13 => {
                let slot = if kind == 12 {
                    EffectCoordinateSlot::Slot0c
                } else {
                    EffectCoordinateSlot::Slot10
                };
                let position = effect_coordinates_2800(row, fp);
                host.owner_coordinates(slot, position, state, motion, fp)
                    .map_err(EffectGroupError::Host)?;
                continue;
            }
            14 => {
                if host.manager_present() {
                    let clock_index = host
                        .clock_index(group_value, fp)
                        .map_err(EffectGroupError::Host)?;
                    let node = row[5].wrapping_add(clock_index.saturating_sub(1));
                    let scene = host.scene_clock(fp).map_err(EffectGroupError::Host)?;
                    let id = group_value.wrapping_shl(16).wrapping_add(row[4]);
                    host.manager_context(id, [scene, node], fp)
                        .map_err(EffectGroupError::Host)?;
                }
                continue;
            }
            15 => {
                if schedule_2800(&mut state.owner, fp) && host.schedule_target_present() {
                    host.schedule_owner(0x15, [7, 0], &mut state.owner, fp)
                        .map_err(EffectGroupError::Host)?;
                }
                continue;
            }
            17 => {
                clear_link_2800(&mut state.owner);
                if state.owner.link == 0 {
                    return Err(EffectGroupError::MissingOwnerLink { row: index });
                }
                host.release_owner_link(&mut state.owner, fp)
                    .map_err(EffectGroupError::Host)?;
                continue;
            }
            3 | 4 | 5 => {}
            _ => {
                let Some((command, id)) = manager_command(kind, group_value, row) else {
                    return Err(EffectGroupError::Unsupported { row: index, kind });
                };
                if host.manager_present() {
                    host.manager_command(command, id, fp)
                        .map_err(EffectGroupError::Host)?;
                }
                continue;
            }
        }
        if !host.manager_present() || (kind == 5 && !host.spatial_source_present()) {
            continue;
        }
        let mut names = [0; 64];
        for (chunk, word) in names.chunks_exact_mut(4).zip(row[9..25].iter()) {
            chunk.copy_from_slice(&word.to_le_bytes());
        }
        let resource = host.find(&names, fp).map_err(EffectGroupError::Host)?;
        if kind == 5 {
            let id = group_value.wrapping_shl(16).wrapping_add(row[7]);
            let mut position = [0; 4];
            host.spatial_source(2, &mut position, fp)
                .map_err(EffectGroupError::Host)?;
            let matrix = spatial_matrix_2800(position, fp);
            let scene = host.scene_clock(fp).map_err(EffectGroupError::Host)?;
            host.create(resource, [scene, 0], id, fp)
                .map_err(EffectGroupError::Host)?;
            host.matrix(id, 2, matrix, fp)
                .map_err(EffectGroupError::Host)?;
            continue;
        }
        let id = selector(state, group_value, row);
        if kind == 3 {
            let clock_index = host
                .clock_index(group_value, fp)
                .map_err(EffectGroupError::Host)?;
            let node = row[4].wrapping_add(clock_index.saturating_sub(1));
            let scene = host.scene_clock(fp).map_err(EffectGroupError::Host)?;
            host.create(resource, [scene, node], id, fp)
                .map_err(EffectGroupError::Host)?;
            let scene = host.scene_clock(fp).map_err(EffectGroupError::Host)?;
            let mut position = [0; 4];
            host.scene_position([scene, node], &mut position, &inputs.scene_reference, fp)
                .map_err(EffectGroupError::Host)?;
            host.position(id, [position[3]; 3], fp)
                .map_err(EffectGroupError::Host)?;
            host.transform(id, 1, position, fp)
                .map_err(EffectGroupError::Host)?;
        } else {
            let base = point_base(inputs.points, group_value);
            let first = base.wrapping_add(row[4]);
            let node = inputs
                .points
                .get(first as usize)
                .ok_or(EffectGroupError::MissingPoint {
                    row: index,
                    index: first,
                })?
                .node;
            let scene = host.scene_clock(fp).map_err(EffectGroupError::Host)?;
            host.create(resource, [scene, node], id, fp)
                .map_err(EffectGroupError::Host)?;
            let mut selected = [inputs.points[first as usize].point; 3];
            for i in 1..3 {
                let at = base.wrapping_add(row[4 + i]);
                selected[i] = inputs
                    .points
                    .get(at as usize)
                    .ok_or(EffectGroupError::MissingPoint {
                        row: index,
                        index: at,
                    })?
                    .point;
            }
            let matrix = type4_matrix_2800(
                fp.stack,
                selected,
                inputs.scale,
                fp.mxcsr,
                fp.normalize_cell,
            );
            host.matrix(id, 1, matrix, fp)
                .map_err(EffectGroupError::Host)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
