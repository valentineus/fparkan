//! Control.dll's selector-0x600 mode dispatch for the supported device factories.

use super::weapon::{pair_mode::PairModeFields, WeaponModeFields};
use crate::ControlResourceAccessError;
use fparkan_x87::X87Stack;

pub mod camera;
pub(super) mod loaded;
pub mod target;
pub mod turret;
pub use camera::CameraModeFields;
pub use loaded::{set_loaded_camera_phase, set_loaded_device_mode};
pub use turret::TurretModeFields;

/// Mutable mode fields owned by one physical Control device.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DeviceModeFields {
    Camera(CameraModeFields),
    Turret(TurretModeFields),
    Weapon(WeaponModeFields),
    Pair(PairModeFields),
}

impl DeviceModeFields {
    /// Initial mode fields from the factory's construction and record read.
    pub fn for_factory(factory_tag: u32) -> Option<Self> {
        match factory_tag {
            1 => Some(Self::Turret(TurretModeFields::new())),
            4 => Some(Self::Camera(CameraModeFields::default())),
            2 | 30 => Some(Self::Weapon(WeaponModeFields {
                flags: 0,
                activation_state: 2,
                prime_value_bits: 0,
                step_word: 0,
            })),
            24 => Some(Self::Pair(PairModeFields {
                flags: 0,
                activation_state: 3,
                step_word: 0,
            })),
            _ => None,
        }
    }

    /// Control.dll RVA 0x2ed30 through 0x2c2b0, selector 0x600.
    ///
    /// The physical factory determines the virtual setter. The raw EAX from
    /// that setter survives in the upper 24 bits and AL is set to one.
    ///
    /// # Errors
    /// Returns an error without writing when the factory and state disagree
    /// or a field read by the selected branch is unavailable.
    pub fn set_mode_600(
        &mut self,
        factory_tag: u32,
        key: u32,
        coefficients: Option<&[u32; 16]>,
        mode: &mut Option<u32>,
        request: u32,
        stack: &mut X87Stack,
    ) -> Result<u32, ControlResourceAccessError> {
        let eax = match (factory_tag, self) {
            (1, Self::Turret(fields)) => fields.set_mode_raw(mode, request)?,
            (4, Self::Camera(fields)) => fields.set_mode_raw(mode, request)?,
            (2, Self::Weapon(fields)) => {
                fields.set_mode_raw_on_stack(key, coefficients, mode, request, stack)?
            }
            (24, Self::Pair(fields)) => fields.set_mode_raw(mode, request)?,
            (1 | 2 | 4 | 24, _) => {
                return Err(ControlResourceAccessError::UnsupportedField {
                    factory_tag,
                    field: "device mode state",
                });
            }
            _ => return Err(ControlResourceAccessError::UnsupportedFactoryTag { factory_tag }),
        };
        Ok((eax & !0xff) | 1)
    }
}

#[cfg(test)]
mod native_tests;
