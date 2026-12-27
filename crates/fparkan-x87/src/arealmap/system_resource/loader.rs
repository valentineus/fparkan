//! The pre-registration path through the ArealMap system loader.

use super::{
    handle_system_exception_1e67c, load_system_payload_1e102, SystemExceptionFormatHost,
    SystemExceptionFrame, SystemResourceHost,
};
use crate::arealmap::area_record::center::adjust_record_center_1e2e3;
use crate::arealmap::area_record::links::{link_system_area_23240, LinkError, SystemAreaLinkHost};
use crate::arealmap::area_record::record_07640;
use crate::arealmap::arrays::player_rows::PlayerRowCall;
use crate::arealmap::player::event::system_area_count_20300;
use crate::arealmap::system_grid::{load_system_grid_with_cursor, SystemGridCall, SystemGridHost};
use crate::arealmap::system_labels::{label_system_areas_1e790, LabelError, SystemLabelHost};
use crate::ngi32::driver::Heap;
use crate::X87Stack;

/// Addresses of the native call's local storage and the nested exception object.
/// The cursor is one four-byte slot for the entire record-binding loop.
#[derive(Clone, Copy)]
pub struct SystemLoadCall {
    pub rows: PlayerRowCall,
    pub grid_exception: u32,
    pub cursor_slot: u32,
    /// The incoming stack argument of the numeric log call.
    pub log_number_slot: u32,
    /// Sixteen bytes of caller-owned storage for 0x23240.
    pub link_scratch: u32,
    /// Eight bytes of caller-owned storage for 0x1ee30.
    pub label_scratch: u32,
    /// Catch object and character buffers in the caller's stack frame.
    pub exception_frame: SystemExceptionFrame,
}

/// Unrecognized native exceptions and unsupported virtual targets retain the
/// original record or the RVA reported by the corresponding leaf.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemLoadError {
    Exception([u32; 6]),
    Unported(u32),
}

/// The logger's chained string and integer insertions return the next stream.
pub trait SystemLoadHost:
    SystemResourceHost
    + SystemGridHost
    + SystemAreaLinkHost
    + SystemLabelHost
    + SystemExceptionFormatHost
{
    fn reset_format_2ce40(&mut self, heap: &mut Heap, owner: u32, site: u32);
    fn log_text_2ced0(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        stream: u32,
        text: u32,
        site: u32,
    ) -> u32;
    fn log_number_2cfe0(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        stream: u32,
        number_slot: u32,
        site: u32,
    ) -> u32;
}

fn count_at(heap: &Heap, system: u32, image: u32, site: u32) -> Result<u32, SystemLoadError> {
    if heap.word(system, site) != image.wrapping_add(0x39810) {
        return Err(SystemLoadError::Unported(site));
    }
    Ok(system_area_count_20300(heap, system))
}

/// ArealMap.dll RVA 0x1e0d0. Load and initialize a System before class 3
/// registration. The scene argument is retained by the System constructor and
/// is not read by this loader. Return the original EAX success flag.
pub fn load_system_1e0d0(
    heap: &mut Heap,
    stack: &mut X87Stack,
    system: u32,
    name: u32,
    call: SystemLoadCall,
    host: &mut impl SystemLoadHost,
) -> Result<u32, SystemLoadError> {
    match load_system_body_1e0d0(heap, stack, system, name, call, host) {
        Err(SystemLoadError::Exception(record)) => {
            handle_system_exception_1e67c(heap, stack, system, record, call, host)
        }
        result => result,
    }
}

fn load_system_body_1e0d0(
    heap: &mut Heap,
    stack: &mut X87Stack,
    system: u32,
    name: u32,
    call: SystemLoadCall,
    host: &mut impl SystemLoadHost,
) -> Result<u32, SystemLoadError> {
    let Some(payload) = load_system_payload_1e102(heap, stack, system, name, call.rows, host)
        .map_err(SystemLoadError::Exception)?
    else {
        return Ok(0);
    };

    heap.set_word(call.cursor_slot, payload.address, 0x1e2a6);
    let mut index = 0u32;
    while (index as i32) < (payload.area_count as i32) {
        let row = heap
            .word(system.wrapping_add(0x30), 0x1e2b8)
            .wrapping_add(index.wrapping_mul(0x78));
        let cursor = heap.word(call.cursor_slot, 0x1e2c8);
        record_07640(heap, stack, row, cursor, call.cursor_slot);
        adjust_record_center_1e2e3(heap, stack, row, call.rows.image);
        index = index.wrapping_add(1);
    }

    let count = count_at(heap, system, call.rows.image, 0x1e44e)?;
    let stream = SystemResourceHost::log_stream(
        host,
        heap,
        stack,
        call.rows.image.wrapping_add(0x43420),
        0,
        0x1e45a,
    );
    let stream = host.log_text_2ced0(
        heap,
        stack,
        stream,
        call.rows.image.wrapping_add(0x3ea9c),
        0x1e466,
    );
    heap.set_word(call.log_number_slot, count, 0x1e46e);
    let stream = host.log_number_2cfe0(heap, stack, stream, call.log_number_slot, 0x1e46e);
    host.log_text_2ced0(
        heap,
        stack,
        stream,
        call.rows.image.wrapping_add(0x3eaac),
        0x1e47a,
    );
    if count_at(heap, system, call.rows.image, 0x1e482)? == 0 {
        SystemResourceHost::process_error(
            host,
            heap,
            call.rows.image.wrapping_add(0x3eab4),
            0x1e48e,
        );
    }

    let grid = heap.word(call.cursor_slot, 0x1e493);
    let end = load_system_grid_with_cursor(
        heap,
        system,
        grid,
        payload.address,
        payload.bytes,
        SystemGridCall {
            image: call.rows.image,
            exception: call.grid_exception,
        },
        Some(call.cursor_slot),
        host,
    )
    .map_err(SystemLoadError::Exception)?;
    if !end.payload_matches {
        return Ok(0);
    }

    index = 0;
    while (index as i32) < (payload.area_count as i32) {
        link_system_area_23240(
            heap,
            stack,
            system,
            index,
            call.link_scratch,
            call.rows,
            host,
        )
        .map_err(|error| match error {
            LinkError::Exception(record) => SystemLoadError::Exception(record),
            LinkError::Unported(site) => SystemLoadError::Unported(site),
        })?;
        index = index.wrapping_add(1);
    }
    label_system_areas_1e790(heap, system, call.label_scratch, call.rows, host).map_err(
        |error| match error {
            LabelError::Exception(record) => SystemLoadError::Exception(record),
            LabelError::Unported(site) => SystemLoadError::Unported(site),
        },
    )?;
    Ok(1)
}

#[cfg(test)]
mod tests;
