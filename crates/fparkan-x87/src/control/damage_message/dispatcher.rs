//! Shared owner and external calls for Control.dll +0xe980.

use super::{
    amount::{damage_amount_31_e980, DamageAmountHost},
    damage_multiplier_b4_e980,
    local::{local_damage_message_e980, LocalDamageMessageHost},
    notification::{damage_target_7f_e980, TargetNotificationHost},
    DamageMessageHost,
};
use crate::{
    control::{
        damage_multiplier::{DamageMultiplierHost, DamageMultiplierWord, ProviderAmountWord},
        owner_init::ControlInitImage,
        pose::physical_distribution::PhysicalDistributionHost,
    },
    X87Stack,
};
use std::num::NonZeroU32;

/// Words addressed by the damage selectors and their distribution pass.
pub type DamageMessageImage = [u32; 0x668 / 4];

/// Two disjoint views of the same owner. The boundary matches ControlInitImage.
pub struct DamageOwnerParts<'a> {
    pub head: &'a mut ControlInitImage,
    pub tail: &'a mut [u32],
}

impl DamageOwnerParts<'_> {
    fn word_index(base: NonZeroU32, address: u32) -> Option<usize> {
        let offset = address.wrapping_sub(base.get()) as usize;
        (offset < std::mem::size_of::<DamageMessageImage>()).then_some(offset)
    }

    fn byte_at(head: &ControlInitImage, tail: &[u32], offset: usize) -> u8 {
        let index = offset / 4;
        let word = if index < head.len() {
            head[index]
        } else {
            tail[index - head.len()]
        };
        (word >> ((offset & 3) * 8)) as u8
    }

    fn word_at(head: &ControlInitImage, tail: &[u32], offset: usize) -> u32 {
        u32::from_le_bytes(std::array::from_fn(|i| {
            Self::byte_at(head, tail, offset + i)
        }))
    }

    fn byte(&self, offset: usize) -> u8 {
        Self::byte_at(self.head, self.tail, offset)
    }

    fn set_byte(&mut self, offset: usize, value: u8) {
        let index = offset / 4;
        let word = if index < self.head.len() {
            &mut self.head[index]
        } else {
            &mut self.tail[index - self.head.len()]
        };
        let shift = (offset & 3) * 8;
        *word = (*word & !(0xff << shift)) | (u32::from(value) << shift);
    }
}

/// Memory and virtual calls outside the owner image. Callbacks receive the
/// same owner that the dispatcher and its callees modify.
pub trait DamageMessageServices {
    type Error;

