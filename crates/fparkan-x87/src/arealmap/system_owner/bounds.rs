//! System message 4 with a nonzero argument rebuilds bounds and heights.

use crate::arealmap::arrays::player_rows::PlayerRowCall;
use crate::arealmap::player::grow_player_words_42d0;
use crate::arealmap::system_height::{
    report_exceptions, system_height_21490, Report, SystemHeightHost,
};
use crate::arealmap::system_rebuild::{
    rebuild_system_statistics_1d910, SystemRebuildCall, SystemRebuildHost,
};
use crate::arealmap::system_resource::{
    copy_system_exception_2c9a0, destroy_system_exception_2ca00, format_system_exception_2ca10,
    is_system_exception, SystemExceptionFormatHost, SystemExceptionFrame,
};
use crate::ngi32::driver::Heap;
use crate::X87Stack;

/// Storage belonging to the native message handler's stack frame.
#[derive(Clone, Copy, Debug)]
pub struct SystemMessageCall {
    pub image: u32,
    pub exception: u32,
    pub catch: SystemExceptionFrame,
    /// Initial words of the eight XYZ corners passed to the scene.
    pub corners: [u32; 24],
}

/// External calls used by the nonzero message 4 branch.
pub trait SystemBoundsHost:
    SystemHeightHost + SystemRebuildHost + SystemExceptionFormatHost
{
    /// The bound mesh provider's slot +0x28 receives type 2 and the corner buffer.
    fn query_bounds(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        provider: u32,
        method: u32,
        kind: u32,
        corners: &mut [u32; 24],
        site: u32,
    ) -> u32;

    fn reset_format(&mut self, heap: &mut Heap, stack: &mut X87Stack, owner: u32, site: u32);
}

const BOUNDS_REPORT: Report = Report {
    sites: [0x20019, 0x20025, 0x20031, 0x2003d, 0x20049, 0x20055],
    text: [0x3ef54, 0x3ef60, 0x3ef98, 0x46e, 0x3efa0],
    details: [
        (0x20065, 0x20071, 0x3efb4),
        (0x20081, 0x2008d, 0x3efcc),
        (0x2009d, 0x200a9, 0x3efe0),
    ],
};

const HEIGHT_REPORT: Report = Report {
    sites: [0x20126, 0x20132, 0x2013e, 0x2014a, 0x20156, 0x20162],
    text: [0x3eff0, 0x3effc, 0x3f034, 0x476, 0x3f03c],
    details: [
        (0x20173, 0x2017f, 0x3f050),
        (0x20190, 0x2019c, 0x3f068),
        (0x201ad, 0x201b9, 0x3f07c),
    ],
};

fn handle_bounds_exception(
    heap: &mut Heap,
    stack: &mut X87Stack,
    call: SystemMessageCall,
    argument: u32,
    record: [u32; 6],
    host: &mut impl SystemBoundsHost,
) -> Result<u32, [u32; 6]> {
    if !is_system_exception(record, call.image) {
        return Err(record);
    }
    let frame = call.catch;
    copy_system_exception_2c9a0(heap, frame.object, record[4], call.image);
    format_system_exception_2ca10(
        heap,
        frame.object,
        frame.summary,
        frame.detail,
        call.image,
        host,
    );
    let logger = call.image.wrapping_add(0x43420);
    host.reset_format(heap, stack, logger, 0x20253);
    let mut stream = host.height_log(heap, stack, 0x2d360, logger, 0, 0x20276);
    for (rva, value, site) in [
        (0x2ced0, call.image.wrapping_add(0x3f08c), 0x2027d),
        (0x2cfe0, 4, 0x20284),
        (0x2ced0, call.image.wrapping_add(0x3f0b4), 0x2028b),
        (0x2d0f0, argument, 0x20292),
        (0x2ced0, call.image.wrapping_add(0x3f0b8), 0x20299),
    ] {
        stream = host.height_log(heap, stack, rva, stream, value, site);
    }
    stream = host.height_log(heap, stack, 0x2d360, logger, 0, 0x202bd);
    for (value, site) in [
        (call.image.wrapping_add(0x3f0d0), 0x202c4),
        (frame.summary, 0x202cb),
        (call.image.wrapping_add(0x3f0e2), 0x202d2),
        (frame.detail, 0x202d9),
    ] {
        stream = host.height_log(heap, stack, 0x2ced0, stream, value, site);
    }
    destroy_system_exception_2ca00(heap, frame.object, call.image);
    Ok(call.image.wrapping_add(0x1fe75))
}

/// The `+0x24af0` entry consists of RET and preserves EAX.
pub fn system_finalize_24af0(_system: u32, eax: u32) -> u32 {
    eax
}

