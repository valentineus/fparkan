//! Control.dll 0x11130 provider-tree traversal.

use super::{update_stage, StageUpdate};
use crate::{
    apply_control_node_delta, control_node_provider_row, ControlResourceAccessError,
    MissionControlDeviceTableState, MissionControlNodeProviderRow,
    MissionControlNodeProviderTableStatus,
};
use fparkan_x87::X87Stack;

/// The provider table and the two calls made by the native traversal.
/// Reads are separate because either call can replace the table.
pub(super) trait StageCascadeContext {
    type Error;

    fn count(&mut self) -> Result<u32, Self::Error>;
    fn stage(&mut self, ordinal: u32) -> Result<u32, Self::Error>;
    fn flags(&mut self, ordinal: u32) -> Result<u32, Self::Error>;
    fn parent(&mut self, ordinal: u32) -> Result<u32, Self::Error>;
    fn amount(&mut self, ordinal: u32) -> Result<u32, Self::Error>;
    fn set_flags(&mut self, ordinal: u32, flags: u32) -> Result<(), Self::Error>;
    fn update(
        &mut self,
        ordinal: u32,
        effects: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
    /// Control.dll 0x10f30 with accumulation disabled.
    fn apply_delta(
        &mut self,
        ordinal: u32,
        delta: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
}

/// Control.dll RVA 0x11130. The parent flags and worsening decision are
/// captured after 0x11220. Each recursive return reads the current count.
pub(super) fn propagate_node_stage_11130<C: StageCascadeContext>(
    ctx: &mut C,
    ordinal: u32,
    effects: u32,
    stack: &mut X87Stack,
) -> Result<(), C::Error> {
    let previous = ctx.stage(ordinal)?;
    ctx.update(ordinal, effects, stack)?;
    let flags = ctx.flags(ordinal)?;
    let stage = ctx.stage(ordinal)?;
    let parent_protected = flags & 0xc0 != 0;
    let worsened = stage > previous || flags & 0x10 != 0;
    let mut child = ordinal.wrapping_add(1);
    while child < ctx.count()? {
        if ctx.parent(child)? == ordinal {
            let child_flags = ctx.flags(child)?;
            if child_flags & 0x140 == 0 {
                if parent_protected {
                    ctx.set_flags(child, child_flags | 0x80)?;
                } else {
                    if worsened {
                        ctx.set_flags(child, child_flags | 0x100)?;
                    }
                    let current = ctx.flags(child)?;
                    ctx.set_flags(child, current & !0x80)?;
                }
            }
            if worsened {
                stack.fld_m32(ctx.amount(child)?);
                stack.fchs();
                let delta = stack.fstp_m32();
                ctx.apply_delta(child, delta, stack)?;
            }
            propagate_node_stage_11130(ctx, child, effects, stack)?;
        }
        child = child.wrapping_add(1);
    }
    Ok(())
}

struct TableContext<'a> {
    table: &'a mut MissionControlDeviceTableState,
    mode: StageUpdate,
    errno: u32,
}

impl TableContext<'_> {
    fn row(
        &self,
        ordinal: u32,
    ) -> Result<&MissionControlNodeProviderRow, ControlResourceAccessError> {
        control_node_provider_row(self.table, ordinal)
    }

    fn row_mut(
        &mut self,
        ordinal: u32,
    ) -> Result<&mut MissionControlNodeProviderRow, ControlResourceAccessError> {
        let rows = match &mut self.table.node_provider_status {
            MissionControlNodeProviderTableStatus::Available(rows) => rows,
            MissionControlNodeProviderTableStatus::Unavailable(reason) => {
                return Err(ControlResourceAccessError::NodeProviderTableUnavailable(
                    reason.clone(),
                ));
            }
        };
        let row_count = rows.len();
        rows.get_mut(ordinal as usize).ok_or(
            ControlResourceAccessError::NodeProviderKeyOutOfRange {
                key: ordinal,
                row_count,
            },
        )
    }
}

impl StageCascadeContext for TableContext<'_> {
    type Error = ControlResourceAccessError;

    fn count(&mut self) -> Result<u32, Self::Error> {
        match &self.table.node_provider_status {
            MissionControlNodeProviderTableStatus::Available(rows) => u32::try_from(rows.len())
                .map_err(|_| ControlResourceAccessError::InvalidNodeStageState { key: u32::MAX }),
            MissionControlNodeProviderTableStatus::Unavailable(reason) => Err(
                ControlResourceAccessError::NodeProviderTableUnavailable(reason.clone()),
            ),
        }
    }

    fn stage(&mut self, ordinal: u32) -> Result<u32, Self::Error> {
        Ok(self.row(ordinal)?.current_stage)
    }

    fn flags(&mut self, ordinal: u32) -> Result<u32, Self::Error> {
        self.row(ordinal)?
            .current_flags
            .ok_or(ControlResourceAccessError::UnsupportedField {
                factory_tag: 0,
                field: "provider flags",
            })
    }

    fn parent(&mut self, ordinal: u32) -> Result<u32, Self::Error> {
        Ok(self
            .row(ordinal)?
            .initial_mesh_state
            .ok_or(ControlResourceAccessError::UnsupportedField {
                factory_tag: 0,
                field: "provider mesh metadata",
            })?
            .parent_index as u32)
    }

    fn amount(&mut self, ordinal: u32) -> Result<u32, Self::Error> {
        Ok(self.row(ordinal)?.current_amount_bits)
    }

    fn set_flags(&mut self, ordinal: u32, flags: u32) -> Result<(), Self::Error> {
        self.row_mut(ordinal)?.current_flags = Some(flags);
        Ok(())
    }

    fn update(
        &mut self,
        ordinal: u32,
        effects: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        let mode = match self.mode {
            StageUpdate::Explicit { .. } => StageUpdate::Explicit {
                effects: effects as u8 != 0,
            },
            StageUpdate::LiveDamage => StageUpdate::LiveDamage,
        };
        update_stage(self.table, ordinal, mode, stack, &mut self.errno).map(|_| ())
    }

    fn apply_delta(
        &mut self,
        ordinal: u32,
        delta: u32,
        _: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        apply_control_node_delta(self.table, ordinal, f32::from_bits(delta)).map(|_| ())
    }
}

pub(super) fn propagate_table(
    table: &mut MissionControlDeviceTableState,
    ordinal: u32,
    mode: StageUpdate,
) -> Result<(), ControlResourceAccessError> {
    let effects = match mode {
        StageUpdate::Explicit { effects } => u32::from(effects),
        StageUpdate::LiveDamage => 0,
    };
    // 0x11220 and the traversal share this frame's x87 state and CRT errno.
    let mut ctx = TableContext {
        table,
        mode,
        errno: 0,
    };
    let mut stack = X87Stack::EMPTY;
    propagate_node_stage_11130(&mut ctx, ordinal, effects, &mut stack)
}

#[cfg(test)]
mod tests;
