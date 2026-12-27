pub mod creation;
pub mod events;
pub mod lifetime;
pub mod query;
pub mod target;

/// The collision object's native flag word at +0x30.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CollisionObjectFlags {
    word: u32,
}

impl CollisionObjectFlags {
    /// Construct the flag field initialized at Control.dll RVA 0x1f2c0.
    pub const fn new() -> Self {
        Self { word: 0 }
    }

    /// Restore an existing flag word.
    pub const fn from_word(word: u32) -> Self {
        Self { word }
    }

    /// Read the complete native flag word.
    pub const fn word(self) -> u32 {
        self.word
    }
}

/// Control.dll RVA 0x1f670. Publish the owner mask to the collision object.
/// The returned word is the last value written to +0x30.
pub fn publish_flags_1f670(object: &mut CollisionObjectFlags, owner_mask: u32) -> u32 {
    object.word = (object.word & !2) | if owner_mask & 0x0002_0000 != 0 { 2 } else { 0 };
    object.word = (object.word & !4) | if owner_mask & 0x0400_0000 != 0 { 4 } else { 0 };
    object.word = (object.word & !8) | if owner_mask & 4 == 0 { 8 } else { 0 };
    object.word
}

#[cfg(test)]
mod interface_tests;
#[cfg(test)]
mod tests;
