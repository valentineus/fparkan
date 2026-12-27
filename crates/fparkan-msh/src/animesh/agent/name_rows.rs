//! The load-time array of 0x4c-byte agent names.

/// Native storage, length and capacity at the array's +4, +8 and +0xc.
pub struct AgentNameRows {
    pub storage: Option<Vec<u8>>,
    pub length: u32,
    pub capacity: u32,
}

/// Allocation and deletion of the array's backing storage.
pub trait AgentNameAllocator {
    /// Return the requested bytes with their original contents, or null.
    fn allocate_names(&mut self, size: u32) -> Option<Vec<u8>>;

    /// Release the previous backing after the rows have been copied.
    fn release_names(&mut self, storage: Vec<u8>);
}

/// A native memory access could not be represented by the supplied backing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameRowsError {
    AllocationTooShort { required: u64, actual: usize },
    PreviousStorageTooShort { required: usize, actual: usize },
}

/// AniMesh.dll RVA 0x3ed0. A failed allocation still assigns the length.
pub fn resize_agent_name_rows_3ed0(
    rows: &mut AgentNameRows,
    requested: i32,
    allocator: &mut impl AgentNameAllocator,
) -> Result<(), NameRowsError> {
    let length = requested as u32;
    let capacity = length.wrapping_add(1);
    if rows.capacity < capacity {
        if let Some(mut storage) = allocator.allocate_names(capacity.wrapping_mul(0x4c)) {
            // The loop is signed. The four stores leave the other bytes alone.
            let initialized = if requested >= 0 {
                u64::from(capacity) * 0x4c
            } else {
                0
            };
            let copied = rows.length.wrapping_mul(0x4c) as usize;
            let required = initialized.max(copied as u64);
            if (storage.len() as u64) < required {
                return Err(NameRowsError::AllocationTooShort {
                    required,
                    actual: storage.len(),
                });
            }
            if requested >= 0 {
                for row in storage[..initialized as usize].chunks_exact_mut(0x4c) {
                    row[0] = 0;
                    row[0x20] = 0;
                    row[0x40..0x44].fill(0xff);
                    row[0x48..0x4c].fill(0xff);
                }
            }
            if copied != 0 {
                let previous = rows.storage.as_deref().unwrap_or_default();
                if previous.len() < copied {
                    return Err(NameRowsError::PreviousStorageTooShort {
                        required: copied,
                        actual: previous.len(),
                    });
                }
                storage[..copied].copy_from_slice(&previous[..copied]);
            }
            if let Some(previous) = rows.storage.take() {
                allocator.release_names(previous);
            }
            rows.capacity = capacity;
            rows.storage = Some(storage);
        }
    }
    rows.length = length;
    Ok(())
}

#[cfg(test)]
mod tests;
