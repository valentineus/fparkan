//! Control.dll RVA 0x11220, provider stage publication.

pub use super::cleanup::{cleanup_11af0, NodeCleanupHost};
pub use super::owner::{
    OwnerDamageState, OwnerNodeAmountState, OwnerStage, OwnerStageArithmetic, OwnerStageData,
    OwnerStageError, OwnerStageMatrix, OwnerStageRow, OwnerStageServices, StageScene,
};
use crate::control::node_visibility::change_node_visibility_11920;
use crate::control::node_visibility::NodeVisibilityContext;
use fparkan_x87::{
    control::detached::{
        damage::EffectInputError,
        queue::{DetachedQueue, QueueError},
        resize::remove_motion_node,
    },
    crt::floor::ceil_3338a,
    X87Stack,
};

mod effects;
pub use effects::{EffectOwnerField, StageEffectAccess, StageEffectHost, StageEffectServices};

/// Words of the latched Control.dll provider row, at the indicated offsets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageProviderField {
    Parent,          // +04
    Amount,          // +08
    ProcessedAmount, // +0c
    Ratio,           // +14
    Stage,           // +18
    Count,           // +1c
    EffectIndex,     // +24
    Flags,           // +28
}

/// Owner access for Control.dll 0x11220. The provider token identifies the
/// physical row captured at entry, even if a callback replaces the table.
pub trait NodeStageHost:
    NodeVisibilityContext + NodeCleanupHost<Error = <Self as NodeVisibilityContext>::Error>
{
    type ProviderRow: Copy;

    fn resolve_stage_provider(
        &mut self,
        ordinal: u32,
    ) -> Result<Self::ProviderRow, <Self as NodeVisibilityContext>::Error>;
    fn read_stage_provider(
        &mut self,
        row: Self::ProviderRow,
        field: StageProviderField,
    ) -> Result<u32, <Self as NodeVisibilityContext>::Error>;
    fn write_stage_provider(
        &mut self,
        row: Self::ProviderRow,
        field: StageProviderField,
        value: u32,
    ) -> Result<(), <Self as NodeVisibilityContext>::Error>;
    fn motion_queue(
        &mut self,
    ) -> Result<&mut DetachedQueue<0x88>, <Self as NodeVisibilityContext>::Error>;
    fn set_mesh_stage(
        &mut self,
        stack: &mut X87Stack,
        ordinal: u32,
        stage: u32,
    ) -> Result<(), <Self as NodeVisibilityContext>::Error>;
}

#[derive(Debug, PartialEq, Eq)]
pub enum StageUpdateError<E> {
    Host(E),
    Queue(QueueError),
    EffectInput(EffectInputError),
}

/// Control.dll 0x11220 at 0x11346..0x11389.
///
/// The product is stored as binary64 before the CRT ceiling call. The
/// caller's x87 stack and errno remain live across all instructions.
pub(super) fn stage_from_ratio(
    count: u32,
    ratio: u32,
    stack: &mut X87Stack,
    errno: &mut u32,
) -> u32 {
    stack.fild_m64(i64::from(count));
    stack.fmul_m32(ratio);
    let product = stack.fstp_m64();
    ceil_3338a(stack, errno, product);
    let rounded = stack.fistp_m64() as u32;
    count.wrapping_sub(rounded).min(count)
}

/// Execute 0x11220 on the physical provider row captured at entry.
/// The boolean reports whether the computed stage differed at 0x1138b.
pub fn update_stage_11220<H: StageEffectHost>(
    host: &mut H,
    stack: &mut X87Stack,
    errno: &mut u32,
    ordinal: u32,
    effects: u32,
) -> Result<bool, StageUpdateError<<H as NodeVisibilityContext>::Error>> {
    use StageProviderField as Field;
    use StageUpdateError::{Host, Queue};

    let row = host.resolve_stage_provider(ordinal).map_err(Host)?;
    let flags = host.read_stage_provider(row, Field::Flags).map_err(Host)?;
    if flags & 0x1c0 != 0 {
        if flags & 0x10 != 0 {
            if flags & 0xc0 != 0 {
                return Ok(false);
            }
        } else {
            if flags & 0x40 != 0 {
                remove_motion_node(host.motion_queue().map_err(Host)?, ordinal).map_err(Queue)?;
            }
            let flags = host.read_stage_provider(row, Field::Flags).map_err(Host)?;
            host.write_stage_provider(row, Field::Flags, flags & !0x1c0)
                .map_err(Host)?;
            host.change_node_flags(stack, ordinal, 0x101, 4)
                .map_err(Host)?;
        }
    }

    let flags = host.read_stage_provider(row, Field::Flags).map_err(Host)?;
    if flags & 4 != 0 {
        let parent = host.read_stage_provider(row, Field::Parent).map_err(Host)?;
        let parent = host.resolve_stage_provider(parent).map_err(Host)?;
        let ratio = host
            .read_stage_provider(parent, Field::Ratio)
            .map_err(Host)?;
        host.write_stage_provider(row, Field::Ratio, ratio)
            .map_err(Host)?;
    }
    let stage = if flags & 8 != 0 {
        let parent = host.read_stage_provider(row, Field::Parent).map_err(Host)?;
        let parent = host.resolve_stage_provider(parent).map_err(Host)?;
        host.read_stage_provider(parent, Field::Stage)
            .map_err(Host)?
    } else {
        let count = host.read_stage_provider(row, Field::Count).map_err(Host)?;
        let ratio = host.read_stage_provider(row, Field::Ratio).map_err(Host)?;
        stage_from_ratio(count, ratio, stack, errno)
    };
    let count = host.read_stage_provider(row, Field::Count).map_err(Host)?;
    let stage = stage.min(count);
    let previous = host.read_stage_provider(row, Field::Stage).map_err(Host)?;
    let changed = stage != previous;
    if changed {
        let flags = host.read_stage_provider(row, Field::Flags).map_err(Host)?;
        host.write_stage_provider(row, Field::Flags, flags | 0x200)
            .map_err(Host)?;
        if effects as u8 != 0 {
            if stage > previous
                && host
                    .read_stage_provider(row, Field::EffectIndex)
                    .map_err(Host)?
                    != u32::MAX
            {
                effects::run_stage_effects(host, stack, ordinal)?;
            }
            cleanup_11af0(host, stack, ordinal).map_err(Host)?;
        }

        let count = host.read_stage_provider(row, Field::Count).map_err(Host)?;
        let mesh_stage = if stage < count {
            stage
        } else {
            count.wrapping_sub(1)
        };
        host.set_mesh_stage(stack, ordinal, mesh_stage)
            .map_err(Host)?;

        let flags = host.read_stage_provider(row, Field::Flags).map_err(Host)?;
        if flags & 2 == 0 {
            let count = host.read_stage_provider(row, Field::Count).map_err(Host)?;
            if stage == count {
                change_node_visibility_11920(host, stack, ordinal, 0).map_err(Host)?;
            } else {
                let old = host.read_stage_provider(row, Field::Stage).map_err(Host)?;
                if old == count {
                    change_node_visibility_11920(host, stack, ordinal, 1).map_err(Host)?;
                }
            }
        }
        host.write_stage_provider(row, Field::Stage, stage)
            .map_err(Host)?;
    }
    let amount = host.read_stage_provider(row, Field::Amount).map_err(Host)?;
    host.write_stage_provider(row, Field::ProcessedAmount, amount)
        .map_err(Host)?;
    Ok(changed)
}

#[cfg(test)]
#[path = "update/tests.rs"]
mod tests;
