//! Control.dll 0x11b50 and 0x11c60. The row allocation is owned here.

use super::damage::initialize_damage_record_129f0;

/// The native append publishes the new count before copying the source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueueError {
    UnbackedPrefix { rva: u32, count: u32 },
    UnbackedDestination { rva: u32, index: u32 },
    IncompleteRow { rva: u32, index: u32 },
    AllocationSize { rva: u32, capacity: u32 },
    InvalidCount { rva: u32, count: u32, capacity: u32 },
}

impl std::fmt::Display for QueueError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            Self::UnbackedPrefix { rva, count } => {
                write!(
                    f,
                    "Control.dll RVA {rva:#x}: missing backing storage for {count} rows"
                )
            }
            Self::UnbackedDestination { rva, index } => {
                write!(
                    f,
                    "Control.dll RVA {rva:#x}: missing destination row {index}"
                )
            }
            Self::IncompleteRow { rva, index } => {
                write!(
                    f,
                    "Control.dll RVA {rva:#x}: row {index} is partially initialized"
                )
            }
            Self::AllocationSize { rva, capacity } => {
                write!(
                    f,
                    "Control.dll RVA {rva:#x}: invalid allocation of {capacity} rows"
                )
            }
            Self::InvalidCount {
                rva,
                count,
                capacity,
            } => {
                write!(
                    f,
                    "Control.dll RVA {rva:#x}: invalid row count {count} with capacity {capacity}"
                )
            }
        }
    }
}

impl std::error::Error for QueueError {}

#[derive(Clone, Copy)]
enum Layout {
    Motion,
    Damage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Row<const N: usize> {
    bytes: [u8; N],
    fully_initialized: bool,
}

/// The row count and backing allocation can change independently. A slot
/// created by the native constructor exposes only known bytes until a full
/// record is copied into it. Shrinking leaves initialized spare slots intact.
#[derive(Debug)]
pub struct DetachedQueue<const N: usize> {
    marker: u32,
    rows: Vec<Row<N>>,
    count: u32,
    capacity: u32,
}

impl<const N: usize> DetachedQueue<N> {
    const RVA: u32 = match N {
        0x88 => 0x11b50,
        0x48 => 0x11c60,
        _ => panic!("Control.dll: unsupported detached queue row size"),
    };

    pub fn new(marker: u32) -> Self {
        const {
            let _ = Self::RVA;
        }
        Self {
            marker,
            rows: Vec::new(),
            count: 0,
            capacity: 0,
        }
    }

    /// Import a snapshot whose slots are all fully initialized.
    pub fn from_slots(marker: u32, count: u32, rows: Vec<[u8; N]>) -> Result<Self, QueueError> {
        let capacity = u32::try_from(rows.len()).map_err(|_| QueueError::InvalidCount {
            rva: Self::RVA,
            count,
            capacity: u32::MAX,
        })?;
        if count > capacity {
            return Err(QueueError::InvalidCount {
                rva: Self::RVA,
                count,
                capacity,
            });
        }
        Ok(Self {
            marker,
            rows: rows
                .into_iter()
                .map(|bytes| Row {
                    bytes,
                    fully_initialized: true,
                })
                .collect(),
            count,
            capacity,
        })
    }

    pub fn marker(&self) -> u32 {
        self.marker
    }
    pub fn count(&self) -> u32 {
        self.count
    }
    pub fn capacity(&self) -> u32 {
        self.capacity
    }

    pub fn active_rows(&self) -> Result<impl ExactSizeIterator<Item = &[u8; N]>, QueueError> {
        let count = self.count as usize;
        let Some(rows) = self.rows.get(..count) else {
            return Err(QueueError::InvalidCount {
                rva: Self::RVA,
                count: self.count,
                capacity: self.capacity,
            });
        };
        if let Some(index) = rows.iter().position(|row| !row.fully_initialized) {
            return Err(QueueError::IncompleteRow {
                rva: Self::RVA,
                index: index as u32,
            });
        }
        Ok(rows.iter().map(|row| &row.bytes))
    }

    pub fn active_row_mut(&mut self, index: u32) -> Option<&mut [u8; N]> {
        let index = index as usize;
        if index >= self.count as usize {
            return None;
        }
        self.rows
            .get_mut(index)
            .filter(|row| row.fully_initialized)
            .map(|row| &mut row.bytes)
    }

    /// Borrow one initialized active row without copying the allocation.
    pub fn active_row(&self, index: u32) -> Option<&[u8; N]> {
        if index >= self.count {
            return None;
        }
        self.rows
            .get(index as usize)
            .filter(|row| row.fully_initialized)
            .map(|row| &row.bytes)
    }

