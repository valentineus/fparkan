//! Control.dll 0x11b50 and 0x11c60. The row allocation is owned here.

/// The native append publishes the new count before copying the source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueueError {
    UnbackedPrefix { rva: u32, count: u32 },
    UnbackedDestination { rva: u32, index: u32 },
    AllocationSize { rva: u32, capacity: u32 },
    InvalidCount { rva: u32, count: u32, capacity: u32 },
}

impl std::fmt::Display for QueueError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            Self::UnbackedPrefix { rva, count } => {
                write!(
                    f,
                    "Control.dll RVA {rva:#x}: missing initialized prefix of {count} rows"
                )
            }
            Self::UnbackedDestination { rva, index } => {
                write!(
                    f,
                    "Control.dll RVA {rva:#x}: missing destination row {index}"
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

/// `complete_prefix` also includes initialized inactive slots from a previous
/// allocation. Remaining slots contain only the bytes written by the native
/// constructor. Their other bytes stay unobservable through the row API.
#[derive(Debug)]
pub struct DetachedQueue<const N: usize> {
    marker: u32,
    rows: Vec<[u8; N]>,
    count: u32,
    capacity: u32,
    complete_prefix: usize,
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
            complete_prefix: 0,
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
            complete_prefix: rows.len(),
            rows,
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
        if count > self.rows.len() || count > self.complete_prefix {
            return Err(QueueError::InvalidCount {
                rva: Self::RVA,
                count: self.count,
                capacity: self.capacity,
            });
        }
        Ok(self.rows[..count].iter())
    }

    pub fn active_row_mut(&mut self, index: u32) -> Option<&mut [u8; N]> {
        let index = index as usize;
        if index >= self.count as usize || index >= self.complete_prefix {
            return None;
        }
        self.rows.get_mut(index)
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
                let prefix = [0_u32, 0, 0xffff_fffe, 0, 0xffff_fffe, 0xffff_ffff];
                for (dst, word) in row[..0x18].chunks_exact_mut(4).zip(prefix) {
                    dst.copy_from_slice(&word.to_le_bytes());
                }
                row[0x1c..0x44].fill(0);
                row[0x44..0x48].fill(0xff);
            }
        }
    }
}

fn allocate<const N: usize>(capacity: u32) -> Option<Vec<[u8; N]>> {
    let mut rows = Vec::new();
    rows.try_reserve_exact(capacity as usize).ok()?;
    // Rust owns initialized bytes. The unwritten native bytes are tracked by
    // complete_prefix and Layout::writes and are never exposed as a full row.
    rows.resize(capacity as usize, [0; N]);
    Some(rows)
}

// Control.dll 0x11b50 / 0x11c60. Both functions use the same growth sequence.
fn append<const N: usize>(
    queue: &mut DetachedQueue<N>,
    source: &[u8; N],
    layout: Layout,
    allocate: impl FnOnce(u32) -> Option<Vec<[u8; N]>>,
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
                layout.initialize(row);
            }
            let count = index as usize;
            if count > queue.rows.len() || count > queue.complete_prefix {
                return Err(QueueError::UnbackedPrefix {
                    rva: layout.rva(),
                    count: index,
                });
            }
            rows[..count].copy_from_slice(&queue.rows[..count]);
            drop(std::mem::take(&mut queue.rows));
            queue.capacity = capacity;
            queue.rows = rows;
            queue.complete_prefix = count;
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
    *row = *source;
    queue.complete_prefix = queue.complete_prefix.max(index as usize + 1);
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
