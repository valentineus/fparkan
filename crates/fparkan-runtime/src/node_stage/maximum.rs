//! The Control.dll 0xdc40 provider interface on a resolved live row.

use crate::MissionControlNodeProviderRow;
use fparkan_x87::control::node_value::NodeValueSource;

/// A row and the two owner words read by selector 3. The row remains borrowed
/// from the provider table. The scale and multiplier belong to the same owner.
pub(crate) struct ProviderValue<'a> {
    pub row: &'a MissionControlNodeProviderRow,
    pub ordinal: u32,
    pub multiplier: Option<&'a u32>,
    pub product: Option<&'a u32>,
}

impl ProviderValue<'_> {
    fn check_ordinal(&self, ordinal: u32) -> Result<(), &'static str> {
        if ordinal == self.ordinal {
            Ok(())
        } else {
            Err("provider row identity")
        }
    }
}

impl NodeValueSource for ProviderValue<'_> {
    type Error = &'static str;

    fn value(&mut self, ordinal: u32) -> Result<u32, Self::Error> {
        self.check_ordinal(ordinal)?;
        Ok(self.row.current_type1_value_bits)
    }

    fn descriptor_flags(&mut self, ordinal: u32) -> Result<u8, Self::Error> {
        self.check_ordinal(ordinal)?;
        Ok(self.row.source_row.raw_flags as u8)
    }

    fn descriptor_maximum(&mut self, ordinal: u32) -> Result<u32, Self::Error> {
        self.check_ordinal(ordinal)?;
        Ok(self.row.source_row.max_volume.to_bits())
    }

    fn damage_multiplier(&mut self) -> Result<u32, Self::Error> {
        self.multiplier.copied().ok_or("owner damage multiplier")
    }

    fn scale_product(&mut self) -> Result<u32, Self::Error> {
        self.product.copied().ok_or("owner scale product")
    }
}
