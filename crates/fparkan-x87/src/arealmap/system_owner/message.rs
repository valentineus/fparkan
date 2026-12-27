use super::bounds::{system_bounds_message, SystemBoundsHost, SystemMessageCall};
use crate::ngi32::driver::Heap;
use crate::X87Stack;

/// Calls made by the System message handler while binding its outer scene.
pub trait SystemMessageHost {
    /// The scene's slot zero writes directly to `out`, including on failure.
    fn query_scene(
        &mut self,
        heap: &mut Heap,
        scene: u32,
        table: u32,
        id: u32,
        out: u32,
        site: u32,
    ) -> u32;
    fn get_world(&mut self, heap: &mut Heap, site: u32) -> u32;
    fn get_queue(&mut self, heap: &mut Heap, site: u32) -> u32;
    /// Preserve EAX if the native error handler returns.
    fn process_error(&mut self, heap: &mut Heap, message: u32, site: u32) -> u32;
}

/// An unsupported message branch or an exception continuing through the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemMessageError {
    Unported(u32),
    Exception([u32; 6]),
}

/// ArealMap.dll RVA 0x1fe00. Message 4 binds the scene when its argument is
/// zero and rebuilds bounds and heights when it is nonzero.
pub fn system_message_1fe00(
    heap: &mut Heap,
    stack: &mut X87Stack,
    system: u32,
    message: u32,
    argument: u32,
    call: SystemMessageCall,
    host: &mut (impl SystemMessageHost + SystemBoundsHost),
) -> Result<u32, SystemMessageError> {
    if message != 4 {
        return Err(SystemMessageError::Unported(0x1fe33));
    }
    if argument != 0 {
        return system_bounds_message(heap, stack, system, argument, call, host)
            .map_err(SystemMessageError::Exception);
    }
    let image = call.image;
    let scene = heap.word(system.wrapping_add(0xc), 0x1fe64);
    if scene == 0 {
        return Ok(host.process_error(heap, image.wrapping_add(0x3eea8), 0x1fe70));
    }
    let table = heap.word(scene, 0x1fe88);
    if host.query_scene(heap, scene, table, 0x18, system.wrapping_add(0x10), 0x1fe93) == 0 {
        return Ok(host.process_error(heap, image.wrapping_add(0x3eec8), 0x1fe70));
    }
    let world = host.get_world(heap, 0x1fea0);
    heap.set_word(system.wrapping_add(0x18), world, 0x1fea7);
    if world == 0 {
        return Ok(host.process_error(heap, image.wrapping_add(0x3eefc), 0x1fe70));
    }
    let queue = host.get_queue(heap, 0x1feb3);
    heap.set_word(system.wrapping_add(0x14), queue, 0x1feba);
    if queue == 0 {
        return Ok(host.process_error(heap, image.wrapping_add(0x3ef28), 0x1fe70));
    }
    Ok(queue)
}

/// ArealMap.dll RVA 0x2b0b0. Adjust the secondary interface to the owner.
pub fn system_secondary_message_2b0b0(
    heap: &mut Heap,
    stack: &mut X87Stack,
    secondary: u32,
    message: u32,
    argument: u32,
    call: SystemMessageCall,
    host: &mut (impl SystemMessageHost + SystemBoundsHost),
) -> Result<u32, SystemMessageError> {
    system_message_1fe00(
        heap,
        stack,
        secondary.wrapping_sub(4),
        message,
        argument,
        call,
        host,
    )
}

#[cfg(test)]
mod tests;
