//! Behavior.dll's diagnostic stream and the rejected logic-ID message.

use crate::ngi32::driver::Heap;
use crate::X87Stack;

/// The text passed to the CRT's `%s` conversion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogText<'a> {
    Address(u32),
    Bytes(&'a [u8]),
}

/// An exception or a path whose behavior has yet to be connected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogError {
    UnportedException {
        rva: u32,
        code: u32,
        message: u32,
    },
    Unported {
        rva: u32,
        value: u32,
    },
    Dispatch {
        rva: u32,
        receiver: u32,
        method: u32,
    },
}

/// Virtual stream methods and the CRT's file formatter. Calls may change the
/// heap or x87 state, including the caller's stream links.
pub trait LogHost {
    fn call(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        receiver: u32,
        method: u32,
        args: &[u32],
        site: u32,
    ) -> Result<u32, LogError>;

    fn format_file(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        file: u32,
        format: u32,
        text: LogText<'_>,
        site: u32,
    ) -> Result<i32, LogError>;
}

fn method(heap: &Heap, receiver: u32, slot: u32, load: u32, call: u32) -> u32 {
    let table = heap.word(receiver, load);
    heap.word(table.wrapping_add(slot), call)
}

fn write(heap: &mut Heap, address: u32, value: u32, site: u32) {
    if let Err(address) = heap.try_store_u32(address, value) {
        panic!("Behavior.dll RVA {site:#x}: write to unmapped address {address:#x}");
    }
}

/// Behavior.dll +0x4c250. The file is read before formatting and the
/// exception flag is read only after a negative CRT result.
pub fn write_string_4c250(
    heap: &mut Heap,
    stack: &mut X87Stack,
    stream: u32,
    text: LogText<'_>,
    image: u32,
    host: &mut impl LogHost,
) -> Result<u32, LogError> {
    let file = heap.word(stream.wrapping_add(4), 0x4c25e);
    let result = host.format_file(
        heap,
        stack,
        file,
        image.wrapping_add(0x63b80),
        text,
        0x4c267,
    )?;
    if result < 0 && heap.word(stream.wrapping_add(8), 0x4c273) != 0 {
        return Err(LogError::UnportedException {
            rva: 0x4c285,
            code: 7,
            message: image.wrapping_add(0x63bbc),
        });
    }
    Ok(stream)
}

// The insertion tails of +0x45100 and +0x45320 share these operations.
// Reload the target wherever the native instructions reload it.
fn finish_insert(heap: &mut Heap, logger: u32, sites: [u32; 20]) -> u32 {
    let target = heap.word(logger.wrapping_add(4), sites[0]);
    if target == 0 {
        return logger;
    }
    // Copy the terminated text before transferring the formatting fields.
    let mut source = logger.wrapping_add(0x1c);
    let mut dest = target.wrapping_add(0x1c);
    loop {
        let byte = heap.byte(source, sites[1]);
        source = source.wrapping_add(1);
        heap.set_byte(dest, byte, sites[2]);
        dest = dest.wrapping_add(1);
        if byte == 0 {
            break;
        }
    }
    // The native tail reloads the target between the individual field writes.
    let target = heap.word(logger.wrapping_add(4), sites[3]);
    let value = heap.word(logger.wrapping_add(0x120), sites[4]);
    write(heap, target.wrapping_add(0x120), value, sites[5]);
    let target = heap.word(logger.wrapping_add(4), sites[6]);
    let value = heap.word(logger.wrapping_add(0x124), sites[7]);
    write(heap, target.wrapping_add(0x124), value, sites[8]);
    let value = heap.word(logger.wrapping_add(0x12c), sites[9]);
    let target = heap.word(logger.wrapping_add(4), sites[10]);
    write(heap, logger.wrapping_add(0x128), value, sites[11]);
    write(heap, target.wrapping_add(0x12c), value, sites[12]);
    let target = heap.word(logger.wrapping_add(4), sites[13]);
    let value = heap.word(target.wrapping_add(0x12c), sites[14]);
    write(heap, target.wrapping_add(0x128), value, sites[15]);
    let target = heap.word(logger.wrapping_add(4), sites[16]);
    let value = heap.word(logger.wrapping_add(8), sites[17]);
    write(heap, target.wrapping_add(8), value, sites[18]);
    heap.word(logger.wrapping_add(4), sites[19])
}

