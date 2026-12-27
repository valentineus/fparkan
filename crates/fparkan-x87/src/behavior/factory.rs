//! Behavior's allocation and initialization entry point.

use super::log::{log_stream_45590, log_text_45100, LogError, LogHost};
use crate::{ngi32::driver::Heap, X87Stack};

/// The allocator, full constructor, and virtual initializer called by +0x2f40.
/// The constructor owns its effects and may return a different pointer or fail.
pub trait BehaviourFactoryHost: LogHost {
    fn allocate_4c6da(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        bytes: u32,
        site: u32,
    ) -> Result<u32, LogError>;

    fn construct_3600(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        allocation: u32,
        owner: u32,
        site: u32,
    ) -> Result<u32, LogError>;

    fn initialize_64(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        object: u32,
        method: u32,
        args: [u32; 3],
        site: u32,
    ) -> Result<u32, LogError>;
}

/// Behavior.dll RVA 0x2f40. Return the embedded interface after the virtual
/// initializer, or log the allocation/constructor failure and return zero.
pub fn create_behaviour_2f40(
    heap: &mut Heap,
    stack: &mut X87Stack,
    first: u32,
    second: u32,
    owner: u32,
    image: u32,
    host: &mut impl BehaviourFactoryHost,
) -> Result<u32, LogError> {
    let allocation = host.allocate_4c6da(heap, stack, 0xc3c, 0x2f46)?;
    let object = if allocation == 0 {
        0
    } else {
        host.construct_3600(heap, stack, allocation, owner, 0x2f59)?
    };
    if object == 0 {
        let logger = log_stream_45590(heap, stack, image.wrapping_add(0x67010), 0, image, host)?;
        log_text_45100(
            heap,
            stack,
            logger,
            image.wrapping_add(0x5d380),
            image,
            host,
        )?;
        return Ok(0);
    }
    let table = heap.word(object, 0x2f8a);
    let method = heap.word(table.wrapping_add(0x64), 0x2f91);
    host.initialize_64(heap, stack, object, method, [1, first, second], 0x2f91)?;
    Ok(object.wrapping_add(0xc))
}

#[cfg(test)]
mod tests;
