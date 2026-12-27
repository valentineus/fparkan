//! ArealMap.dll's CreateSystemArealMap export.

use super::system_resource::{
    copy_system_exception_2c9a0, destroy_system_exception_2ca00, format_system_exception_2ca10,
    is_system_exception, SystemExceptionFormatHost, SystemExceptionFrame, SystemLoadCall,
    SystemLoadError,
};
use crate::ngi32::driver::Heap;
use crate::X87Stack;

/// Calls made by the factory at 0x14440. The loader is called even when the
/// allocation returned zero. The native error reporter can return.
pub trait SystemFactoryHost: SystemExceptionFormatHost {
    fn allocate_system(&mut self, heap: &mut Heap, bytes: u32, site: u32) -> u32;
    /// Release the raw allocation if the constructor throws.
    fn delete_allocation(&mut self, heap: &mut Heap, allocation: u32, site: u32);
    fn construct_system(
        &mut self,
        heap: &mut Heap,
        owner: u32,
        scene: u32,
        call: SystemLoadCall,
    ) -> Result<u32, [u32; 6]>;
    fn load_system(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        owner: u32,
        mode: u32,
        name: u32,
        call: SystemLoadCall,
    ) -> Result<u32, SystemLoadError>;
    fn factory_error(&mut self, heap: &mut Heap, message: u32, site: u32);
    fn reset_format_2ce40(&mut self, heap: &mut Heap, logger: u32, site: u32);
    fn open_log_2d360(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        logger: u32,
        site: u32,
    ) -> u32;
    fn log_text_2ced0(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        stream: u32,
        text: u32,
        site: u32,
    ) -> u32;
}

/// The loader's caller-owned storage and the separate factory catch frame.
#[derive(Clone, Copy)]
pub struct SystemFactoryCall {
    pub load: SystemLoadCall,
    pub exception_frame: SystemExceptionFrame,
}

fn catch_factory_exception(
    heap: &mut Heap,
    stack: &mut X87Stack,
    record: [u32; 6],
    call: SystemFactoryCall,
    host: &mut impl SystemFactoryHost,
) -> Result<u32, SystemLoadError> {
    let image = call.load.rows.image;
    if !is_system_exception(record, image) {
        return Err(SystemLoadError::Exception(record));
    }
    let frame = call.exception_frame;
    copy_system_exception_2c9a0(heap, frame.object, record[4], image);
    format_system_exception_2ca10(heap, frame.object, frame.summary, frame.detail, image, host);
    let logger = image.wrapping_add(0x43420);
    host.reset_format_2ce40(heap, logger, 0x144f5);
    let stream = host.open_log_2d360(heap, stack, logger, 0x14506);
    host.log_text_2ced0(heap, stack, stream, image.wrapping_add(0x3d988), 0x1450d);
    let stream = host.open_log_2d360(heap, stack, logger, 0x14531);
    let stream = host.log_text_2ced0(heap, stack, stream, image.wrapping_add(0x3d9c0), 0x14538);
    let stream = host.log_text_2ced0(heap, stack, stream, frame.summary, 0x1453f);
    let stream = host.log_text_2ced0(heap, stack, stream, image.wrapping_add(0x3d9d2), 0x14546);
    host.log_text_2ced0(heap, stack, stream, frame.detail, 0x1454d);
    destroy_system_exception_2ca00(heap, frame.object, image);
    Ok(0)
}

/// ArealMap.dll RVA 0x14440. Return the secondary interface at owner+8.
/// `mode` and `name` are passed to 0x1e0d0 in their original order.
pub fn create_system_14440(
    heap: &mut Heap,
    stack: &mut X87Stack,
    mode: u32,
    name: u32,
    scene: u32,
    call: SystemFactoryCall,
    host: &mut impl SystemFactoryHost,
) -> Result<u32, SystemLoadError> {
    let allocation = host.allocate_system(heap, 0x2ac, 0x14470);
    let owner = if allocation == 0 {
        0
    } else {
        match host.construct_system(heap, allocation, scene, call.load) {
            Ok(owner) => owner,
            Err(record) => {
                host.delete_allocation(heap, allocation, 0x37b99);
                return catch_factory_exception(heap, stack, record, call, host);
            }
        }
    };
    let loaded = match host.load_system(heap, stack, owner, mode, name, call.load) {
        Ok(loaded) => loaded,
        Err(SystemLoadError::Exception(record)) => {
            return catch_factory_exception(heap, stack, record, call, host)
        }
        Err(error) => return Err(error),
    };
    if loaded == 0 {
        host.factory_error(heap, call.load.rows.image.wrapping_add(0x3d970), 0x144b0);
    }
    Ok(if owner == 0 { 0 } else { owner.wrapping_add(8) })
}

#[cfg(test)]
mod tests;