fn stream_call(
    heap: &mut Heap,
    stack: &mut X87Stack,
    host: &mut impl LogHost,
    logger: u32,
    slot: u32,
    args: &[u32],
    load: u32,
    site: u32,
) -> Result<u32, LogError> {
    let method = method(heap, logger, slot, load, site);
    host.call(heap, stack, logger, method, args, site)
}

/// Behavior.dll +0x45100. Insert a string and copy formatting state upward.
pub fn log_text_45100(
    heap: &mut Heap,
    stack: &mut X87Stack,
    logger: u32,
    text: u32,
    image: u32,
    host: &mut impl LogHost,
) -> Result<u32, LogError> {
    let enabled = stream_call(heap, stack, host, logger, 0x18, &[], 0x45103, 0x45105)? != 0;
    if enabled {
        stream_call(heap, stack, host, logger, 0x14, &[], 0x4517c, 0x45181)?;
        let stream = stream_call(heap, stack, host, logger, 0, &[], 0x45184, 0x45188)?;
        write_string_4c250(heap, stack, stream, LogText::Address(text), image, host)?;
        stream_call(heap, stack, host, logger, 4, &[stream], 0x45198, 0x4519d)?;
        Ok(finish_insert(
            heap,
            logger,
            [
                0x451a0, 0x451b4, 0x451b7, 0x451be, 0x451c1, 0x451c7, 0x451cd, 0x451d0, 0x451d6,
                0x451dc, 0x451e2, 0x451e5, 0x451eb, 0x451f1, 0x451f4, 0x451fa, 0x45200, 0x45203,
                0x45206, 0x45209,
            ],
        ))
    } else {
        Ok(finish_insert(
            heap,
            logger,
            [
                0x4510c, 0x45120, 0x45123, 0x4512a, 0x4512d, 0x45133, 0x45139, 0x4513c, 0x45142,
                0x45148, 0x4514e, 0x45151, 0x45157, 0x4515d, 0x45160, 0x45166, 0x4516c, 0x4516f,
                0x45172, 0x45175,
            ],
        ))
    }
}

// The fixed format at +0x63110 is `0x%X` with one DWORD argument.
fn hex_text(value: u32, storage: &mut [u8; 11]) -> &[u8] {
    const DIGITS: &[u8; 16] = b"0123456789ABCDEF";
    storage[0] = b'0';
    storage[1] = b'x';
    let digits = ((32 - value.leading_zeros()).max(1) as usize).div_ceil(4);
    for i in 0..digits {
        let shift = (digits - i - 1) * 4;
        storage[2 + i] = DIGITS[((value >> shift) & 15) as usize];
    }
    storage[2 + digits] = 0;
    &storage[..3 + digits]
}

/// Behavior.dll +0x45320. Format a DWORD as `0x%X`, then insert it.
pub fn log_number_45320(
    heap: &mut Heap,
    stack: &mut X87Stack,
    logger: u32,
    value: u32,
    image: u32,
    host: &mut impl LogHost,
) -> Result<u32, LogError> {
    let enabled = stream_call(heap, stack, host, logger, 0x18, &[], 0x45329, 0x4532b)? != 0;
    if enabled {
        stream_call(heap, stack, host, logger, 0x14, &[], 0x453b2, 0x453b7)?;
        let mut storage = [0; 11];
        let text = hex_text(value, &mut storage);
        let stream = stream_call(heap, stack, host, logger, 0, &[], 0x453d1, 0x453d8)?;
        write_string_4c250(heap, stack, stream, LogText::Bytes(text), image, host)?;
        stream_call(heap, stack, host, logger, 4, &[stream], 0x453e8, 0x453ed)?;
        Ok(finish_insert(
            heap,
            logger,
            [
                0x453f0, 0x45410, 0x45413, 0x4541a, 0x4541d, 0x45423, 0x45429, 0x4542c, 0x45432,
                0x45438, 0x4543e, 0x45441, 0x45447, 0x4544d, 0x45450, 0x45456, 0x4545c, 0x4545f,
                0x45462, 0x45465,
            ],
        ))
    } else {
        Ok(finish_insert(
            heap,
            logger,
            [
                0x45336, 0x45350, 0x45353, 0x4535a, 0x4535d, 0x45363, 0x45369, 0x4536c, 0x45372,
                0x45378, 0x4537e, 0x45381, 0x45387, 0x4538d, 0x45390, 0x45396, 0x4539c, 0x4539f,
                0x453a2, 0x453a5,
            ],
        ))
    }
}

