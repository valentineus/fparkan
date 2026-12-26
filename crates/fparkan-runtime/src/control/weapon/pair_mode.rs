//! Mode changes for the factory-24 paired device.

use crate::{ControlResourceAccessError, EffectiveControlDevice};

/// Mutable fields of a paired device outside its common +0x50 word.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PairModeFields {
    /// Device flags at +0x34.
    pub flags: u32,
    /// Mode state at +0x9c.
    pub activation_state: u32,
    /// Step word at +0xa0.
    pub step_word: u32,
}

impl PairModeFields {
    /// Control.dll RVA 0x21090. Apply the raw request to a factory-24 device.
    ///
    /// # Errors
    /// Returns an error without changing state if the device lacks the required
    /// factory identity or its native +0x50 word.
    pub fn set_mode(
        &mut self,
        device: &mut EffectiveControlDevice,
        request: u32,
    ) -> Result<(), ControlResourceAccessError> {
        self.set_mode_with_eax(device, request).map(|_| ())
    }

    // EAX is retained for the native boundary comparison. The caller of the
    // virtual setter does not use it as a result.
    fn set_mode_with_eax(
        &mut self,
        device: &mut EffectiveControlDevice,
        request: u32,
    ) -> Result<u32, ControlResourceAccessError> {
        if device.factory_tag != 24 {
            return Err(ControlResourceAccessError::UnsupportedFactoryTag {
                factory_tag: device.factory_tag,
            });
        }
        let mode = device.native_word_50_bits.as_mut().ok_or(
            ControlResourceAccessError::UnsupportedField {
                factory_tag: device.factory_tag,
                field: "pair mode +0x50",
            },
        )?;
        if *mode == request {
            return Ok(request);
        }
        *mode = request;
        let flags = self.flags | 0x0001_0000;
        self.activation_state = 3;
        self.step_word = 0;
        self.flags = flags;
        Ok(flags)
    }
}

#[cfg(test)]
mod native_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::synthetic_effective_control_device;

    fn fields() -> PairModeFields {
        PairModeFields {
            flags: 0x8020_0084,
            activation_state: 0x1234_5678,
            step_word: 0x8765_4321,
        }
    }

    #[test]
    fn pair_mode_changes_only_the_selected_physical_device() {
        let mut devices = [12, 8, 19, 15].map(|key| {
            let mut device = synthetic_effective_control_device(24, 19, 0, None, None);
            device.key = key;
            device.native_word_50_bits = Some(1);
            device
        });
        let mut fields_by_row = [fields(); 4];
        let mut expected_devices = devices.clone();
        let mut expected_fields = fields_by_row;
        for (index, request) in [(1, 1), (1, 2), (3, 0x21), (1, 0x1000), (0, 0)] {
            if expected_devices[index].native_word_50_bits != Some(request) {
                expected_devices[index].native_word_50_bits = Some(request);
                expected_fields[index].flags |= 0x0001_0000;
                expected_fields[index].activation_state = 3;
                expected_fields[index].step_word = 0;
            }
            fields_by_row[index]
                .set_mode(&mut devices[index], request)
                .unwrap();
            assert_eq!(devices, expected_devices);
            assert_eq!(fields_by_row, expected_fields);
        }
    }

    #[test]
    fn missing_mode_or_wrong_factory_preserves_state() {
        let mut device = synthetic_effective_control_device(24, 2, 0, None, None);
        device.native_word_50_bits = None;
        let mut state = fields();
        let before = (device.clone(), state);
        assert_eq!(
            state.set_mode(&mut device, 0),
            Err(ControlResourceAccessError::UnsupportedField {
                factory_tag: 24,
                field: "pair mode +0x50",
            })
        );
        assert_eq!((device.clone(), state), before);
        device.factory_tag = 2;
        device.native_word_50_bits = Some(1);
        let before = (device.clone(), state);
        assert_eq!(
            state.set_mode(&mut device, 2),
            Err(ControlResourceAccessError::UnsupportedFactoryTag { factory_tag: 2 })
        );
        assert_eq!((device, state), before);
    }
}
