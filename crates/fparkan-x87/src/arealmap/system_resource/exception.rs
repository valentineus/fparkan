//! The System loader's MException handler and its formatting calls.

use super::loader::{SystemLoadCall, SystemLoadError, SystemLoadHost};
use super::{clear_owned_grid_25450, SystemResourceHost};
use crate::ngi32::driver::Heap;

/// Native catch object and two caller-owned character buffers.
#[derive(Clone, Copy, Debug)]
pub struct SystemExceptionFrame {
    pub object: u32,
    pub summary: u32,
    pub detail: u32,
}

/// The CRT formatting boundary used by ArealMap.dll 0x2ca10.
/// Arguments are the original 32-bit values, including pointers.
pub trait SystemExceptionFormatHost {
    fn format_2e460(
        &mut self,
        heap: &mut Heap,
        destination: u32,
        format: u32,
        arguments: &[u32],
        site: u32,
    );
}

/// The C++ exception record identifies the MException catchable type.
pub fn is_system_exception(record: [u32; 6], image: u32) -> bool {
    record[0] == 0xe06d7363
        && record[2] == 3
        && record[3] == 0x19930520
        && record[5] == image.wrapping_add(0x3a53c)
}

/// ArealMap.dll 0x2c9a0. The final byte of the 0x108-byte object is untouched.
pub fn copy_system_exception_2c9a0(
    heap: &mut Heap,
    destination: u32,
    source: u32,
    image: u32,
) -> u32 {
    heap.set_word(destination.wrapping_add(4), 0, 0x2c9a6);
    heap.set_word(destination, image.wrapping_add(0x39be0), 0x2c9ad);
    for index in 0..0xff {
        heap.set_byte(destination.wrapping_add(8 + index), 0, 0x2c9bb);
    }
    let code = heap.word(source.wrapping_add(4), 0x2c9c4);
    heap.set_word(destination.wrapping_add(4), code, 0x2c9ce);
    for index in 0..0xff {
        let byte = heap.byte(source.wrapping_add(8 + index), 0x2c9d8);
        if byte == 0 {
            break;
        }
        heap.set_byte(destination.wrapping_add(8 + index), byte, 0x2c9de);
    }
    destination
}

/// ArealMap.dll 0x2ca00. Destruction only restores the exception's vtable.
pub fn destroy_system_exception_2ca00(heap: &mut Heap, object: u32, image: u32) {
    heap.set_word(object, image.wrapping_add(0x39be0), 0x2ca00);
}

/// ArealMap.dll 0x2ca10. The original passes image-owned formats and the
/// selected 64-byte table entry to the CRT formatter.
pub fn format_system_exception_2ca10(
    heap: &mut Heap,
    object: u32,
    summary: u32,
    detail: u32,
    image: u32,
    host: &mut impl SystemExceptionFormatHost,
) {
    let code = heap.word(object.wrapping_add(4), 0x2ca13);
    host.format_2e460(heap, summary, image.wrapping_add(0x3fe08), &[code], 0x2ca21);
    let code = heap.word(object.wrapping_add(4), 0x2ca26);
    if (0..13).contains(&(code as i32)) {
        host.format_2e460(
            heap,
            detail,
            image.wrapping_add(0x3fe24),
            &[
                image.wrapping_add(0x3fab0).wrapping_add(code << 6),
                object.wrapping_add(8),
            ],
            0x2ca4c,
        );
    } else {
        host.format_2e460(heap, detail, image.wrapping_add(0x3fdf0), &[], 0x2ca62);
    }
}

/// The cleanup reached at 0x1e710 after the catch returns.
fn cleanup_failed_system_1e710(
    heap: &mut Heap,
    system: u32,
    image: u32,
    host: &mut impl SystemLoadHost,
) -> Result<(), SystemLoadError> {
    for (offset, table, site) in [(0x24, 0x39994, 0x1e71a), (0x38, 0x3997c, 0x1e723)] {
        let group = system.wrapping_add(offset);
        if heap.word(group, site) != image.wrapping_add(table) {
            return Err(SystemLoadError::Unported(site));
        }
        heap.set_word(group.wrapping_add(4), 0, 0x2b30);
    }
    let grid = system.wrapping_add(0x1b8);
    if heap.word(grid, 0x1e72c) != image.wrapping_add(0x39928) {
        return Err(SystemLoadError::Unported(0x1e72c));
    }
    clear_owned_grid_25450(heap, grid, host);

    let slot = system.wrapping_add(0x1c);
    let library = heap.word(slot, 0x1e73b);
    if library != 0 {
        let table = heap.word(library, 0x1e744);
        SystemResourceHost::close_map(host, heap, library, table, 0x1e746);
        heap.set_word(slot, 0, 0x1e749);
    }
    let slot = system.wrapping_add(0x20);
    let payload = heap.word(slot, 0x1e74c);
    if payload != 0 {
        SystemResourceHost::free_payload(host, heap, payload, 0x1e754);
        heap.set_word(slot, 0, 0x1e75c);
    }
    let slot = system.wrapping_add(0x234);
    let configuration = heap.word(slot, 0x1e75f);
    if configuration != 0 {
        let table = heap.word(configuration, 0x1e769);
        SystemResourceHost::release_configuration(host, heap, configuration, table, 0x1e76b);
        heap.set_word(slot, 0, 0x1e76e);
    }
    Ok(())
}

/// ArealMap.dll 0x1e67c. Handle the standard MException and run the common
/// failure cleanup. Other exception records continue unwinding.
pub fn handle_system_exception_1e67c(
    heap: &mut Heap,
    stack: &mut crate::X87Stack,
    system: u32,
    record: [u32; 6],
    call: SystemLoadCall,
    host: &mut impl SystemLoadHost,
) -> Result<u32, SystemLoadError> {
    let image = call.rows.image;
    if !is_system_exception(record, image) {
        return Err(SystemLoadError::Exception(record));
    }
    let frame = call.exception_frame;
    copy_system_exception_2c9a0(heap, frame.object, record[4], image);
    format_system_exception_2ca10(heap, frame.object, frame.summary, frame.detail, image, host);
    let logger = image.wrapping_add(0x43420);
    host.reset_format_2ce40(heap, logger, 0x1e69e);
    let stream = SystemResourceHost::log_stream(host, heap, stack, logger, 0, 0x1e6af);
    host.log_text_2ced0(heap, stack, stream, image.wrapping_add(0x3eb48), 0x1e6b6);
    let stream = SystemResourceHost::log_stream(host, heap, stack, logger, 0, 0x1e6da);
    let stream = host.log_text_2ced0(heap, stack, stream, image.wrapping_add(0x3eb94), 0x1e6e1);
    let stream = host.log_text_2ced0(heap, stack, stream, frame.summary, 0x1e6e8);
    let stream = host.log_text_2ced0(heap, stack, stream, image.wrapping_add(0x3eba6), 0x1e6ef);
    host.log_text_2ced0(heap, stack, stream, frame.detail, 0x1e6f6);
    destroy_system_exception_2ca00(heap, frame.object, image);
    cleanup_failed_system_1e710(heap, system, image, host)?;
    Ok(0)
}

#[cfg(test)]
mod tests;
