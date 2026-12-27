//! Raw mode changes on Control's physical factory-1 turret.

use crate::ControlResourceAccessError;
use fparkan_x87::control::manual_phase::TurretAimReset;

pub mod children;

#[cfg(test)]
pub(in crate::control) mod phase;

/// Turret words shared by the mode setter, phase setter, and timeline.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TurretModeFields {
    /// Native +0x34.
    pub flags: u32,
    /// Raw phase words at +0x9c through +0xa4.
    pub raw: [u32; 3],
    /// Cached phase words at +0xb8 through +0xc0.
    pub cache: [u32; 3],
    /// Native +0xe4.
    pub cache_elapsed_ms: u32,
    /// Axis scale written by +0x28990 and returned by +0x294b0.
    pub sample_offset: u32,
    /// Native +0xec and +0xf0.
    pub aim: TurretAimReset,
}

impl TurretModeFields {
    /// Known defaults from Control.dll RVA 0x27050 and its base constructor.
    pub(super) const fn new() -> Self {
        Self {
            flags: 0,
            raw: [0x3f00_0000; 3],
            cache: [0x3f00_0000; 3],
            cache_elapsed_ms: 0,
            sample_offset: 0,
            aim: TurretAimReset { ec: 3, f0: 0 },
        }
    }

    /// Control.dll RVA 0x28c10. Return the raw EAX of the physical setter.
    pub(super) fn set_mode_raw(
        &mut self,
        mode: &mut Option<u32>,
        request: u32,
    ) -> Result<u32, ControlResourceAccessError> {
        let current = mode.ok_or(ControlResourceAccessError::UnsupportedField {
            factory_tag: 1,
            field: "device mode +0x50 (Control+0x28c10)",
        })?;
        if current == request {
            return Ok(request);
        }
        *mode = Some(request);
        let flags = self.flags | 0x10000;
        self.aim.ec = 3;
        self.aim.f0 = 0;
        self.flags = flags;
        Ok(flags)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turret_mode_refreshes_only_after_a_change() {
        let mut fields = TurretModeFields {
            flags: 0x8122_8004,
            sample_offset: 0x3e80_0000,
            aim: TurretAimReset { ec: 5, f0: 9 },
            ..TurretModeFields::new()
        };
        let before = fields;
        let mut mode = Some(0x200);
        assert_eq!(fields.set_mode_raw(&mut mode, 0x200), Ok(0x200));
        assert_eq!(fields, before);
        assert_eq!(fields.set_mode_raw(&mut mode, 0xdead_beef), Ok(0x8123_8004));
        assert_eq!(mode, Some(0xdead_beef));
        assert_eq!(
            fields,
            TurretModeFields {
                flags: 0x8123_8004,
                aim: TurretAimReset { ec: 3, f0: 0 },
                ..before
            }
        );
        assert_eq!(fields.set_mode_raw(&mut mode, 0xdead_beef), Ok(0xdead_beef));
    }
}

#[cfg(test)]
mod native_tests;
