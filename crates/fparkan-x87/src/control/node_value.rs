//! Control.dll 0xdc40, the node provider's value query.

use crate::X87Stack;

/// The live words addressed by the provider query.
pub trait NodeValueSource {
    type Error;

    /// Provider row +0x14.
    fn value(&mut self, ordinal: u32) -> Result<u32, Self::Error>;
    /// Low byte of the descriptor referenced by provider row +0x00.
    fn descriptor_flags(&mut self, ordinal: u32) -> Result<u8, Self::Error>;
    /// Descriptor +0x04.
    fn descriptor_maximum(&mut self, ordinal: u32) -> Result<u32, Self::Error>;
    /// Control owner +0x660.
    fn damage_multiplier(&mut self) -> Result<u32, Self::Error>;
    /// Control owner +0x548.
    fn scale_product(&mut self) -> Result<u32, Self::Error>;
}

/// Query a node value through the owner +4 interface.
///
/// Selector 1 writes the current value, selector 2 tests the descriptor flags
/// without writing the output, and selector 3 writes the scaled maximum.
/// Other selectors return false without accessing the source.
///
/// # Errors
/// Propagates an inaccessible provider row or owner field.
pub fn node_value_dc40<S: NodeValueSource>(
    source: &mut S,
    ordinal: u32,
    selector: u32,
    output: &mut u32,
    stack: &mut X87Stack,
) -> Result<bool, S::Error> {
    match selector {
        1 => {
            *output = source.value(ordinal)?;
            Ok(true)
        }
        2 => Ok(source.descriptor_flags(ordinal)? & 0x70 != 0),
        3 => {
            stack.fld_m32(source.descriptor_maximum(ordinal)?);
            stack.fmul_m32(source.damage_multiplier()?);
            stack.fmul_m32(source.scale_product()?);
            *output = stack.fstp_m32();
            Ok(true)
        }
        _ => Ok(false),
    }
}

#[cfg(test)]
mod tests;
