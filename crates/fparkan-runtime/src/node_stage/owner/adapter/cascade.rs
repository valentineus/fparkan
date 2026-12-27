//! Test composition of Control +0x11130 on the physical owner.

use super::{OwnerStage, OwnerStageError, OwnerStageServices};
use crate::{
    node_stage::{
        cascade::{propagate_node_stage_11130, StageCascadeContext},
        update::StageProviderField as Field,
    },
    MissionControlNodeProviderTableStatus,
};
use fparkan_x87::X87Stack;

struct Cascade<'a, 'b, 'c, S> {
    stage: &'a mut OwnerStage<'b, S>,
    errno: &'c mut u32,
}

impl<S: OwnerStageServices> Cascade<'_, '_, '_, S> {
    fn read(&self, ordinal: u32, field: Field) -> Result<u32, OwnerStageError> {
        let row = self.stage.owner.resolve_provider(ordinal)?;
        self.stage.owner.read_provider(row, field)
    }
}

impl<S: OwnerStageServices> StageCascadeContext for Cascade<'_, '_, '_, S> {
    type Error = OwnerStageError;

    fn count(&mut self) -> Result<u32, Self::Error> {
        match &self.stage.owner.table.node_provider_status {
            MissionControlNodeProviderTableStatus::Available(rows) => u32::try_from(rows.len())
                .map_err(|_| OwnerStageError::Missing {
                    rva: 0x11130,
                    field: "provider count",
                }),
            MissionControlNodeProviderTableStatus::Unavailable(reason) => {
                Err(OwnerStageError::ProviderTable {
                    rva: 0x11130,
                    reason: reason.clone(),
                })
            }
        }
    }

    fn stage(&mut self, ordinal: u32) -> Result<u32, Self::Error> {
        self.read(ordinal, Field::Stage)
    }

    fn flags(&mut self, ordinal: u32) -> Result<u32, Self::Error> {
        self.read(ordinal, Field::Flags)
    }

    fn parent(&mut self, ordinal: u32) -> Result<u32, Self::Error> {
        self.read(ordinal, Field::Parent)
    }

    fn amount(&mut self, ordinal: u32) -> Result<u32, Self::Error> {
        self.read(ordinal, Field::Amount)
    }

    fn set_flags(&mut self, ordinal: u32, flags: u32) -> Result<(), Self::Error> {
        let row = self.stage.owner.resolve_provider(ordinal)?;
        self.stage.owner.write_provider(row, Field::Flags, flags)
    }

    fn update(
        &mut self,
        ordinal: u32,
        effects: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        self.stage
            .update_node_stage(ordinal, effects, stack, self.errno)
            .map(|_| ())
    }

    fn apply_delta(
        &mut self,
        ordinal: u32,
        delta: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        self.stage
            .apply_node_delta(ordinal, delta, 0, stack, self.errno)
    }
}

impl<S: OwnerStageServices> OwnerStage<'_, S> {
    pub(super) fn cascade_physical(
        &mut self,
        ordinal: u32,
        effects: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<(), OwnerStageError> {
        propagate_node_stage_11130(&mut Cascade { stage: self, errno }, ordinal, effects, stack)
    }
}
