//! Control.dll RVA 0x11af0, release matching scene listener interfaces.

use fparkan_x87::X87Stack;

/// Scene access and listener calls made by Control.dll RVA 0x11af0.
///
/// The list token identifies the physical array captured at entry. Loading a
/// slot again must observe changes made by an earlier callback.
pub trait NodeCleanupHost {
    type List: Copy;
    type Listener: Copy;
    type Interface: Copy;
    type Error;

    fn scene_listener_list(
        &mut self,
        stack: &mut X87Stack,
    ) -> Result<(Self::List, u32), Self::Error>;
    fn load_listener(
        &mut self,
        list: Self::List,
        index: u32,
        stack: &mut X87Stack,
    ) -> Result<Self::Listener, Self::Error>;
    fn listener_ordinal(
        &mut self,
        listener: Self::Listener,
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error>;
    fn query_interface(
        &mut self,
        listener: Self::Listener,
        iid: u32,
        stack: &mut X87Stack,
    ) -> Result<Option<Self::Interface>, Self::Error>;
    fn release(
        &mut self,
        interface: Self::Interface,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
}

/// Control.dll RVA 0x11af0. Visit every captured slot in ascending order.
///
/// The matching listener is loaded again before querying interface 0x16.
/// A callback may change the slot or reenter this operation.
pub fn cleanup_11af0<H: NodeCleanupHost + ?Sized>(
    host: &mut H,
    stack: &mut X87Stack,
    ordinal: u32,
) -> Result<(), H::Error> {
    let (list, count) = host.scene_listener_list(stack)?;
    for index in 0..count {
        let listener = host.load_listener(list, index, stack)?;
        if host.listener_ordinal(listener, stack)? != ordinal {
            continue;
        }
        let listener = host.load_listener(list, index, stack)?;
        if let Some(interface) = host.query_interface(listener, 0x16, stack)? {
            host.release(interface, stack)?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "cleanup/tests.rs"]
mod tests;