    fn read_byte(&mut self, address: u32) -> Result<u8, Self::Error>;
    fn read_word(&mut self, address: u32) -> Result<u32, Self::Error>;
    fn write_word(&mut self, address: u32, value: u32) -> Result<(), Self::Error>;
    fn notify_multiplier(
        &mut self,
        owner: &mut DamageOwnerParts<'_>,
        receiver: u32,
        selector: u32,
        value: &mut u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
    fn notify_target(
        &mut self,
        owner: &mut DamageOwnerParts<'_>,
        receiver: u32,
        edx: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
    fn maximum(
        &mut self,
        owner: &mut DamageOwnerParts<'_>,
        ordinal: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<u32, Self::Error>;
    fn apply_delta(
        &mut self,
        owner: &mut DamageOwnerParts<'_>,
        ordinal: u32,
        delta: u32,
        accumulate: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<(), Self::Error>;
    fn cascade(
        &mut self,
        owner: &mut DamageOwnerParts<'_>,
        ordinal: u32,
        effects: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<(), Self::Error>;
}

struct OwnerAccess<'a, S> {
    owner: DamageOwnerParts<'a>,
    base: NonZeroU32,
    input: u32,
    services: &'a mut S,
}

impl<S: DamageMessageServices> OwnerAccess<'_, S> {
    fn byte(&mut self, address: u32) -> Result<u8, S::Error> {
        match DamageOwnerParts::word_index(self.base, address) {
            Some(offset) => Ok(self.owner.byte(offset)),
            None => self.services.read_byte(address),
        }
    }

    fn word(&mut self, address: u32) -> Result<u32, S::Error> {
        match DamageOwnerParts::word_index(self.base, address) {
            Some(offset) if offset + 4 <= std::mem::size_of::<DamageMessageImage>() => Ok(
                DamageOwnerParts::word_at(self.owner.head, self.owner.tail, offset),
            ),
            _ => self.services.read_word(address),
        }
    }

    fn store(&mut self, address: u32, value: u32) -> Result<(), S::Error> {
        match DamageOwnerParts::word_index(self.base, address) {
            Some(offset) if offset + 4 <= std::mem::size_of::<DamageMessageImage>() => {
                for (i, byte) in value.to_le_bytes().into_iter().enumerate() {
                    self.owner.set_byte(offset + i, byte);
                }
                Ok(())
            }
            _ => self.services.write_word(address, value),
        }
    }
}

impl<S: DamageMessageServices> DamageMultiplierHost for OwnerAccess<'_, S> {
    type Error = S::Error;

    fn provider_count(&mut self) -> Result<u32, S::Error> {
        Ok(self.owner.head[0x560 / 4])
    }

    fn read_owner(&mut self, field: DamageMultiplierWord) -> Result<u32, S::Error> {
        let offset = match field {
            DamageMultiplierWord::Multiplier => 0x660,
            DamageMultiplierWord::Amount => 0x590,
            DamageMultiplierWord::Maximum => 0x58c,
            DamageMultiplierWord::Threshold => 0x594,
        };
        self.word(self.base.get().wrapping_add(offset))
    }

    fn write_owner(&mut self, field: DamageMultiplierWord, value: u32) -> Result<(), S::Error> {
        let offset = match field {
            DamageMultiplierWord::Multiplier => 0x660,
            DamageMultiplierWord::Amount => 0x590,
            DamageMultiplierWord::Maximum => 0x58c,
            DamageMultiplierWord::Threshold => 0x594,
        };
        self.store(self.base.get().wrapping_add(offset), value)
    }

    fn read_provider(&mut self, index: u32, field: ProviderAmountWord) -> Result<u32, S::Error> {
        let offset = match field {
            ProviderAmountWord::Amount => 8,
            ProviderAmountWord::Processed => 12,
        };
        let address = self.owner.head[0x55c / 4]
            .wrapping_add(index.wrapping_mul(0x2c))
            .wrapping_add(offset);
        self.word(address)
    }

    fn write_provider(
        &mut self,
        index: u32,
        field: ProviderAmountWord,
        value: u32,
    ) -> Result<(), S::Error> {
        let offset = match field {
            ProviderAmountWord::Amount => 8,
            ProviderAmountWord::Processed => 12,
        };
        let address = self.owner.head[0x55c / 4]
            .wrapping_add(index.wrapping_mul(0x2c))
            .wrapping_add(offset);
        self.store(address, value)
    }
}

impl<S: DamageMessageServices> DamageMessageHost for OwnerAccess<'_, S> {
    fn read_input(&mut self) -> Result<u32, S::Error> {
        self.word(self.input)
    }

    fn notification_receiver(&mut self) -> Result<u32, S::Error> {
        Ok(self.owner.head[0x38 / 4])
    }

    fn notify(
        &mut self,
        receiver: u32,
        selector: u32,
        value: &mut u32,
        stack: &mut X87Stack,
    ) -> Result<(), S::Error> {
        self.services
            .notify_multiplier(&mut self.owner, receiver, selector, value, stack)
    }
}

impl<S: DamageMessageServices> LocalDamageMessageHost for OwnerAccess<'_, S> {
    type Error = S::Error;

    fn read_owner_word(&mut self, offset: u32) -> Result<u32, S::Error> {
        self.word(self.base.get().wrapping_add(offset))
    }

    fn read_input_byte(&mut self) -> Result<u8, S::Error> {
        self.byte(self.input)
    }

    fn read_input_word(&mut self) -> Result<u32, S::Error> {
        self.word(self.input)
    }

    fn write_owner_byte(&mut self, offset: u32, value: u8) -> Result<(), S::Error> {
        self.owner.set_byte(offset as usize, value);
        Ok(())
    }

    fn write_owner_word(&mut self, offset: u32, value: u32) -> Result<(), S::Error> {
        self.store(self.base.get().wrapping_add(offset), value)
    }
}

