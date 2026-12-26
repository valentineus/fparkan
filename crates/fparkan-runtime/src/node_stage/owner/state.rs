//! Owner storage shared by the Control.dll stage and detached-node paths.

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
    /// Control owner +0x660. Control.dll 0x9f90 updates this with the provider amounts.
    pub damage_multiplier: u32,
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
            damage_multiplier: 1.0_f32.to_bits(),
        }
    }
}
