//! Control.dll 0x11dd0, resize of the detached motion queue.

use super::{allocate, DetachedQueue, Layout, QueueError, Row};

const RVA: u32 = 0x11dd0;

/// Set the requested row count. A failed allocation still publishes the count.
pub fn resize_11dd0(queue: &mut DetachedQueue<0x88>, requested: u32) -> Result<(), QueueError> {
    resize(queue, requested, allocate)
}

fn resize(
    queue: &mut DetachedQueue<0x88>,
    requested: u32,
    allocate: impl FnOnce(u32) -> Option<Vec<Row<0x88>>>,
) -> Result<(), QueueError> {
    let capacity = requested.wrapping_add(1);
    if capacity > queue.capacity {
        if capacity.checked_mul(0x88).is_none() {
            return Err(QueueError::AllocationSize { rva: RVA, capacity });
        }
        if let Some(mut rows) = allocate(capacity) {
            if rows.len() != capacity as usize {
                return Err(QueueError::AllocationSize { rva: RVA, capacity });
            }
            for row in &mut rows {
                Layout::Motion.initialize(&mut row.bytes);
            }
            let old_count = queue.count as usize;
            if old_count > queue.rows.len() || old_count > rows.len() {
                return Err(QueueError::UnbackedPrefix {
                    rva: RVA,
                    count: queue.count,
                });
            }
            // The native copy includes every byte of each old active row.
            // A partially initialized old row remains partially initialized.
            rows[..old_count].copy_from_slice(&queue.rows[..old_count]);
            drop(std::mem::take(&mut queue.rows));
            queue.rows = rows;
            queue.capacity = capacity;
        }
    }
    queue.count = requested;
    Ok(())
}

#[cfg(test)]
#[path = "resize/tests.rs"]
mod tests;
