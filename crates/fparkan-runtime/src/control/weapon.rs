//! The weapon factory's mode setter and prime fields.

use crate::{ControlResourceAccessError, EffectiveControlDevice};

pub mod pair_mode;
pub mod reader;
pub use reader::finish_weapon_record_read;

#[cfg(test)]
mod reader_native_tests;

/// The fields written by Control.dll's weapon mode setter.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WeaponModeFields {
    /// Device flags at +0x34.
    pub flags: u32,
    /// Activation state at +0x11c.
    pub activation_state: u32,
    /// Stored floating-point result at +0x170.
    pub prime_value_bits: u32,
    /// Step word at +0x17c.
    pub step_word: u32,
}

impl WeaponModeFields {
    /// Control.dll RVA 0x2a100. Apply a raw mode request to a factory-2 device.
    pub fn set_mode(
        &mut self,
        device: &mut EffectiveControlDevice,
        request: u32,
    ) -> Result<(), ControlResourceAccessError> {
        self.set_mode_with(device, request, |key, selector, coefficients, _| {
            let (value, _) =
                fparkan_x87::control::resource_value(key, selector, coefficients, 0, |_, _, _| {
                    unreachable!("selector 9 does not query another resource")
                });
            value
        })
    }

    fn set_mode_with(
        &mut self,
        device: &mut EffectiveControlDevice,
        request: u32,
        read_prime: impl FnOnce(u32, u32, &[u32; 16], &Self) -> fparkan_x87::Real,
    ) -> Result<(), ControlResourceAccessError> {
        if device.factory_tag != 2 {
            return Err(ControlResourceAccessError::UnsupportedFactoryTag {
                factory_tag: device.factory_tag,
            });
        }

        if request == 0x1000 {
            let coefficients = device.coefficient_bits.as_ref().ok_or(
                ControlResourceAccessError::UnsupportedField {
                    factory_tag: device.factory_tag,
                    field: "coefficient table",
                },
            )?;
            self.activation_state = 2;
            self.step_word = 0;
            let value = read_prime(device.key, 9, coefficients, self);
            self.prime_value_bits = fparkan_x87::fst32(value).to_bits();
            return Ok(());
        }

        let mode =
            device
                .native_word_50_bits
                .ok_or(ControlResourceAccessError::UnsupportedField {
                    factory_tag: device.factory_tag,
                    field: "weapon mode +0x50",
                })?;
        if mode != request {
            device.native_word_50_bits = Some(request);
            self.activation_state = 3;
            self.step_word = 0;
            self.flags |= 0x0001_0000;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn fields() -> WeaponModeFields {
        WeaponModeFields {
            flags: 0x8120_0084,
            activation_state: 0x1234_5678,
            prime_value_bits: 0x3f12_3456,
            step_word: 0x8765_4321,
        }
    }

    fn weapon(descriptor: u32, mode: Option<u32>, prime: u32) -> EffectiveControlDevice {
        let mut device =
            crate::tests::synthetic_effective_control_device(2, descriptor, 0, None, None);
        device.native_word_50_bits = mode;
        device.coefficient_bits.as_mut().unwrap()[9] = prime;
        device
    }

    #[test]
    fn unchanged_mode_leaves_every_field_untouched() {
        let mut device = weapon(2, Some(0x100), 0);
        let before_device = device.clone();
        let mut state = fields();
        let before = state;
        assert_eq!(
            state.set_mode_with(&mut device, 0x100, |_, _, _, _| panic!("unexpected getter")),
            Ok(())
        );
        assert_eq!(device, before_device);
        assert_eq!(state, before);
    }

    #[test]
    fn raw_mode_changes_preserve_other_bits_and_prime_value() {
        let mut device = weapon(2, Some(0), 0);
        let mut state = fields();
        let mut expected_device = device.clone();
        let mut expected = state;
        for request in [0x100, 0, 0xffff_ffff] {
            expected_device.native_word_50_bits = Some(request);
            expected.activation_state = 3;
            expected.step_word = 0;
            expected.flags |= 0x0001_0000;
            assert_eq!(
                state.set_mode_with(&mut device, request, |_, _, _, _| panic!(
                    "unexpected getter"
                )),
                Ok(())
            );
            assert_eq!(device, expected_device);
            assert_eq!(state, expected);
        }
    }

    #[test]
    fn prime_reads_selector_nine_once_after_the_state_writes() {
        let calls = Cell::new(0);
        let mut device = weapon(2, Some(0x100), 0.25_f32.to_bits());
        let before_device = device.clone();
        let expected_key = device.key;
        let mut state = fields();
        let before = state;
        assert_eq!(
            state.set_mode_with(&mut device, 0x1000, |key, selector, coefficients, seen| {
                calls.set(calls.get() + 1);
                assert_eq!((key, selector), (expected_key, 9));
                assert_eq!(seen.activation_state, 2);
                assert_eq!(seen.step_word, 0);
                assert_eq!(seen.flags, before.flags);
                assert_eq!(seen.prime_value_bits, before.prime_value_bits);
                let (value, _) = fparkan_x87::control::resource_value(
                    key,
                    selector,
                    coefficients,
                    0,
                    |_, _, _| panic!("unexpected nested getter"),
                );
                value
            }),
            Ok(())
        );
        assert_eq!(calls.get(), 1);
        assert_eq!(device, before_device);
        assert_eq!(
            state,
            WeaponModeFields {
                flags: before.flags,
                activation_state: 2,
                prime_value_bits: 0.25_f32.to_bits(),
                step_word: 0,
            }
        );
    }

    #[test]
    fn prime_does_not_read_or_change_mode_or_filter_float_bits() {
        for mode in [Some(0), Some(0x100), Some(0x1000), None] {
            for (bits, expected) in [
                (0x3e80_0000, 0x3e80_0000),
                (0xbf00_0000, 0xbf00_0000),
                (0x8000_0000, 0x8000_0000),
                (0x0000_0000, 0x0000_0000),
                (0x0000_0001, 0x0000_0001),
                (0x7f80_0000, 0x7f80_0000),
                (0x7fc0_1234, 0x7fc0_1234),
                (0x7f80_1234, 0x7fc0_1234),
            ] {
                let mut device = weapon(9, mode, bits);
                let before_device = device.clone();
                let mut state = fields();
                let before = state;
                assert_eq!(state.set_mode(&mut device, 0x1000), Ok(()));
                assert_eq!(device, before_device);
                assert_eq!(state.flags, before.flags);
                assert_eq!(state.activation_state, 2);
                assert_eq!(state.step_word, 0);
                assert_eq!(state.prime_value_bits, expected);
            }
        }
    }

    #[test]
    fn missing_read_fields_and_wrong_factory_do_not_write() {
        let mut device = weapon(2, None, 0);
        let mut state = fields();
        let before = state;
        let before_device = device.clone();
        assert_eq!(
            state.set_mode(&mut device, 0),
            Err(ControlResourceAccessError::UnsupportedField {
                factory_tag: 2,
                field: "weapon mode +0x50",
            })
        );
        assert_eq!(device, before_device);
        assert_eq!(state, before);

        device.coefficient_bits = None;
        let before_device = device.clone();
        assert_eq!(
            state.set_mode(&mut device, 0x1000),
            Err(ControlResourceAccessError::UnsupportedField {
                factory_tag: 2,
                field: "coefficient table",
            })
        );
        assert_eq!(device, before_device);
        assert_eq!(state, before);

        device.factory_tag = 19;
        let before_device = device.clone();
        for request in [0, 0x1000] {
            assert_eq!(
                state.set_mode(&mut device, request),
                Err(ControlResourceAccessError::UnsupportedFactoryTag { factory_tag: 19 })
            );
            assert_eq!(device, before_device);
            assert_eq!(state, before);
        }
    }

    #[test]
    fn rows_are_independent_and_factory_survives_descriptor_changes() {
        let mut devices = [
            weapon(19, Some(0), 0.25_f32.to_bits()),
            weapon(2, Some(0x100), (-0.0_f32).to_bits()),
        ];
        let state_word = |devices: &[EffectiveControlDevice], index| {
            crate::control::device_state(index, |index, selector| {
                assert_eq!(selector, 0x600);
                crate::control::read_device_state(devices, index)
            })
        };
        let mut first_fields = fields();
        let mut second_fields = fields();
        let second_before = devices[1].clone();
        let second_fields_before = second_fields;
        assert_eq!(first_fields.set_mode(&mut devices[0], 0x200), Ok(()));
        assert_eq!(state_word(&devices, 0), 0x200);
        assert_eq!(state_word(&devices, 1), 0x100);
        assert_eq!(devices[1], second_before);
        assert_eq!(second_fields, second_fields_before);
        let first_before = devices[0].clone();
        let first_fields_before = first_fields;
        devices[1].descriptor.tag = 24;
        assert_eq!(second_fields.set_mode(&mut devices[1], 0x1000), Ok(()));
        assert_eq!(second_fields.prime_value_bits, 0x8000_0000);
        assert_eq!(state_word(&devices, 1), 0x100);
        assert_eq!(devices[0], first_before);
        assert_eq!(first_fields, first_fields_before);
    }
}
