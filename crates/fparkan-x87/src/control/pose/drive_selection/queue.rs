//! Control.dll's physical-state queue construction.

use super::routes::{solve_drive_route_19d0, DriveRouteError, DriveRouteGraph};
use crate::control::pose::activation::{
    resize_activation_history_05b40, ActivationAllocator, ActivationError, ActivationHistory,
};
use crate::X87Stack;

const SENTINEL: u32 = 0x4974_2400;
const C0: u16 = 0x0100;

/// The first inaccessible operation, or a cycle in an invalid predecessor chain.
#[derive(Debug, PartialEq, Eq)]
pub enum DriveQueueError<E> {
    Activation(ActivationError<E>),
    Route(DriveRouteError),
    Queue { rva: u32, index: u32, capacity: u32 },
    Predecessor { rva: u32, index: u32 },
    CyclicPredecessors { index: u32 },
}

fn append<K: Copy, A: ActivationAllocator>(
    history: &mut ActivationHistory<K>,
    value: u32,
    rva: u32,
    allocator: &mut A,
) -> Result<(), DriveQueueError<A::Error>> {
    let index = history.length;
    resize_activation_history_05b40(history, index.wrapping_add(1), allocator)
        .map_err(DriveQueueError::Activation)?;
    let slot = history
        .backing
        .as_mut()
        .and_then(|backing| backing.get_mut(index as usize))
        .ok_or(DriveQueueError::Queue {
            rva,
            index,
            capacity: history.capacity,
        })?;
    *slot = value;
    Ok(())
}

/// Control.dll RVA 0x4f50. Construct the queue by following the route's
/// predecessors, including the destination. Zero groups append the current
/// state without clearing the queue or touching the graph or x87.
///
/// # Errors
/// Earlier queue, graph, allocator and x87 effects remain visible at a failed
/// access. A cyclic chain in invalid storage cannot terminate natively.
pub fn build_drive_queue_4f50<K: Copy, A: ActivationAllocator>(
    history: &mut ActivationHistory<K>,
    group_count: u32,
    destination: u32,
    clear: u8,
    graph: &mut DriveRouteGraph<'_>,
    stack: &mut X87Stack,
    allocator: &mut A,
) -> Result<(), DriveQueueError<A::Error>> {
    if group_count == 0 {
        return append(history, history.state_index, 0x51aa, allocator);
    }

    if clear != 0 {
        resize_activation_history_05b40(history, 0, allocator)
            .map_err(DriveQueueError::Activation)?;
    }
    let source = if history.length == 0 {
        history.state_index
    } else {
        let index = history.length.wrapping_sub(1);
        history
            .backing
            .as_ref()
            .and_then(|backing| backing.get(index as usize))
            .copied()
            .ok_or(DriveQueueError::Queue {
                rva: 0x4f92,
                index,
                capacity: history.capacity,
            })?
    };
    solve_drive_route_19d0(graph, source, destination, stack).map_err(DriveQueueError::Route)?;
    if stack.fcomp_m32(SENTINEL) & C0 == 0 {
        return Ok(());
    }

    let mut index = source;
    let mut steps = 0;
    loop {
        let next = graph.predecessors.get(index as usize).copied().ok_or(
            DriveQueueError::Predecessor {
                rva: if steps == 0 { 0x4fbc } else { 0x5076 },
                index,
            },
        )?;
        append(
            history,
            next,
            if steps == 0 { 0x5051 } else { 0x5101 },
            allocator,
        )?;
        if next == destination {
            return Ok(());
        }
        steps += 1;
        if steps > graph.predecessors.len() {
            return Err(DriveQueueError::CyclicPredecessors { index: next });
        }
        index = next;
    }
}

#[cfg(test)]
mod tests;
