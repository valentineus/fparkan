//! Control.dll 0x10f82 calls the owner's 0xdc40 selector 3.

use super::super::{OwnerStage, OwnerStageError, OwnerStageServices};
use crate::node_stage::maximum::ProviderValue;
use fparkan_x87::{control::node_value::node_value_dc40, X87Stack};

pub(super) fn node_maximum<S: OwnerStageServices>(
    stage: &mut OwnerStage<'_, S>,
    ordinal: u32,
    stack: &mut X87Stack,
) -> Result<u32, OwnerStageError> {
    let binding = stage.owner.bind_provider(ordinal)?;
    let row = stage.owner.borrowed_provider(binding)?;
    let mut source = ProviderValue {
        row,
        ordinal,
        multiplier: Some(&stage.damage.damage_multiplier),
        product: stage.owner.scale_product,
    };
    let mut output = 0;
    node_value_dc40(&mut source, ordinal, 3, &mut output, stack)
        .map_err(|field| OwnerStageError::Missing { rva: 0xdc40, field })?;
    Ok(output)
}
