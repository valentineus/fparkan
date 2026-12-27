//! Control's aggregated and local interface query dispatch.

use crate::X87Stack;

/// Control.dll RVA 0x77f0. `outer` is the word at owner +0x18.
/// The selected receiver's slot zero receives the original selector and output
/// slot. Its EAX and x87 effects pass through unchanged.
pub fn query_owner_77f0<E>(
    owner: u32,
    outer: u32,
    selector: u32,
    output: &mut u32,
    stack: &mut X87Stack,
    dispatch: impl FnOnce(u32, u32, &mut u32, &mut X87Stack) -> Result<u32, E>,
) -> Result<u32, E> {
    let receiver = if outer != 0 {
        outer
    } else {
        owner.wrapping_add(0x14)
    };
    dispatch(receiver, selector, output, stack)
}

#[cfg(test)]
mod tests;
