//! Behavior's primary and embedded interface queries.

use crate::ngi32::driver::Heap;

/// Behavior.dll RVA 0x5700. Query the embedded interface at owner + 0x0c.
pub fn query_local_5700(interface: u32, iid: u32, out: &mut u32) -> u32 {
    let owner = interface.wrapping_sub(0xc);
    let value = match iid {
        0 | 0x10 => owner,
        7 | 0x26 => {
            if owner == 0 {
                0
            } else {
                owner.wrapping_add(if iid == 7 { 4 } else { 8 })
            }
        }
        _ => {
            *out = 0;
            return 0;
        }
    };
    *out = value;
    1
}

/// Behavior.dll RVA 0x56d0. Forward to the outer owner when present, otherwise
/// query the embedded interface. A foreign slot remains the caller's dispatch.
///
/// # Errors
/// Propagates errors from the selected external query.
pub fn query_owner_56d0<E>(
    heap: &mut Heap,
    owner: u32,
    iid: u32,
    out: &mut u32,
    delegate: impl FnOnce(&mut Heap, u32, u32, u32, &mut u32) -> Result<u32, E>,
) -> Result<u32, E> {
    let outer = heap.word(owner.wrapping_add(0x58), 0x56d0);
    if outer != 0 {
        let table = heap.word(outer, 0x56dc);
        let method = heap.word(table, 0x56e1);
        return delegate(heap, outer, method, iid, out);
    }
    let embedded = owner.wrapping_add(0xc);
    let table = heap.word(embedded, 0x56eb);
    let method = heap.word(table, 0x56f2);
    if method == 0x1000_5700 {
        Ok(query_local_5700(embedded, iid, out))
    } else {
        delegate(heap, embedded, method, iid, out)
    }
}

#[cfg(test)]
mod tests;
