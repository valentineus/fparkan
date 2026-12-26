//! Apply the queued drive state to the body before its physical step.

use super::body_attachment::{apply_active_words, BodyAttachmentState};
use fparkan_x87::control::pose::activation::{
    consume_activation_0c2fb, ActivationAllocator, ActivationError,
};

/// The queue application at Control.dll +0xc2fb..+0xc37a, with the effect
/// selector read at +0xc37c for the next call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodyDriveActivation {
    /// The original ordinal published at owner +0xfc.
    pub ordinal: u32,
    /// The selected record's word +0x90 for Control.dll +0x2800.
    pub effect_group: u32,
}

impl BodyAttachmentState<'_> {
    /// Apply one queued state to the same body, support and history used at
    /// attachment. An empty queue skips the effects call and physical step.
    ///
    /// # Errors
    /// A failed read or allocation leaves preceding queue writes visible.
    pub fn consume_drive_queue<A: ActivationAllocator>(
        &mut self,
        allocator: &mut A,
    ) -> Result<Option<BodyDriveActivation>, ActivationError<A::Error>> {
        let consumed = consume_activation_0c2fb(self.history, allocator, |selection| {
            self.support.active_record(selection)
        })?;
        if !consumed {
            return Ok(None);
        }
        let words = &self.history.current.words;
        apply_active_words(self.body, words);
        Ok(Some(BodyDriveActivation {
            ordinal: self.history.state_index,
            effect_group: words[0x90 / 4],
        }))
    }
}

#[cfg(test)]
mod tests;
