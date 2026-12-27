//! Control owner +0x550, the word used by damage depletion scheduling.

/// Control.dll +0x70c7 writes this word during construction.
pub const INITIAL_SELECTOR: u32 = 0x0000_ffff;
/// Control.dll +0x3354 and +0x11098 write this word on depletion.
pub const DEPLETION_SELECTOR: u32 = 0x0000_fffe;

/// The same owner storage is used by the getter, setter and damage operations.
pub trait DamageSelectorOwner {
    fn damage_selector_word(&self) -> u32;
    fn damage_selector_word_mut(&mut self) -> &mut u32;
}

/// Control.dll RVA 0x87f0. The caller supplies the interface at owner +4,
/// so its +0x54c word is the complete owner's +0x550 selector.
pub fn read_damage_selector_87f0<T: DamageSelectorOwner>(owner: &T) -> u32 {
    owner.damage_selector_word()
}

/// Control.dll RVA 0x8800. The native call requires a readable owner pointer.
pub fn read_damage_selector_8800<T: DamageSelectorOwner>(owner: &T) -> u32 {
    owner.damage_selector_word()
}

/// Control.dll RVA 0x8810. The returned reference identifies the input owner.
/// The native call requires a writable owner pointer.
pub fn write_damage_selector_8810<T: DamageSelectorOwner>(owner: &mut T, value: u32) -> &mut T {
    *owner.damage_selector_word_mut() = value;
    owner
}

#[cfg(test)]
mod tests;