impl<S: DamageMessageServices> TargetNotificationHost for OwnerAccess<'_, S> {
    type Error = S::Error;

    fn read_target_input(&mut self) -> Result<u32, S::Error> {
        self.word(self.input)
    }

    fn target_receiver(&mut self) -> Result<u32, S::Error> {
        Ok(self.owner.head[0x34 / 4])
    }

    fn write_target_override(&mut self, value: u32) -> Result<(), S::Error> {
        self.owner.head[0x54c / 4] = value;
        Ok(())
    }

    fn notify_target(
        &mut self,
        receiver: u32,
        edx: u32,
        stack: &mut X87Stack,
    ) -> Result<(), S::Error> {
        self.services
            .notify_target(&mut self.owner, receiver, edx, stack)
    }
}

struct AmountAccess<'a, S> {
    tail: &'a mut [u32],
    base: NonZeroU32,
    input: u32,
    services: &'a mut S,
}

impl<S: DamageMessageServices> AmountAccess<'_, S> {
    fn tail_offset(&self, address: u32) -> Option<usize> {
        let offset = DamageOwnerParts::word_index(self.base, address)?;
        offset.checked_sub(std::mem::size_of::<ControlInitImage>())
    }
}

impl<S: DamageMessageServices> PhysicalDistributionHost for AmountAccess<'_, S> {
    type Error = S::Error;

    fn read_byte(&mut self, _: &ControlInitImage, address: u32) -> Result<u8, S::Error> {
        match self.tail_offset(address) {
            Some(offset) => Ok((self.tail[offset / 4] >> ((offset & 3) * 8)) as u8),
            None => self.services.read_byte(address),
        }
    }

    fn read_word(&mut self, head: &ControlInitImage, address: u32) -> Result<u32, S::Error> {
        if let Some(offset) = DamageOwnerParts::word_index(self.base, address) {
            if offset + 4 <= std::mem::size_of::<DamageMessageImage>() {
                return Ok(DamageOwnerParts::word_at(head, self.tail, offset));
            }
        }
        self.services.read_word(address)
    }

    fn maximum(
        &mut self,
        head: &mut ControlInitImage,
        ordinal: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<u32, S::Error> {
        let mut owner = DamageOwnerParts {
            head,
            tail: self.tail,
        };
        self.services.maximum(&mut owner, ordinal, stack, errno)
    }

    fn apply_delta(
        &mut self,
        head: &mut ControlInitImage,
        ordinal: u32,
        delta: u32,
        accumulate: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<(), S::Error> {
        let mut owner = DamageOwnerParts {
            head,
            tail: self.tail,
        };
        self.services
            .apply_delta(&mut owner, ordinal, delta, accumulate, stack, errno)
    }

    fn cascade(
        &mut self,
        head: &mut ControlInitImage,
        ordinal: u32,
        effects: u32,
        stack: &mut X87Stack,
        errno: &mut u32,
    ) -> Result<(), S::Error> {
        let mut owner = DamageOwnerParts {
            head,
            tail: self.tail,
        };
        self.services
            .cascade(&mut owner, ordinal, effects, stack, errno)
    }
}

impl<S: DamageMessageServices> DamageAmountHost for AmountAccess<'_, S> {
    fn read_amount_input(&mut self, head: &ControlInitImage) -> Result<u32, S::Error> {
        PhysicalDistributionHost::read_word(self, head, self.input)
    }
}

/// Control.dll +0xe980. Unknown selectors return zero without reading input.
///
/// # Errors
/// Propagates the first failed memory access or external call after prior effects.
pub fn damage_message_e980<S: DamageMessageServices>(
    owner: &mut DamageMessageImage,
    base: NonZeroU32,
    selector: u32,
    input: u32,
    services: &mut S,
    stack: &mut X87Stack,
    errno: &mut u32,
) -> Result<u32, S::Error> {
    let (head, tail) = owner.split_at_mut(std::mem::size_of::<ControlInitImage>() / 4);
    let head: &mut ControlInitImage = head.try_into().unwrap();
    if selector == 0x31 {
        let mut access = AmountAccess {
            tail,
            base,
            input,
            services,
        };
        return damage_amount_31_e980(head, base, &mut access, stack, errno);
    }
    let mut access = OwnerAccess {
        owner: DamageOwnerParts { head, tail },
        base,
        input,
        services,
    };
    match selector {
        0x7f => damage_target_7f_e980(&mut access, stack),
        0xb4 => damage_multiplier_b4_e980(&mut access, stack),
        _ => local_damage_message_e980(selector, &mut access),
    }
}