/// Behavior.dll +0x45590. Copy the logger's state to its current destination
/// and open it when enabled. The destination and indentation count can change
/// during virtual calls.
pub fn log_stream_45590(
    heap: &mut Heap,
    stack: &mut X87Stack,
    logger: u32,
    level: u32,
    image: u32,
    host: &mut impl LogHost,
) -> Result<u32, LogError> {
    let target = heap.word(logger.wrapping_add(4), 0x45593);
    if target == 0 {
        return Ok(logger);
    }
    let mut source = logger.wrapping_add(0x1c);
    let mut dest = target.wrapping_add(0x1c);
    loop {
        let byte = heap.byte(source, 0x455a6);
        source = source.wrapping_add(1);
        heap.set_byte(dest, byte, 0x455a9);
        dest = dest.wrapping_add(1);
        if byte == 0 {
            break;
        }
    }
    let target = heap.word(logger.wrapping_add(4), 0x455b0);
    let value = heap.word(logger.wrapping_add(0x120), 0x455b3);
    write(heap, target.wrapping_add(0x120), value, 0x455b9);
    let target = heap.word(logger.wrapping_add(4), 0x455bf);
    let value = heap.word(logger.wrapping_add(0x124), 0x455c2);
    write(heap, target.wrapping_add(0x124), value, 0x455c8);
    let target = heap.word(logger.wrapping_add(4), 0x455d2);
    write(heap, logger.wrapping_add(0x128), level, 0x455d5);
    write(heap, target.wrapping_add(0x128), level, 0x455db);
    let target = heap.word(logger.wrapping_add(4), 0x455e1);
    let value = heap.word(logger.wrapping_add(0x12c), 0x455e4);
    write(heap, target.wrapping_add(0x12c), value, 0x455ea);
    let target = heap.word(logger.wrapping_add(4), 0x455f0);
    let value = heap.word(logger.wrapping_add(8), 0x455f3);
    write(heap, target.wrapping_add(8), value, 0x455f6);

    if heap.word(logger.wrapping_add(0x120), 0x455f9) != 0 {
        let current = heap.word(logger.wrapping_add(0x128), 0x45603) as i32;
        let limit = heap.word(logger.wrapping_add(0x124), 0x45609) as i32;
        if current <= limit {
            let stream = stream_call(heap, stack, host, logger, 0, &[], 0x45611, 0x45617)?;
            write_string_4c250(
                heap,
                stack,
                stream,
                LogText::Address(image.wrapping_add(0x63118)),
                image,
                host,
            )?;
            let mut index = 0u32;
            let mut count = heap.word(logger.wrapping_add(8), 0x45627);
            while (index as i32) < (count as i32) {
                write_string_4c250(
                    heap,
                    stack,
                    stream,
                    LogText::Address(image.wrapping_add(0x6310c)),
                    image,
                    host,
                )?;
                count = heap.word(logger.wrapping_add(8), 0x4563c);
                index = index.wrapping_add(1);
            }
            stream_call(heap, stack, host, logger, 4, &[stream], 0x45644, 0x45649)?;
        }
    }
    Ok(heap.word(logger.wrapping_add(4), 0x4564e))
}

/// Behavior.dll +0x8580, the `-1` ID branch used by System +0x1fa20.
/// Other values require the owner's validation and registration calls.
pub fn set_logic_id_8580(
    heap: &mut Heap,
    stack: &mut X87Stack,
    _owner: u32,
    value: u32,
    image: u32,
    host: &mut impl LogHost,
) -> Result<u32, LogError> {
    if value != u32::MAX {
        return Err(LogError::Unported { rva: 0x8594, value });
    }
    let logger = log_stream_45590(heap, stack, image.wrapping_add(0x67010), 0, image, host)?;
    let logger = log_text_45100(
        heap,
        stack,
        logger,
        image.wrapping_add(0x5dcdc),
        image,
        host,
    )?;
    let logger = log_number_45320(heap, stack, logger, value, image, host)?;
    log_text_45100(
        heap,
        stack,
        logger,
        image.wrapping_add(0x5dce8),
        image,
        host,
    )?;
    Ok(0)
}

#[cfg(test)]
mod tests;
