//! Control provider words and owner profile aggregates, borrowed in place.

use super::{OwnerStageData, OwnerStageError};
use crate::{
    control::node_visibility::VisibilityTotal, node_amount::NodeAmountField,
    node_stage::update::StageProviderField as Field, MissionControlNodeProviderRow,
    MissionControlNodeProviderTableStatus, MissionControlOwnerProfileLoadProjection,
};

/// A physical provider row in the current Control owner allocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnerStageRow {
    owner: crate::ObjectHandle,
    allocation: *const MissionControlNodeProviderRow,
    index: usize,
}

impl OwnerStageRow {
    pub(super) fn index(self) -> usize {
        self.index
    }
}

impl OwnerStageData<'_> {
    /// The captured physical row remains the destination after a callback.
    pub(super) fn read_amount_row(
        &self,
        row: OwnerStageRow,
        field: NodeAmountField,
    ) -> Result<u32, OwnerStageError> {
        let provider = self.borrowed_provider(row)?;
        Ok(match field {
            NodeAmountField::Amount => provider.current_amount_bits,
            NodeAmountField::Accumulated => provider.current_accumulated_delta_bits,
            NodeAmountField::Ratio => provider.current_type1_value_bits,
            NodeAmountField::Flags => provider.current_flags.ok_or(OwnerStageError::Missing {
                rva: 0x1106c,
                field: "provider flags",
            })?,
        })
    }

    pub(super) fn write_amount_row(
        &mut self,
        row: OwnerStageRow,
        field: NodeAmountField,
        value: u32,
    ) -> Result<(), OwnerStageError> {
        self.borrowed_provider(row)?;
        let provider = &mut self.provider_rows_mut(0x10f62)?[row.index()];
        match field {
            NodeAmountField::Amount => provider.current_amount_bits = value,
            NodeAmountField::Accumulated => provider.current_accumulated_delta_bits = value,
            NodeAmountField::Ratio => provider.current_type1_value_bits = value,
            NodeAmountField::Flags => {
                *provider
                    .current_flags
                    .as_mut()
                    .ok_or(OwnerStageError::Missing {
                        rva: 0x11076,
                        field: "provider flags",
                    })? = value;
            }
        }
        Ok(())
    }

    fn provider_rows(&self, rva: u32) -> Result<&[MissionControlNodeProviderRow], OwnerStageError> {
        match &self.table.node_provider_status {
            MissionControlNodeProviderTableStatus::Available(rows) => Ok(rows),
            MissionControlNodeProviderTableStatus::Unavailable(reason) => {
                Err(OwnerStageError::ProviderTable {
                    rva,
                    reason: reason.clone(),
                })
            }
        }
    }

    fn provider_rows_mut(
        &mut self,
        rva: u32,
    ) -> Result<&mut [MissionControlNodeProviderRow], OwnerStageError> {
        match &mut self.table.node_provider_status {
            MissionControlNodeProviderTableStatus::Available(rows) => Ok(rows),
            MissionControlNodeProviderTableStatus::Unavailable(reason) => {
                Err(OwnerStageError::ProviderTable {
                    rva,
                    reason: reason.clone(),
                })
            }
        }
    }

    /// Control.dll 0x11220 computes the physical row with 32-bit arithmetic.
    /// The returned index remains tied to that row across subsequent callbacks.
    pub(in crate::node_stage) fn resolve_provider(
        &self,
        ordinal: u32,
    ) -> Result<usize, OwnerStageError> {
        const RVA: u32 = 0x1124b;
        let offset = ordinal.wrapping_mul(0x2c);
        let row = (offset / 0x2c) as usize;
        if offset % 0x2c != 0 || row >= self.provider_rows(RVA)?.len() {
            return Err(OwnerStageError::ProviderAddress { rva: RVA, ordinal });
        }
        Ok(row)
    }

    pub(super) fn bind_provider(&self, ordinal: u32) -> Result<OwnerStageRow, OwnerStageError> {
        Ok(OwnerStageRow {
            owner: self.table.handle,
            allocation: self.provider_rows(0x1124b)?.as_ptr(),
            index: self.resolve_provider(ordinal)?,
        })
    }

    pub(super) fn borrowed_provider(
        &self,
        address: OwnerStageRow,
    ) -> Result<&MissionControlNodeProviderRow, OwnerStageError> {
        let rows = self.provider_rows(0x1124b)?;
        if self.table.handle != address.owner || rows.as_ptr() != address.allocation {
            return Err(OwnerStageError::Missing {
                rva: 0x1124b,
                field: "captured provider allocation",
            });
        }
        rows.get(address.index)
            .ok_or(OwnerStageError::ProviderAddress {
                rva: 0x1124b,
                ordinal: address.index as u32,
            })
    }

    pub(in crate::node_stage) fn read_provider(
        &self,
        row: usize,
        field: Field,
    ) -> Result<u32, OwnerStageError> {
        let rva = match field {
            Field::Parent => 0x11316,
            Field::Amount => 0x118ea,
            Field::ProcessedAmount => 0x118ed,
            Field::Ratio => 0x11329,
            Field::Stage => 0x1138b,
            Field::Count => 0x11346,
            Field::EffectIndex => 0x113ba,
            Field::Flags => 0x1124f,
        };
        let provider =
            self.provider_rows(rva)?
                .get(row)
                .ok_or(OwnerStageError::ProviderAddress {
                    rva,
                    ordinal: row as u32,
                })?;
        let missing = |field| OwnerStageError::Missing { rva, field };
        Ok(match field {
            Field::Parent => {
                provider
                    .initial_mesh_state
                    .ok_or_else(|| missing("provider parent"))?
                    .parent_index as u32
            }
            Field::Amount => provider.current_amount_bits,
            Field::ProcessedAmount => provider.processed_amount_bits,
            Field::Ratio => provider.current_type1_value_bits,
            Field::Stage => provider.current_stage,
            Field::Count => {
                provider
                    .initial_mesh_state
                    .ok_or_else(|| missing("provider stage count"))?
                    .stage_count
            }
            // The effect index belongs to the live effect mapping, outside this projection.
            Field::EffectIndex => return Err(missing("provider effect index")),
            Field::Flags => provider
                .current_flags
                .ok_or_else(|| missing("provider flags"))?,
        })
    }

    /// Store only the mutable provider words used by the stage and amount paths.
    pub(in crate::node_stage) fn write_provider(
        &mut self,
        row: usize,
        field: Field,
        value: u32,
    ) -> Result<(), OwnerStageError> {
        let rva = match field {
            Field::ProcessedAmount => 0x118ed,
            Field::Ratio => 0x11329,
            Field::Stage => 0x118e7,
            Field::Flags => 0x113a9,
            Field::Amount => 0x11220,
            Field::Parent | Field::Count | Field::EffectIndex => {
                return Err(OwnerStageError::Missing {
                    rva: 0x11220,
                    field: "writable provider word",
                });
            }
        };
        let provider =
            self.provider_rows_mut(rva)?
                .get_mut(row)
                .ok_or(OwnerStageError::ProviderAddress {
                    rva,
                    ordinal: row as u32,
                })?;
        match field {
            Field::Amount => provider.current_amount_bits = value,
            Field::ProcessedAmount => provider.processed_amount_bits = value,
            Field::Ratio => provider.current_type1_value_bits = value,
            Field::Stage => provider.current_stage = value,
            Field::Flags => {
                *provider
                    .current_flags
                    .as_mut()
                    .ok_or(OwnerStageError::Missing {
                        rva,
                        field: "provider flags",
                    })? = value
            }
            Field::Parent | Field::Count | Field::EffectIndex => unreachable!(),
        }
        Ok(())
    }

    fn load_projection(
        &self,
        rva: u32,
    ) -> Result<&MissionControlOwnerProfileLoadProjection, OwnerStageError> {
        let profile = self
            .table
            .owner_profile
            .as_ref()
            .ok_or(OwnerStageError::Missing {
                rva,
                field: "owner profile",
            })?;
        profile
            .load_projection
            .as_ref()
            .map_err(|reason| OwnerStageError::ProfileLoad {
                rva,
                reason: reason.clone(),
            })
    }

    fn load_projection_mut(
        &mut self,
        rva: u32,
    ) -> Result<&mut MissionControlOwnerProfileLoadProjection, OwnerStageError> {
        let profile = self
            .table
            .owner_profile
            .as_mut()
            .ok_or(OwnerStageError::Missing {
                rva,
                field: "owner profile",
            })?;
        profile
            .load_projection
            .as_mut()
            .map_err(|reason| OwnerStageError::ProfileLoad {
                rva,
                reason: reason.clone(),
            })
    }

    /// Profile word 26 is stored on the owner's mutable profile copy.
    pub(in crate::node_stage) fn profile_word26(&self) -> Result<u32, OwnerStageError> {
        self.table
            .owner_profile
            .as_ref()
            .map(|p| p.current_words[26])
            .ok_or(OwnerStageError::Missing {
                rva: 0x11920,
                field: "owner profile word 26",
            })
    }

    /// Control.dll 0x11920 reads the owner aggregates and profile word 26.
    pub(in crate::node_stage) fn load_total(
        &self,
        field: VisibilityTotal,
    ) -> Result<u32, OwnerStageError> {
        use VisibilityTotal::*;
        if field == ProfileWord26 {
            return self.profile_word26();
        }
        let load = self.load_projection(0x11920)?;
        Ok(match field {
            Aggregate530 => load.aggregate_530_bits,
            Aggregate534 => load.aggregate_534_bits,
            Aggregate538 => load.aggregate_538_bits,
            ProfileWord26 => unreachable!(),
        })
    }

    pub(in crate::node_stage) fn set_load_total(
        &mut self,
        field: VisibilityTotal,
        bits: u32,
    ) -> Result<(), OwnerStageError> {
        use VisibilityTotal::*;
        if field == ProfileWord26 {
            self.table
                .owner_profile
                .as_mut()
                .ok_or(OwnerStageError::Missing {
                    rva: 0x11920,
                    field: "owner profile word 26",
                })?
                .current_words[26] = bits;
        } else {
            let load = self.load_projection_mut(0x11920)?;
            match field {
                Aggregate530 => load.aggregate_530_bits = bits,
                Aggregate534 => load.aggregate_534_bits = bits,
                Aggregate538 => load.aggregate_538_bits = bits,
                ProfileWord26 => unreachable!(),
            }
        }
        Ok(())
    }

    /// Control provider +0x20, in the same physical row order as the provider table.
    pub(in crate::node_stage) fn row_20(&self, ordinal: u32) -> Result<u32, OwnerStageError> {
        let row = self.resolve_provider(ordinal)?;
        self.load_projection(0x11920)?
            .row_20_bits
            .get(row)
            .copied()
            .ok_or(OwnerStageError::ProviderAddress {
                rva: 0x11920,
                ordinal,
            })
    }

    /// The mobility at provider descriptor +0x08 comes from the NDP source row.
    pub(in crate::node_stage) fn mobility(&self, ordinal: u32) -> Result<u32, OwnerStageError> {
        let row = self.resolve_provider(ordinal)?;
        Ok(self.provider_rows(0x11920)?[row]
            .source_row
            .mobility_per_volume
            .to_bits())
    }
}
