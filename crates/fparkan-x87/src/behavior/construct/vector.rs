//! Behavior's embedded vector construction helpers.

use super::copy::{read, write};
use crate::{behavior::log::LogError, ngi32::driver::Heap, X87Stack};

/// A virtual vector method outside the known reset leaf. The callee may
/// change memory or x87 state, or fail before returning.
pub trait VectorDispatch {
    fn call(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        receiver: u32,
        method: u32,
        eax: u32,
        site: u32,
    ) -> Result<u32, LogError>;
}

/// Behavior.dll +0x20230 clears the count at +4 and leaves EAX unchanged.
pub fn reset_count_20230(heap: &mut Heap, receiver: u32, eax: u32) -> u32 {
    write(heap, receiver.wrapping_add(4), 0, 0x20230);
    eax
}

fn dispatch(
    heap: &mut Heap,
    stack: &mut X87Stack,
    receiver: u32,
    method: u32,
    eax: u32,
    image: u32,
    site: u32,
    host: &mut impl VectorDispatch,
) -> Result<u32, LogError> {
    if method == image.wrapping_add(0x20230) {
        Ok(reset_count_20230(heap, receiver, eax))
    } else {
        host.call(heap, stack, receiver, method, eax, site)
    }
}

/// Behavior.dll +0xe5b0 dispatches slot +4 of two embedded vectors.
/// The second table is loaded after the first call returns.
pub fn reset_pair_e5b0(
    heap: &mut Heap,
    stack: &mut X87Stack,
    receiver: u32,
    image: u32,
    host: &mut impl VectorDispatch,
) -> Result<u32, LogError> {
    let first = receiver.wrapping_add(4);
    let mut eax = read(heap, first, 0xe5b3);
    let method = read(heap, eax.wrapping_add(4), 0xe5b9);
    eax = dispatch(heap, stack, first, method, eax, image, 0xe5b9, host)?;
    let second = receiver.wrapping_add(0x18);
    let edx = read(heap, second, 0xe5bc);
    let method = read(heap, edx.wrapping_add(4), 0xe5c3);
    dispatch(heap, stack, second, method, eax, image, 0xe5c3, host)
}

#[cfg(test)]
mod tests;

pub mod storage;
