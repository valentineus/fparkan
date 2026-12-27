//! The CreateHallWay export and its MException handler.

use super::system_log::{log_stream_2d360, log_text_2ced0, SystemLogHost, SystemTextLogHost};
use super::system_resource::{
    copy_system_exception_2c9a0, destroy_system_exception_2ca00, format_system_exception_2ca10,
    is_system_exception, SystemExceptionFormatHost, SystemExceptionFrame,
};
use crate::ngi32::driver::Heap;
use crate::X87Stack;

/// The native exception record, or an explicitly unimplemented call boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HallwayFactoryError {
    Exception([u32; 6]),
    Unported(u32),
}

/// External allocation and the still separate +0xa400 loader boundary.
/// Logging uses the same logger and formatter as the other ArealMap callers.
pub trait HallwayFactoryHost:
    SystemTextLogHost + SystemLogHost<Error = HallwayFactoryError> + SystemExceptionFormatHost
{
    fn allocate_hallway(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        size: u32,
        site: u32,
    ) -> Result<u32, HallwayFactoryError>;

    /// Called even with a null allocation. An unavailable loader must return
    /// `Unported(0xa400)` instead of claiming a successful load.
    fn load_hallway_0a400(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        owner: u32,
        first: u32,
        second: u32,
    ) -> Result<u32, HallwayFactoryError>;
}

/// Image base and native EBP for the factory's catch frame.
#[derive(Clone, Copy, Debug)]
pub struct HallwayFactoryFrame {
    pub image: u32,
    pub ebp: u32,
}

fn initialize_hallway(heap: &mut Heap, owner: u32, outer: u32, image: u32) {
    // The temporary tables are published before the final primary table.
    for (offset, value, site) in [
        (0x04, image.wrapping_add(0x394e8), 0x96f1),
        (0x08, outer, 0x96f8),
        (0x0c, 0, 0x9700),
        (0x10, 0, 0x9703),
        (0x14, 0, 0x9706),
        (0x20, 0, 0x9709),
        (0x24, 0, 0x970c),
        (0x28, 0, 0x970f),
        (0x2c, 0x10, 0x9712),
        (0x1c, image.wrapping_add(0x394d0), 0x9715),
        (0x34, 0, 0x971c),
        (0x38, 0, 0x971f),
        (0x3c, 0, 0x9722),
        (0x40, 0x10, 0x9725),
        (0x30, image.wrapping_add(0x394b8), 0x9728),
        (0x18, image.wrapping_add(0x394b4), 0x972f),
        (0x48, 0, 0x9736),
        (0x4c, 0, 0x9739),
        (0x50, 0, 0x973c),
        (0x54, 0x10, 0x973f),
        (0x44, image.wrapping_add(0x3949c), 0x9742),
        (0x00, image.wrapping_add(0x39420), 0x9749),
        (0x04, image.wrapping_add(0x39418), 0x974f),
    ] {
        heap.set_word(owner.wrapping_add(offset), value, site);
    }
}

fn log_line(
    heap: &mut Heap,
    stack: &mut X87Stack,
    image: u32,
    text: u32,
    host: &mut impl HallwayFactoryHost,
) -> Result<(), HallwayFactoryError> {
    let stream = log_stream_2d360(heap, stack, image.wrapping_add(0x43420), 0, image, host)?;
    log_text_2ced0(heap, stack, stream, text, host)?;
    Ok(())
}

fn catch_exception(
    heap: &mut Heap,
    stack: &mut X87Stack,
    frame: HallwayFactoryFrame,
    record: [u32; 6],
    host: &mut impl HallwayFactoryHost,
) -> Result<u32, HallwayFactoryError> {
    let exception = SystemExceptionFrame {
        object: frame.ebp.wrapping_sub(0x318),
        summary: frame.ebp.wrapping_sub(0x110),
        detail: frame.ebp.wrapping_sub(0x210),
    };
    copy_system_exception_2c9a0(heap, exception.object, record[4], frame.image);
    heap.set_byte(frame.ebp.wrapping_sub(4), 2, 0x97cf);
    format_system_exception_2ca10(
        heap,
        exception.object,
        exception.summary,
        exception.detail,
        frame.image,
        host,
    );
    let result = (|| {
        heap.set_word(frame.image.wrapping_add(0x43428), 0, 0x2ce40);
        log_line(
            heap,
            stack,
            frame.image,
            frame.image.wrapping_add(0x3d394),
            host,
        )?;
        let mut stream = log_stream_2d360(
            heap,
            stack,
            frame.image.wrapping_add(0x43420),
            0,
            frame.image,
            host,
        )?;
        for text in [
            frame.image.wrapping_add(0x3d3c4),
            exception.summary,
            frame.image.wrapping_add(0x3d3d6),
            exception.detail,
        ] {
            stream = log_text_2ced0(heap, stack, stream, text, host)?;
        }
        Ok(0)
    })();
    // The normal path advances to state 1. A logging error unwinds in state 2.
    if result.is_ok() {
        heap.set_byte(frame.ebp.wrapping_sub(4), 1, 0x9840);
    }
    destroy_system_exception_2ca00(heap, exception.object, frame.image);
    result
}

/// ArealMap.dll RVA 0x96a0. Construct the HallWay and return its primary
/// interface at owner+4. The loader's zero result is logged, and the allocated
/// owner is still returned. A caught MException returns zero.
///
/// # Errors
/// Unmatched exception records and unported call boundaries propagate.
pub fn create_hallway_96a0(
    heap: &mut Heap,
    stack: &mut X87Stack,
    first: u32,
    second: u32,
    outer: u32,
    frame: HallwayFactoryFrame,
    host: &mut impl HallwayFactoryHost,
) -> Result<u32, HallwayFactoryError> {
    // This first log precedes the native try region.
    log_line(
        heap,
        stack,
        frame.image,
        frame.image.wrapping_add(0x3d314),
        host,
    )?;
    heap.set_word(frame.ebp.wrapping_sub(4), 0, 0x96df);
    let result = (|| {
        let owner = host.allocate_hallway(heap, stack, 0x58, 0x96e2)?;
        if owner != 0 {
            initialize_hallway(heap, owner, outer, frame.image);
        }
        let loaded = host.load_hallway_0a400(heap, stack, owner, first, second)?;
        if loaded == 0 {
            log_line(
                heap,
                stack,
                frame.image,
                frame.image.wrapping_add(0x3d32c),
                host,
            )?;
            log_line(
                heap,
                stack,
                frame.image,
                frame.image.wrapping_add(0x3d358),
                host,
            )?;
        }
        Ok(if owner == 0 { 0 } else { owner.wrapping_add(4) })
    })();
    match result {
        Err(HallwayFactoryError::Exception(record)) if is_system_exception(record, frame.image) => {
            catch_exception(heap, stack, frame, record, host)
        }
        other => other,
    }
}

#[cfg(test)]
mod tests;
