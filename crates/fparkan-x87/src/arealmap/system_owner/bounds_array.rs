//! The System bounds arrays use the four-byte allocation routine.

/// System and Player use the same ArealMap.dll RVA 0x42d0.
pub use crate::arealmap::player::grow_player_words_42d0 as resize_system_bounds_array_42d0;

#[cfg(test)]
mod tests;
