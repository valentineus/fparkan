//! The runtime node visibility table maintained by AniMesh.

use std::collections::TryReserveError;

/// Active node ordinals and the storage retained by AniMesh RVA 0x93c0.
#[derive(Debug, Default)]
pub struct VisibleNodeTable {
    storage: Vec<usize>,
    length: usize,
    initialized: usize,
}

impl VisibleNodeTable {
    /// The active prefix, in global node order.
    #[must_use]
    pub fn active(&self) -> &[usize] {
        &self.storage[..self.length]
    }

    /// The modeled number of allocated pointer cells, including the spare cell.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.storage.len()
    }

    /// A latched traversal count can still refer to cells past the active prefix.
    pub(crate) fn stored_ordinal(&self, index: usize) -> Option<usize> {
        self.storage[..self.initialized].get(index).copied()
    }

    #[cfg(test)]
    pub(crate) fn from_recorded_storage(storage: Vec<usize>, length: usize) -> Self {
        assert!(length <= storage.len());
        Self {
            initialized: storage.len(),
            storage,
            length,
        }
    }

    fn grow(&mut self, capacity: usize) -> Result<(), TryReserveError> {
        let mut storage = Vec::new();
        storage.try_reserve_exact(capacity)?;
        storage.resize(capacity, 0);
        storage[..self.length].copy_from_slice(self.active());
        self.storage = storage;
        self.initialized = self.length;
        Ok(())
    }

    /// AniMesh.dll RVA 0x93c0. Each input is the node byte at offset 0x111.
    /// A zero byte includes the node. Storage is retained when it is large enough.
    ///
    /// # Errors
    /// Returns an allocation error with the last successfully inserted prefix retained.
    pub fn rebuild_visible_nodes_93c0(
        &mut self,
        hidden: impl IntoIterator<Item = u8>,
    ) -> Result<(), TryReserveError> {
        if self.capacity() == 0 {
            self.grow(1)?;
        }
        self.length = 0;
        for (ordinal, hidden) in hidden.into_iter().enumerate() {
            if hidden != 0 {
                continue;
            }
            let next_length = self.length + 1;
            let required = next_length + 1;
            if required > self.capacity() {
                self.grow(required)?;
            }
            self.storage[self.length] = ordinal;
            self.length = next_length;
            self.initialized = self.initialized.max(next_length);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