    /// Reduce the active prefix while retaining the native spare slots.
    pub fn truncate_active(&mut self, count: u32) -> Result<(), QueueError> {
        if count > self.count || self.count as usize > self.rows.len() {
            return Err(QueueError::InvalidCount {
                rva: Self::RVA,
                count,
                capacity: self.capacity,
            });
        }
        self.count = count;
        Ok(())
    }

    /// Identify the allocation for address-token invalidation after growth.
    pub fn allocation_identity(&self) -> *const () {
        self.rows.as_ptr().cast()
    }
}

impl Layout {
    fn rva(self) -> u32 {
        match self {
            Self::Motion => 0x11b50,
            Self::Damage => 0x11c60,
        }
    }

    /// Whether the constructor writes this byte of a new slot.
    #[cfg(test)]
    fn writes(self, offset: usize) -> bool {
        match self {
            Self::Motion => {
                offset < 0x24 || (0x64..0x69).contains(&offset) || (0x6c..0x88).contains(&offset)
            }
            Self::Damage => offset < 0x18 || (0x1c..0x48).contains(&offset),
        }
    }

    fn initialize<const N: usize>(self, row: &mut [u8; N]) {
        match self {
            Self::Motion => {
                row[..0x24].fill(0);
                row[0x64..0x68].fill(0xff);
                row[0x68] = 1;
                row[0x6c..0x88].fill(0);
            }
            Self::Damage => {
                initialize_damage_record_129f0(
                    row.as_mut_slice()
                        .try_into()
                        .expect("damage row is 0x48 bytes"),
                    0,
                );
            }
        }
    }
}

fn allocate<const N: usize>(capacity: u32) -> Option<Vec<Row<N>>> {
    let mut rows = Vec::new();
    rows.try_reserve_exact(capacity as usize).ok()?;
    rows.resize(
        capacity as usize,
        Row {
            bytes: [0; N],
            fully_initialized: false,
        },
    );
    Some(rows)
}

// Control.dll 0x11b50 / 0x11c60. Both functions use the same growth sequence.
fn append<const N: usize>(
    queue: &mut DetachedQueue<N>,
    source: &[u8; N],
    layout: Layout,
    allocate: impl FnOnce(u32) -> Option<Vec<Row<N>>>,
) -> Result<u32, QueueError> {
    let index = queue.count;
    let next = index.wrapping_add(1);
    let capacity = next.wrapping_add(1);
    if capacity > queue.capacity {
        if capacity.checked_mul(N as u32).is_none() {
            return Err(QueueError::AllocationSize {
                rva: layout.rva(),
                capacity,
            });
        }
        if let Some(mut rows) = allocate(capacity) {
            if rows.len() != capacity as usize {
                return Err(QueueError::AllocationSize {
                    rva: layout.rva(),
                    capacity,
                });
            }
            for row in &mut rows {
                layout.initialize(&mut row.bytes);
            }
            let count = index as usize;
            if count > queue.rows.len() {
                return Err(QueueError::UnbackedPrefix {
                    rva: layout.rva(),
                    count: index,
                });
            }
            rows[..count].copy_from_slice(&queue.rows[..count]);
            drop(std::mem::take(&mut queue.rows));
            queue.capacity = capacity;
            queue.rows = rows;
        }
        // A null malloc result falls through with the old pointer and capacity.
    }
    queue.count = next;
    let Some(row) = queue.rows.get_mut(index as usize) else {
        // The native copy faults here. Keep the already-published count.
        return Err(QueueError::UnbackedDestination {
            rva: layout.rva(),
            index,
        });
    };
    row.bytes = *source;
    row.fully_initialized = true;
    Ok(index)
}

/// Control.dll 0x11b50. Copies one complete 0x88-byte motion record.
pub fn append_11b50(
    queue: &mut DetachedQueue<0x88>,
    source: &[u8; 0x88],
) -> Result<u32, QueueError> {
    append(queue, source, Layout::Motion, allocate)
}

/// Control.dll 0x11c60. Copies one complete 0x48-byte damage record.
pub fn append_11c60(
    queue: &mut DetachedQueue<0x48>,
    source: &[u8; 0x48],
) -> Result<u32, QueueError> {
    append(queue, source, Layout::Damage, allocate)
}

#[cfg(test)]
mod tests;

#[path = "impulse.rs"]
pub mod impulse;
#[path = "resize.rs"]
pub mod resize;
