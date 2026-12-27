//! Virtual insertion and the logger's two enable tests.

use super::{read_dword, write_dword, SystemLogHost};
use crate::ngi32::driver::Heap;
use crate::X87Stack;

pub trait SystemTextLogHost: SystemLogHost {
    fn enabled(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        logger: u32,
        method: u32,
        site: u32,
    ) -> Result<u32, Self::Error>;

    fn prepare(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        logger: u32,
        method: u32,
        site: u32,
    ) -> Result<(), Self::Error>;
}

pub trait SystemNumberLogHost: SystemTextLogHost {
    /// `value_address` is the address of the incoming number's stack slot.
    fn write_2da30(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        stream: u32,
        value_address: u32,
        site: u32,
    ) -> Result<u32, Self::Error>;
}

/// ArealMap.dll RVA 0x2cea0. The base logger updates +0x128 even when disabled.
pub fn logger_enabled_2cea0(heap: &mut Heap, logger: u32) -> u32 {
    let enabled = read_dword(heap, logger.wrapping_add(0x120), 0x2cea0);
    let current = read_dword(heap, logger.wrapping_add(0x12c), 0x2cea8);
    write_dword(heap, logger.wrapping_add(0x128), current, 0x2ceae);
    if enabled == 0 {
        return 0;
    }
    let limit = read_dword(heap, logger.wrapping_add(0x124), 0x2ceb6);
    u32::from((current as i32) <= (limit as i32))
}

/// ArealMap.dll RVA 0x2d430. The stream tests +0x128 without changing it.
pub fn stream_enabled_2d430(heap: &Heap, stream: u32) -> u32 {
    let enabled = read_dword(heap, stream.wrapping_add(0x120), 0x2d430);
    if enabled == 0 {
        return 0;
    }
    let current = read_dword(heap, stream.wrapping_add(0x128), 0x2d43a);
    let limit = read_dword(heap, stream.wrapping_add(0x124), 0x2d440);
    u32::from((current as i32) <= (limit as i32))
}

fn method(heap: &Heap, logger: u32, slot: u32, site: u32, call: u32) -> u32 {
    let table = read_dword(heap, logger, site);
    read_dword(heap, table.wrapping_add(slot), call)
}

// The two tails of +0x2ced0 and +0x2cfe0 have the same ordered
// memory operations. `base` identifies the original instruction sites.
fn finish_insert(heap: &mut Heap, logger: u32, base: u32, opened: bool) -> u32 {
    let at = |offset: u32| base.wrapping_add(if opened { 0xa0 + offset } else { 0xc + offset });
    let target = read_dword(heap, logger.wrapping_add(4), at(0));
    if target == 0 {
        return logger;
    }
    let mut source = logger.wrapping_add(0x1c);
    let mut destination = target.wrapping_add(0x1c);
    loop {
        let byte = heap.byte(source, at(0x14));
        source = source.wrapping_add(1);
        heap.set_byte(destination, byte, at(0x17));
        destination = destination.wrapping_add(1);
        if byte == 0 {
            break;
        }
    }
    for (offset, target_site, read_site, write_site) in
        [(0x120, 0x1e, 0x21, 0x27), (0x124, 0x2d, 0x30, 0x36)]
    {
        let target = read_dword(heap, logger.wrapping_add(4), at(target_site));
        let value = read_dword(heap, logger.wrapping_add(offset), at(read_site));
        write_dword(heap, target.wrapping_add(offset), value, at(write_site));
    }
    let value = read_dword(heap, logger.wrapping_add(0x12c), at(0x3c));
    let target = read_dword(heap, logger.wrapping_add(4), at(0x42));
    write_dword(heap, logger.wrapping_add(0x128), value, at(0x45));
    write_dword(heap, target.wrapping_add(0x12c), value, at(0x4b));
    let target = read_dword(heap, logger.wrapping_add(4), at(0x51));
    let value = read_dword(heap, target.wrapping_add(0x12c), at(0x54));
    write_dword(heap, target.wrapping_add(0x128), value, at(0x5a));
    let value = read_dword(heap, logger.wrapping_add(8), at(0x60));
    let target = read_dword(heap, logger.wrapping_add(4), at(0x63));
    write_dword(heap, target.wrapping_add(8), value, at(0x66));
    read_dword(heap, logger.wrapping_add(4), at(0x69))
}

/// ArealMap.dll RVA 0x2ced0. The virtual enable check precedes every
/// insertion, including the path where the logger has no stream.
pub fn log_text_2ced0<H: SystemTextLogHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    logger: u32,
    text: u32,
    host: &mut H,
) -> Result<u32, H::Error> {
    let enabled = method(heap, logger, 0x18, 0x2ced3, 0x2ced5);
    if host.enabled(heap, stack, logger, enabled, 0x2ced5)? == 0 {
        return Ok(finish_insert(heap, logger, 0x2ced0, false));
    }
    let prepare = method(heap, logger, 0x14, 0x2cf4c, 0x2cf51);
    host.prepare(heap, stack, logger, prepare, 0x2cf51)?;
    let open = method(heap, logger, 0, 0x2cf54, 0x2cf58);
    let stream = host.open(heap, stack, logger, open, 0x2cf58)?;
    host.write_2db60(heap, stack, stream, text, 0x2cf63)?;
    let close = method(heap, logger, 4, 0x2cf68, 0x2cf6d);
    host.close(heap, stack, logger, close, stream, 0x2cf6d)?;
    Ok(finish_insert(heap, logger, 0x2ced0, true))
}

/// ArealMap.dll RVA 0x2cfe0. Its enabled path invokes the numeric
/// insertion at +0x2da30, which has its own format and failure message.
/// `value_address` identifies this call's incoming stack argument slot.
pub fn log_number_2cfe0<H: SystemNumberLogHost>(
    heap: &mut Heap,
    stack: &mut X87Stack,
    logger: u32,
    value_address: u32,
    host: &mut H,
) -> Result<u32, H::Error> {
    let enabled = method(heap, logger, 0x18, 0x2cfe3, 0x2cfe5);
    if host.enabled(heap, stack, logger, enabled, 0x2cfe5)? == 0 {
        return Ok(finish_insert(heap, logger, 0x2cfe0, false));
    }
    let prepare = method(heap, logger, 0x14, 0x2d05c, 0x2d061);
    host.prepare(heap, stack, logger, prepare, 0x2d061)?;
    let open = method(heap, logger, 0, 0x2d064, 0x2d068);
    let stream = host.open(heap, stack, logger, open, 0x2d068)?;
    host.write_2da30(heap, stack, stream, value_address, 0x2d073)?;
    let close = method(heap, logger, 4, 0x2d078, 0x2d07d);
    host.close(heap, stack, logger, close, stream, 0x2d07d)?;
    Ok(finish_insert(heap, logger, 0x2cfe0, true))
}

#[cfg(test)]
mod tests;
