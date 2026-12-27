//! Borrow the physical turret words used by Control +0x59a0 and +0x28990.

use super::super::DeviceModeFields;
use crate::{control::timeline::OwnerTimeline, EffectiveControlDevice};
use fparkan_assets::PreparedComponentControl;
use fparkan_msh::MshError;
use fparkan_x87::control::pose::transition::PhaseDevice;

/// Borrow the selected physical +0x5c8 receiver after the caller checks +0x38.
/// The divisor belongs to the authored row referenced by the first track.
pub(in crate::control) fn phase_device_5c8<'a>(
    device: &'a mut EffectiveControlDevice,
    timeline: &OwnerTimeline,
    controls: &[Option<PreparedComponentControl>],
) -> Result<PhaseDevice<'a>, MshError> {
    let missing =
        |field| MshError::InvalidGeometry(format!("Control.dll RVA 0x28990: missing {field}"));
    if device.factory_tag != 1 {
        return Err(missing("physical turret at +0x5c8"));
    }
    let binding = device
        .timeline_tracks
        .first()
        .ok_or_else(|| missing("first device track at +0x1c"))?
        .binding;
    let divisor = timeline
        .source(binding)
        .and_then(|source| source.resolve(controls))
        .ok_or_else(|| missing("authored track binding at +0x28"))?
        .raw_parameters[3];
    let flags = device.descriptor.fixed_words[2];
    let Some(DeviceModeFields::Turret(fields)) = device.device_mode_fields.as_mut() else {
        return Err(missing("physical turret fields"));
    };
    Ok(PhaseDevice {
        flags,
        divisor,
        rate: &mut fields.sample_offset,
        phase: &mut fields.raw[0],
    })
}
