//! System's building notification from the World3D unregister path.

use crate::ngi32::driver::Heap;
use crate::X87Stack;

mod profile;

/// Calls made by ArealMap.dll 0x1fa20. Errors represent an exception unwinding
/// through the original profiling frame.
pub trait SystemUpdateHost {
    type Error;

    fn timestamp(&mut self, heap: &mut Heap, site: u32) -> u64;
    fn log_stream(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        logger: u32,
        level: u32,
        site: u32,
    ) -> Result<u32, Self::Error>;
    fn log_text(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        stream: u32,
        text: u32,
        site: u32,
    ) -> Result<u32, Self::Error>;
    fn query(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        object: u32,
        method: u32,
        id: u32,
        out: u32,
        site: u32,
    ) -> Result<u32, Self::Error>;
    fn identity(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        object: u32,
        method: u32,
        site: u32,
    ) -> Result<u32, Self::Error>;
    fn update(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        object: u32,
        method: u32,
        argument: u32,
        site: u32,
    ) -> Result<u32, Self::Error>;
}

/// ArealMap.dll RVA 0x1fa20, primary System interface slot +0x10.
/// World3D.dll RVA 0x5fc2 passes the System and the removed object by value.
/// query_out addresses the existing word at the original frame's [ESP+0xc].
pub fn update_system_object_1fa20<H: SystemUpdateHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    _system: u32,
    building: u32,
    query_out: u32,
    image: u32,
    host: &mut H,
) -> Result<u32, H::Error> {
    let slot = image.wrapping_add(0x42fcc);
    profile::enter(heap, slot, host);
    let result = (|| {
        if building == 0 {
            let logger = image.wrapping_add(0x43420);
            let stream = host.log_stream(heap, stack, logger, 0, 0x1fa8d)?;
            host.log_text(heap, stack, stream, image.wrapping_add(0x3ee2c), 0x1fa94)?;
            return Ok(());
        }

        let table = heap.word(building, 0x1faaf);
        let method = heap.word(table, 0x1fabb);
        if host.query(heap, stack, building, method, 0x10, query_out, 0x1fabb)? != 0 {
            let object = heap.word(query_out, 0x1fac1);
            let table = heap.word(object, 0x1fac6);
            let method = heap.word(table.wrapping_add(0x30), 0x1fac8);
            host.identity(heap, stack, object, method, 0x1fac8)?;
            let object = heap.word(query_out, 0x1facd);
            let table = heap.word(object, 0x1fad2);
            let method = heap.word(table.wrapping_add(0x2c), 0x1fad4);
            host.update(heap, stack, object, method, u32::MAX, 0x1fad4)?;
        }
        Ok(())
    })();

    match result {
        Ok(()) => Ok(profile::leave(heap, slot, building == 0, host)),
        Err(error) => {
            // The SEH unwind funclet at 0x37f14 calls 0x02020.
            profile::unwind(heap, slot, host);
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests;
