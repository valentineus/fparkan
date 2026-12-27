//! Owner storage shared by the Control.dll stage and detached-node paths.

use fparkan_x87::control::damage_selector::{DamageSelectorOwner, INITIAL_SELECTOR};
use fparkan_x87::control::detached::queue::DetachedQueue;

/// The damage and detached-motion fields initialized with the Control owner.
pub struct OwnerDamageState {
    /// Control owner +0x568.
    pub motion: DetachedQueue<0x88>,
    /// Control owner +0x578.
    pub damage: DetachedQueue<0x48>,
    /// Control owner +0x54c.
    pub target_override: u32,
    /// Control owner +0x5e4.
    pub effect_counter: u32,
    /// Control owner +0x550, including its full native DWORD value.
    pub selector: u32,
    /// Control owner +0x59c, initialized by +0x714a.
    pub scheduled_clock: u32,
    /// Control owner +0x660. Control.dll 0x9f90 updates this with the provider amounts.
    pub damage_multiplier: u32,
    /// Additional live owner fields required by Control.dll 0x10f30.
    pub node_amount: Option<OwnerNodeAmountState>,
}

/// The owner words used to schedule depletion. Values are native bit patterns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnerNodeAmountState {
    /// Control owner +0x104.
    pub flags: u32,
    /// Control owner +0x4b8.
    pub clock: u32,
    /// Control owner +0xe4.
    pub clock_offset: u32,
}

impl OwnerDamageState {
    /// Control.dll 0x6bf0, initialized queue headers and damage fields.
    pub fn new() -> Self {
        // Queue marker words identify their native vtables by image-relative address.
        Self {
            motion: DetachedQueue::new(0x3b65c),
            damage: DetachedQueue::new(0x3b658),
            target_override: 0,
            effect_counter: 0,
            selector: INITIAL_SELECTOR,
            scheduled_clock: 0,
            damage_multiplier: 1.0_f32.to_bits(),
            node_amount: None,
        }
    }
}

impl DamageSelectorOwner for OwnerDamageState {
    fn damage_selector_word(&self) -> u32 {
        self.selector
    }

    fn damage_selector_word_mut(&mut self) -> &mut u32 {
        &mut self.selector
    }
}