fn update_bounds(
    heap: &mut Heap,
    stack: &mut X87Stack,
    system: u32,
    call: SystemMessageCall,
    host: &mut impl SystemBoundsHost,
) -> Result<u32, [u32; 6]> {
    let provider = heap.word(system.wrapping_add(0x10), 0x1fedd);
    let table = heap.word(provider, 0x1fee9);
    let method = heap.word(table.wrapping_add(0x28), 0x1feec);
    let mut corners = call.corners;
    host.query_bounds(heap, stack, provider, method, 2, &mut corners, 0x1feec);

    for (offset, value, site) in [
        (0x1a4, corners[0], 0x1fefd),
        (0x198, corners[0], 0x1ff03),
        (0x1a8, corners[1], 0x1ff0c),
        (0x19c, corners[1], 0x1ff16),
        (0x1a0, corners[2], 0x1ff1c),
        (0x1ac, corners[2], 0x1ff22),
    ] {
        heap.set_word(system.wrapping_add(offset), value, site);
    }
    for corner in corners.chunks_exact(3).skip(1) {
        for (axis, &value) in corner.iter().enumerate() {
            let (min_offset, max_offset, min_site, max_site) = match axis {
                0 => (0x198, 0x1a4, 0x1ff40, 0x1ff5e),
                1 => (0x19c, 0x1a8, 0x1ff78, 0x1ff91),
                _ => (0x1a0, 0x1ac, 0x1ffac, 0x1ffc5),
            };
            stack.fld_m32(value);
            let min = heap.word(system.wrapping_add(min_offset), min_site);
            if stack.fcomp_m32(min) & 0x0500 == 0x0100 {
                heap.set_word(system.wrapping_add(min_offset), value, min_site);
            }
            stack.fld_m32(value);
            let max = heap.word(system.wrapping_add(max_offset), max_site);
            if stack.fcomp_m32(max) & 0x4100 == 0 {
                heap.set_word(system.wrapping_add(max_offset), value, max_site);
            }
        }
    }
    report_exceptions(heap, stack, call.image, &BOUNDS_REPORT, host);

    let rebuild_call = SystemRebuildCall {
        image: call.image,
        exception: call.exception,
    };
    let row_call = PlayerRowCall {
        image: call.image,
        exception: call.exception,
        seh: 0,
    };
    let mut index = 0_u32;
    while (index as i32) < (heap.word(system.wrapping_add(0x28), 0x200b0) as i32) {
        let rows = heap.word(system.wrapping_add(0x30), 0x200be);
        let offset = index.wrapping_mul(0x78);
        let row = rows.wrapping_add(offset);
        let group = row.wrapping_add(0x64);
        let table = heap.word(group, 0x200d0);
        let vertices = heap.word(row.wrapping_add(8), 0x200d6);
        let method = heap.word(table.wrapping_add(8), 0x200da);
        assert_eq!(
            method,
            call.image.wrapping_add(0x42d0),
            "ArealMap.dll RVA 0x200da: unsupported bounds resize"
        );
        grow_player_words_42d0(heap, group, vertices, row_call, host)?;

        let mut vertex = 0_u32;
        loop {
            let rows = heap.word(system.wrapping_add(0x30), 0x200e2);
            let row = rows.wrapping_add(offset);
            if (vertex as i32) >= (heap.word(row.wrapping_add(8), 0x200e5) as i32) {
                break;
            }
            report_exceptions(heap, stack, call.image, &HEIGHT_REPORT, host);
            let rows = heap.word(system.wrapping_add(0x30), 0x201c1);
            let row = rows.wrapping_add(offset);
            let heights = heap.word(row.wrapping_add(0x70), 0x201c6);
            let destination = heights.wrapping_add(vertex.wrapping_mul(4));
            let points = heap.word(row.wrapping_add(0xc), 0x201cc);
            let point = points.wrapping_add(vertex.wrapping_mul(12));
            let y = heap.word(point.wrapping_add(4), 0x201d5);
            let x = heap.word(point, 0x201d9);
            system_height_21490(heap, stack, system, [x, y], call.image, host);
            let height = stack.fstp_m32();
            heap.set_word(destination, height, 0x201ed);
            vertex = vertex.wrapping_add(1);
        }
        index = index.wrapping_add(1);
    }
    let eax = rebuild_system_statistics_1d910(heap, stack, system, rebuild_call, host)?;
    Ok(system_finalize_24af0(system, eax))
}

pub(super) fn system_bounds_message(
    heap: &mut Heap,
    stack: &mut X87Stack,
    system: u32,
    argument: u32,
    call: SystemMessageCall,
    host: &mut impl SystemBoundsHost,
) -> Result<u32, [u32; 6]> {
    match update_bounds(heap, stack, system, call, host) {
        Err(record) => handle_bounds_exception(heap, stack, call, argument, record, host),
        result => result,
    }
}

#[cfg(test)]
mod tests;
