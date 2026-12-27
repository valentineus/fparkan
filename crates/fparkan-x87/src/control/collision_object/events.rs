//! Control.dll collision event 0x15 and its handler attachment.

use super::lifetime::{
    detach_collision_handler_1fea0, load, store, CollisionLifetimeFault, CollisionLifetimeServices,
};
use crate::ngi32::driver::Heap;

/// Calls made by the native handler traversal. All addresses refer to the
/// same heap as the collision object and can be changed by a callback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollisionEventCall {
    /// The receiver is passed on the stack to its slot +0x0c.
    Next {
        receiver: u32,
        table: u32,
        target: u32,
        site: u32,
    },
    /// The receiver is in ECX, the identifier is in EDX, and output is on the stack.
    Query {
        receiver: u32,
        table: u32,
        target: u32,
        iid: u32,
        output: u32,
        site: u32,
    },
    /// Slot +0x14 receives the receiver, address of owner +0x20, and owner +0x64.
    Attach {
        receiver: u32,
        table: u32,
        target: u32,
        kind: u32,
        holder: u32,
        site: u32,
    },
}

pub trait CollisionEventServices: CollisionLifetimeServices {
    /// Invoke the indicated virtual call, returning its EAX.
    fn event_call(
        &mut self,
        heap: &mut Heap,
        call: CollisionEventCall,
    ) -> Result<u32, CollisionLifetimeFault>;
}

// Control.dll +0x1fe40. The next and query calls may change the owner and
// the output cell. The successful query's output is reread after the loop.
pub fn attach_collision_handler_1fe40<S: CollisionEventServices>(
    heap: &mut Heap,
    this: u32,
    services: &mut S,
) -> Result<u32, CollisionLifetimeFault> {
    let first = load(heap, this.wrapping_add(0x0c), 0x1fe45)?;
    let table = load(heap, first, 0x1fe49)?;
    let target = load(heap, table.wrapping_add(0x0c), 0x1fe4b)?;
    let mut current = services.event_call(
        heap,
        CollisionEventCall::Next {
            receiver: first,
            table,
            target,
            site: 0x1fe4b,
        },
    )?;
    let output = this.wrapping_add(0x1c);
    let mut result = current;
    while current != 0 {
        let table = load(heap, current, 0x1fe57)?;
        let target = load(heap, table, 0x1fe61)?;
        result = services.event_call(
            heap,
            CollisionEventCall::Query {
                receiver: current,
                table,
                target,
                iid: 0x203,
                output,
                site: 0x1fe61,
            },
        )?;
        if result != 0 {
            break;
        }
        let table = load(heap, current, 0x1fe67)?;
        let target = load(heap, table.wrapping_add(0x0c), 0x1fe6a)?;
        current = services.event_call(
            heap,
            CollisionEventCall::Next {
                receiver: current,
                table,
                target,
                site: 0x1fe6a,
            },
        )?;
        result = current;
    }
    if current == 0 {
        store(heap, output, 0, 0x1fe7c)?;
    }
    let handler = load(heap, output, 0x1fe82)?;
    if handler != 0 {
        let holder = load(heap, this.wrapping_add(0x64), 0x1fe88)?;
        let table = load(heap, handler, 0x1fe8b)?;
        let target = load(heap, table.wrapping_add(0x14), 0x1fe93)?;
        result = services.event_call(
            heap,
            CollisionEventCall::Attach {
                receiver: handler,
                table,
                target,
                kind: this.wrapping_add(0x20),
                holder,
                site: 0x1fe93,
            },
        )?;
    }
    Ok(result)
}

/// The selector 0x15 branch of Control.dll +0x1f530. The payload is a pointer
/// to the native kind word. Other selectors use different branches.
pub fn collision_event_15_1f530<S: CollisionEventServices>(
    heap: &mut Heap,
    this: u32,
    payload: u32,
    services: &mut S,
) -> Result<u32, CollisionLifetimeFault> {
    let kind = load(heap, payload, 0x1f56b)?;
    match kind {
        6 => {
            detach_collision_handler_1fea0(heap, this, services)?;
            attach_collision_handler_1fe40(heap, this, services)
        }
        7 => detach_collision_handler_1fea0(heap, this, services),
        _ => Ok(kind.wrapping_sub(7)),
    }
}

#[cfg(test)]
mod tests;
