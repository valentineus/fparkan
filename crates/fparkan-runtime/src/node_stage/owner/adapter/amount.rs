//! Control.dll 0x10f30 and 0x11220 on the same loaded owner.

use super::{OwnerStage, OwnerStageError, OwnerStageServices};
use crate::{
    node_amount::{
        apply_node_delta_10f30, NodeAmountContext, NodeAmountField, NodeAmountOwnerField,
    },
    node_stage::update::{update_stage_11220, OwnerNodeAmountState, OwnerStageRow},
};
use fparkan_msh::set_node_type1_5750;
use fparkan_x87::X87Stack;

impl<S: OwnerStageServices> OwnerStage<'_, S> {
    fn amount_state(&self) -> Result<&OwnerNodeAmountState, OwnerStageError> {
        self.damage
            .node_amount
            .as_ref()
            .ok_or(OwnerStageError::Missing {
                rva: 0x10fce,
                field: "owner depletion schedule",
            })
    }

    fn amount_state_mut(&mut self) -> Result<&mut OwnerNodeAmountState, OwnerStageError> {
        self.damage
            .node_amount
            .as_mut()
            .ok_or(OwnerStageError::Missing {
                rva: 0x10fce,
                field: "owner depletion schedule",
            })
    }

    /// Control.dll owner +0x590, read after the clock callback.
    pub fn node_amount_bits(&self) -> Result<u32, OwnerStageError> {
        self.owner
            .table
            .node_provider_amount_bits
            .ok_or(OwnerStageError::Missing {
                rva: 0x10f06,
                field: "provider aggregate",
            })
    }

    /// Control.dll owner +0x598.
    pub fn node_stage_requested(&self) -> bool {
        self.owner.table.node_provider_dirty
    }

    /// Apply Control.dll 0x10f30 to the live provider and mesh storage.
    pub fn apply_node_delta(
        &mut self,
        ordinal: u32,
        delta: u32,
        accumulate: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<(), OwnerStageError> {
        apply_node_delta_10f30(self, ordinal, delta, accumulate, stack, errno)
    }

    /// Publish Control.dll 0x11220 on this owner and its existing scene.
    pub fn update_node_stage(
        &mut self,
        ordinal: u32,
        effects: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<bool, OwnerStageError> {
        update_stage_11220(self, stack, errno, ordinal, effects)
            .map_err(|source| OwnerStageError::StageUpdate(Box::new(source)))
    }
}

impl<S: OwnerStageServices> NodeAmountContext for OwnerStage<'_, S> {
    type Error = OwnerStageError;
    type Row = OwnerStageRow;

    fn bind_row(&mut self, ordinal: u32) -> Result<Self::Row, Self::Error> {
        self.owner.bind_provider(ordinal)
    }

    fn read_row(&mut self, row: Self::Row, field: NodeAmountField) -> Result<u32, Self::Error> {
        self.owner.read_amount_row(row, field)
    }

    fn write_row(
        &mut self,
        row: Self::Row,
        field: NodeAmountField,
        value: u32,
    ) -> Result<(), Self::Error> {
        self.owner.write_amount_row(row, field, value)
    }

    fn read_owner(&mut self, field: NodeAmountOwnerField) -> Result<u32, Self::Error> {
        use NodeAmountOwnerField as Field;
        Ok(match field {
            Field::Aggregate => return self.node_amount_bits(),
            Field::Dirty => u32::from(self.owner.table.node_provider_dirty),
            Field::Selector => {
                if self.owner.table.node_provider_depletion_marked {
                    0xfffe
                } else {
                    self.amount_state()?.selector
                }
            }
            Field::Flags => self.amount_state()?.flags,
            Field::Class => {
                self.owner
                    .table
                    .native_control_class
                    .ok_or(OwnerStageError::Missing {
                        rva: 0x110ab,
                        field: "Control class",
                    })?
                    .class_id
            }
            Field::Clock => self.amount_state()?.clock,
            Field::ClockOffset => self.amount_state()?.clock_offset,
            Field::ScheduledClock => self.amount_state()?.scheduled_clock,
            Field::SuppressDepletion => {
                u32::from(self.owner.table.node_provider_distribution_suspended)
            }
        })
    }

    fn write_owner(&mut self, field: NodeAmountOwnerField, value: u32) -> Result<(), Self::Error> {
        use NodeAmountOwnerField as Field;
        match field {
            Field::Aggregate => self.owner.table.node_provider_amount_bits = Some(value),
            Field::Dirty => self.owner.table.node_provider_dirty = value as u8 != 0,
            Field::Selector => {
                self.amount_state_mut()?.selector = value;
                self.owner.table.node_provider_depletion_marked = value == 0xfffe;
            }
            Field::Flags => self.amount_state_mut()?.flags = value,
            Field::Clock => self.amount_state_mut()?.clock = value,
            Field::ClockOffset => self.amount_state_mut()?.clock_offset = value,
            Field::ScheduledClock => self.amount_state_mut()?.scheduled_clock = value,
            Field::Class | Field::SuppressDepletion => {
                return Err(OwnerStageError::Missing {
                    rva: 0x10f30,
                    field: "writable owner word",
                })
            }
        }
        Ok(())
    }

    fn maximum(&mut self, ordinal: u32, stack: &mut X87Stack) -> Result<u32, Self::Error> {
        self.services.node_maximum(self.owner.table, ordinal, stack)
    }

    fn publish(
        &mut self,
        ordinal: u32,
        ratio: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        set_node_type1_5750(
            self.owner.mesh.pose.view().properties,
            ordinal,
            0x200,
            ratio,
            stack,
        )
        .map_err(|source| OwnerStageError::Mesh {
            rva: 0x5750,
            source,
        })
    }

    fn schedule_present(&mut self) -> Result<bool, Self::Error> {
        Ok(self.services.node_schedule_present())
    }

    fn schedule(&mut self, stack: &mut X87Stack) -> Result<(), Self::Error> {
        self.services
            .schedule_node_depletion(self.owner.table, self.damage, stack)
    }

    fn update_stage(
        &mut self,
        ordinal: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<(), Self::Error> {
        self.update_node_stage(ordinal, 1, stack, errno).map(|_| ())
    }
}

#[cfg(test)]
mod tests;
