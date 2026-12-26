//! Control.dll device tracks and the owner's binding table.

mod bindings;
pub mod mesh;
pub mod owner_mesh;
pub use bindings::{ControlBindingSource, ControlPointLink, DeviceTimelineError, OwnerTimeline};

use crate::{
    apply_factory2_pair_update, factory2_pair_from_record, EffectiveControlDevice,
    Factory2PairOutcome, Factory2StringPair, MissionControlDeviceTableUnavailableReason,
};
use fparkan_assets::PreparedControlTypedRecord;
use fparkan_x87::control::{
    pose::activation_devices::tag9::pair::{set_tag9_effect_pair_25600, Tag9PairError},
    timeline::{TimelineClock, TimelineScheduleState, TimelineTrack},
};
use fparkan_x87::X87Stack;

/// Control.dll RVA 0x218b0. Stored on the physical device across INTO updates.
pub(crate) const DEVICE_SCHEDULE_218B0: TimelineScheduleState = TimelineScheduleState {
    clock: TimelineClock {
        start_ms: 0,
        end_ms: 0,
        inverse_ms: 0x3f80_0000,
    },
    ready: 1,
};

/// Control.dll RVA 0x21d50, also used for rows added at 0x9103.
pub(crate) fn new_track(binding: u32) -> TimelineTrack {
    TimelineTrack {
        binding,
        current: 0xbf80_0000,
        previous: 0xbf80_0000,
        target: 0xbf80_0000,
        wrap: 0,
    }
}

/// Device creation precedes +0x21990. An INTO can also be read while
/// projecting an asset table without constructing a physical Control owner.
pub(crate) enum RecordTarget<'a> {
    New,
    Override(Option<&'a mut dyn owner_mesh::startup::Tag9Receiver>),
}

pub(crate) struct RecordReader<'a, F> {
    /// Number of bindings already owned before loading this component.
    pub(crate) base: u32,
    pub(crate) stack: &'a mut X87Stack,
    pub(crate) resolve_pair: F,
}

impl<F: FnMut(&Factory2StringPair) -> Factory2PairOutcome> RecordReader<'_, F> {
    /// Control.dll RVA 0x21d50. Return the byte offset of the next record.
    /// A new device already owns its first descriptor. INTO changes the
    /// descriptor while keeping the original key, text and existing tracks.
    pub(crate) fn read_21d50(
        &mut self,
        device: &mut EffectiveControlDevice,
        descriptor: &PreparedControlTypedRecord,
        target: RecordTarget<'_>,
    ) -> Result<usize, MissionControlDeviceTableUnavailableReason> {
        let update_key = matches!(target, RecordTarget::New);
        let previous = if update_key {
            device.key = descriptor.fixed_words[1];
            Some(Factory2StringPair::empty())
        } else {
            let pair = if matches!(device.factory_tag, 2 | 30) {
                factory2_pair_from_record(&device.descriptor)
            } else {
                None
            };
            device.descriptor.clone_from(descriptor);
            pair
        };
        if descriptor.fixed_words[6] != u32::MAX {
            device.native_word_50_bits = Some(descriptor.fixed_words[6]);
        }
        device.coefficient_bits = Some(descriptor.fixed_words[11..27].try_into().unwrap());
        apply_factory2_pair_update(device, previous, descriptor, &mut self.resolve_pair);
        if device.factory_tag == 9 {
            let provenance = &device.descriptor_provenance;
            let unavailable = |rva| MissionControlDeviceTableUnavailableReason::Tag9Attachment {
                unit_component_index: provenance.unit_component_index,
                typed_record_index: provenance.typed_record_index,
                rva,
            };
            let attachment = device
                .class9_effect_attachment
                .as_deref_mut()
                .ok_or_else(|| unavailable(0x25600))?;
            let mut pair = [0; 64];
            for (destination, word) in pair
                .chunks_exact_mut(4)
                .zip(&descriptor.fixed_words[27..43])
            {
                destination.copy_from_slice(&word.to_le_bytes());
            }
            // At 0x21dae the physical +0x24 setter calls +0x04 immediately
            // on change. Only a bound owner can resolve its current manager.
            // The cached manager can still contain a previous allocation.
            set_tag9_effect_pair_25600(
                &mut attachment.effects,
                &mut attachment.flags,
                &pair[..32],
                &pair[32..],
                |effects| match target {
                    RecordTarget::New | RecordTarget::Override(None) => Ok(()),
                    RecordTarget::Override(Some(owner)) => owner.refresh_tag9(effects),
                },
            )
            .map_err(|error| {
                unavailable(match error {
                    Tag9PairError::Input { rva, .. } | Tag9PairError::Refresh(rva) => rva,
                })
            })?;
        }

        // 0x2d890 passes zero for both the row base and the key switch.
        // Native growth keeps one spare row. Only the active prefix is read.
        let base = if update_key { self.base } else { 0 };
        if !descriptor.values.is_empty() {
            device
                .timeline_tracks
                .reserve_exact(descriptor.values.len() + 1);
            device.timeline_tracks.extend(
                descriptor
                    .values
                    .iter()
                    .map(|word| new_track(base.wrapping_add(*word))),
            );
        }
        let mut next = 0xb4 + 4 * descriptor.values.len();
        if !descriptor.string_bytes.is_empty() {
            next += descriptor.string_bytes.len() + 1;
            if update_key {
                let mut bytes = Vec::with_capacity(descriptor.string_bytes.len() + 1);
                bytes.extend_from_slice(&descriptor.string_bytes);
                bytes.push(0);
                device.record_text = Some(bytes.into_boxed_slice());
            }
        }
        Ok(next)
    }
}

#[cfg(test)]
pub(crate) fn isolated_reader(
    stack: &mut X87Stack,
) -> RecordReader<'_, impl FnMut(&Factory2StringPair) -> Factory2PairOutcome> {
    RecordReader {
        base: 0,
        stack,
        resolve_pair: |_: &Factory2StringPair| panic!("unexpected weapon resource lookup"),
    }
}

#[cfg(test)]
mod tests;
