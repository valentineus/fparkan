//! The ArealMap diagnostic stream's opening operation.

use crate::ngi32::driver::Heap;
use crate::X87Stack;

mod insert;
mod number;
mod text;
pub use insert::{write_string_2db60, SystemStringFormatter};
pub use number::write_number_2da30;
pub use text::{
    log_number_2cfe0, log_text_2ced0, logger_enabled_2cea0, stream_enabled_2d430,
    SystemNumberLogHost, SystemTextLogHost,
};

/// External virtual calls and the nested string insertion used by `+0x2d360`.
/// A callback may change the logger, its table, or the stream before returning.
pub trait SystemLogHost {
    type Error;

    fn open(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        logger: u32,
        method: u32,
        site: u32,
    ) -> Result<u32, Self::Error>;

    /// ArealMap.dll RVA 0x2db60. The return value is ignored by the caller.
    fn write_2db60(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        stream: u32,
        text: u32,
        site: u32,
    ) -> Result<u32, Self::Error>;

    fn close(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        logger: u32,
        method: u32,
        stream: u32,
        site: u32,
    ) -> Result<u32, Self::Error>;
}

fn read_dword(heap: &Heap, address: u32, site: u32) -> u32 {
    u32::from_le_bytes(std::array::from_fn(|i| {
        heap.byte(address.wrapping_add(i as u32), site)
    }))
}

fn write_dword(heap: &mut Heap, address: u32, value: u32, site: u32) {
    if let Err(address) = heap.try_store_u32(address, value) {
        panic!("ArealMap.dll RVA {site:#x}: write to unmapped address {address:#x}");
    }
}

/// ArealMap.dll RVA 0x2d360. Copy the formatting state and open the log
/// destination when enabled. The destination is reloaded at each instruction
/// that dereferences `logger + 4`, including after the virtual callbacks.
pub fn log_stream_2d360<H: SystemLogHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    logger: u32,
    level: u32,
    image: u32,
    host: &mut H,
) -> Result<u32, H::Error> {
    let target = read_dword(heap, logger.wrapping_add(4), 0x2d363);
    if target == 0 {
        return Ok(logger);
    }

    let mut source_byte = logger.wrapping_add(0x1c);
    let mut target_byte = target.wrapping_add(0x1c);
    loop {
        let byte = heap.byte(source_byte, 0x2d376);
        source_byte = source_byte.wrapping_add(1);
        heap.set_byte(target_byte, byte, 0x2d379);
        target_byte = target_byte.wrapping_add(1);
        if byte == 0 {
            break;
        }
    }

    for (offset, read_site, write_site) in [(0x120, 0x2d383, 0x2d389), (0x124, 0x2d392, 0x2d398)] {
        let target = read_dword(heap, logger.wrapping_add(4), read_site - 3);
        let value = read_dword(heap, logger.wrapping_add(offset), read_site);
        write_dword(heap, target.wrapping_add(offset), value, write_site);
    }
    let target = read_dword(heap, logger.wrapping_add(4), 0x2d3a2);
    write_dword(heap, logger.wrapping_add(0x128), level, 0x2d3a5);
    write_dword(heap, target.wrapping_add(0x128), level, 0x2d3ab);
    for (offset, target_site, read_site, write_site) in [
        (0x12c, 0x2d3b1, 0x2d3b4, 0x2d3ba),
        (8, 0x2d3c0, 0x2d3c3, 0x2d3c6),
    ] {
        let target = read_dword(heap, logger.wrapping_add(4), target_site);
        let value = read_dword(heap, logger.wrapping_add(offset), read_site);
        write_dword(heap, target.wrapping_add(offset), value, write_site);
    }

    let enabled = read_dword(heap, logger.wrapping_add(0x120), 0x2d3c9) != 0;
    if enabled {
        let current = read_dword(heap, logger.wrapping_add(0x128), 0x2d3d3) as i32;
        let limit = read_dword(heap, logger.wrapping_add(0x124), 0x2d3d9) as i32;
        if current <= limit {
            let table = read_dword(heap, logger, 0x2d3e1);
            let method = read_dword(heap, table, 0x2d3e7);
            let stream = host.open(heap, stack, logger, method, 0x2d3e7)?;
            host.write_2db60(heap, stack, stream, image.wrapping_add(0x3fef8), 0x2d3f2)?;
            let mut index = 0_u32;
            let mut count = read_dword(heap, logger.wrapping_add(8), 0x2d3f7);
            while (index as i32) < (count as i32) {
                host.write_2db60(heap, stack, stream, image.wrapping_add(0x3feec), 0x2d407)?;
                count = read_dword(heap, logger.wrapping_add(8), 0x2d40c);
                index = index.wrapping_add(1);
            }
            let table = read_dword(heap, logger, 0x2d414);
            let method = read_dword(heap, table.wrapping_add(4), 0x2d419);
            host.close(heap, stack, logger, method, stream, 0x2d419)?;
        }
    }
    Ok(read_dword(heap, logger.wrapping_add(4), 0x2d41e))
}

#[cfg(test)]
mod tests;
