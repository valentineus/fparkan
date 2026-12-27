//! Control.dll +0x9f90, rescaling the live provider amounts.

use crate::X87Stack;

/// The owner words touched by the multiplier update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DamageMultiplierWord {
    /// Owner +0x660.
    Multiplier,
    /// Owner +0x590.
    Amount,
    /// Owner +0x58c.
    Maximum,
    /// Owner +0x594.
    Threshold,
}

/// The two words of each 0x2c-byte provider row changed by +0x9f90.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderAmountWord {
    /// Row +0x08.
    Amount,
    /// Row +0x0c.
    Processed,
}

/// The live owner and its provider allocation. Each access addresses the same
/// storage used by the other Control routines.
pub trait DamageMultiplierHost {
    type Error;

    fn provider_count(&mut self) -> Result<u32, Self::Error>;
    fn read_owner(&mut self, word: DamageMultiplierWord) -> Result<u32, Self::Error>;
    fn write_owner(&mut self, word: DamageMultiplierWord, value: u32) -> Result<(), Self::Error>;
    fn read_provider(&mut self, index: u32, word: ProviderAmountWord) -> Result<u32, Self::Error>;
    fn write_provider(
        &mut self,
        index: u32,
        word: ProviderAmountWord,
        value: u32,
    ) -> Result<(), Self::Error>;
}

/// Control.dll RVA 0x9f90. The quotient remains in ST(0) throughout the
/// provider and aggregate writes. FCOM's C3 bit also skips them for unordered
/// operands. The final store uses the original argument held beneath it.
///
/// # Errors
/// Propagates the first inaccessible owner or provider word after prior stores.
pub fn update_damage_multiplier_9f90<H: DamageMultiplierHost>(
    host: &mut H,
    argument: u32,
    stack: &mut X87Stack,
) -> Result<(), H::Error> {
    use DamageMultiplierWord as Owner;
    use ProviderAmountWord as Row;

    stack.fld_m32(argument);
    stack.fld_st(0);
    stack.fdiv_m32(host.read_owner(Owner::Multiplier)?);
    if stack.fcom_m32(0x3f80_0000) & 0x4000 == 0 {
        let mut index = 0_u32;
        if host.provider_count()? != 0 {
            loop {
                for field in [Row::Amount, Row::Processed] {
                    stack.fld_st(0);
                    stack.fmul_m32(host.read_provider(index, field)?);
                    let value = stack.fstp_m32();
                    host.write_provider(index, field, value)?;
                }
                index = index.wrapping_add(1);
                if index >= host.provider_count()? {
                    break;
                }
            }
        }
        for field in [Owner::Amount, Owner::Maximum, Owner::Threshold] {
            if field != Owner::Threshold {
                stack.fld_st(0);
            }
            stack.fmul_m32(host.read_owner(field)?);
            let value = stack.fstp_m32();
            host.write_owner(field, value)?;
        }
    } else {
        stack.fstp_st0();
    }
    let multiplier = stack.fstp_m32();
    host.write_owner(Owner::Multiplier, multiplier)
}

#[cfg(test)]
mod tests;
