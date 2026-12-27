//! Control.dll physical-step queue of 0x20-byte records.

/// One native queue record. The eight words retain their original bit patterns.
pub type PhysicalRow = [u32; 8];

/// The native count and capacity can diverge after a failed allocation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhysicalRows {
    pub marker: u32,
    count: u32,
    capacity: u32,
    rows: Vec<Option<PhysicalRow>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhysicalRowsError {
    InvalidSlots { count: u32, capacity: u32 },
    UnbackedPrefix { count: u32 },
    UnbackedDestination { index: u32 },
    InvalidAllocation { bytes: u32 },
}

impl std::fmt::Display for PhysicalRowsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Control.dll RVA 0xd460: {self:?}")
    }
}

impl std::error::Error for PhysicalRowsError {}

impl PhysicalRows {
    pub const fn new(marker: u32) -> Self {
        Self {
            marker,
            count: 0,
            capacity: 0,
            rows: Vec::new(),
        }
    }

    /// Import a backed allocation, including its inactive slots.
    pub fn from_slots(
        marker: u32,
        count: u32,
        rows: Vec<PhysicalRow>,
    ) -> Result<Self, PhysicalRowsError> {
        let capacity = u32::try_from(rows.len()).map_err(|_| PhysicalRowsError::InvalidSlots {
            count,
            capacity: u32::MAX,
        })?;
        if count > capacity {
            return Err(PhysicalRowsError::InvalidSlots { count, capacity });
        }
        Ok(Self {
            marker,
            count,
            capacity,
            rows: rows.into_iter().map(Some).collect(),
        })
    }

    pub const fn count(&self) -> u32 {
        self.count
    }

    pub const fn capacity(&self) -> u32 {
        self.capacity
    }

    /// Access an initialized slot, including an inactive one.
    pub fn slot(&self, index: u32) -> Option<&PhysicalRow> {
        self.rows.get(index as usize)?.as_ref()
    }

    pub fn slot_mut(&mut self, index: u32) -> Option<&mut PhysicalRow> {
        self.rows.get_mut(index as usize)?.as_mut()
    }
}

/// Control.dll RVA 0xd460. Grow by exactly `requested + 1` slots when
/// required. A null allocation leaves the pointer and capacity unchanged while
/// still publishing the requested count.
pub fn resize_physical_rows_d460(
    queue: &mut PhysicalRows,
    requested: u32,
) -> Result<(), PhysicalRowsError> {
    resize(queue, requested, |bytes| {
        let length = (bytes / 32) as usize;
        let mut rows = Vec::new();
        rows.try_reserve_exact(length).ok()?;
        rows.resize(length, None);
        Some(rows)
    })
}

fn resize(
    queue: &mut PhysicalRows,
    requested: u32,
    allocate: impl FnOnce(u32) -> Option<Vec<Option<PhysicalRow>>>,
) -> Result<(), PhysicalRowsError> {
    let capacity = requested.wrapping_add(1);
    if capacity > queue.capacity {
        let bytes = capacity.wrapping_shl(5);
        if let Some(mut rows) = allocate(bytes) {
            if rows.len() != (bytes / 32) as usize {
                return Err(PhysicalRowsError::InvalidAllocation { bytes });
            }
            // The native signed test skips initialization for negative requests.
            if requested as i32 >= 0 {
                let Some(initialized) = rows.get_mut(..capacity as usize) else {
                    return Err(PhysicalRowsError::UnbackedDestination { index: bytes / 32 });
                };
                initialized.fill(Some([0; 8]));
            }
            // SHL ECX,5 discards the high five bits before the word copy.
            let copied = (queue.count & 0x07ff_ffff) as usize;
            let Some(source) = queue.rows.get(..copied) else {
                return Err(PhysicalRowsError::UnbackedPrefix { count: queue.count });
            };
            let Some(destination) = rows.get_mut(..copied) else {
                return Err(PhysicalRowsError::UnbackedDestination {
                    index: (bytes / 32),
                });
            };
            destination.copy_from_slice(source);
            queue.rows = rows;
            queue.capacity = capacity;
        }
    }
    queue.count = requested;
    Ok(())
}

#[cfg(test)]
mod tests;
