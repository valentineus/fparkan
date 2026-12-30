//! Physical Control.dll tag-4 camera state.

use crate::ControlResourceAccessError;
use fparkan_x87::control::{
    camera::receiver::{set_camera_word_21f30, CameraInterface, CameraReceiver, CameraWrapper},
    camera_motion::CameraMotion,
};

/// State owned by one physical tag-4 device. The timeline owns its ready byte
/// and the common device owns mode +0x50 and coefficients +0x54.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CameraModeFields {
    /// Device +0x34.
    pub flags: u32,
    /// Device +0x94..+0x9c.
    pub phase: [u32; 3],
    /// Device +0xa0..+0xd4.
    pub motion: CameraMotion,
    /// Device +0x38 and its separately queried interface at +0xd8.
    pub wrapper: Option<CameraWrapper>,
    pub interface: Option<CameraInterface>,
}

impl Default for CameraModeFields {
    fn default() -> Self {
        let receiver = CameraReceiver::default();
        Self {
            flags: 0,
            phase: receiver.phase,
            motion: receiver.motion,
            wrapper: receiver.wrapper,
            interface: receiver.interface,
        }
    }
}

impl CameraModeFields {
    /// Control.dll RVA 0x23a00 delegates plain mode words to 0x21f30.
    /// A registered wrapper needs its live receiver for flag commands.
    pub(super) fn set_mode_raw(
        &mut self,
        mode: &mut Option<u32>,
        request: u32,
    ) -> Result<u32, ControlResourceAccessError> {
        if request & 0xf000 != 0 {
            if self.wrapper.is_none() {
                return Ok(0);
            }
            return Err(ControlResourceAccessError::UnsupportedField {
                factory_tag: 4,
                field: "registered camera flag command (Control+0x23a00)",
            });
        }
        let mode = mode
            .as_mut()
            .ok_or(ControlResourceAccessError::UnsupportedField {
                factory_tag: 4,
                field: "camera mode +0x50 (Control+0x21f30)",
            })?;
        Ok(set_camera_word_21f30(mode, &mut self.flags, request))
    }
}

#[cfg(test)]
mod tests;
