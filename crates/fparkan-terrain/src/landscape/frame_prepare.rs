//! The initialization and interface prepass of the landscape frame.

use crate::light::{read, write, LightError};
use fparkan_x87::ngi32::driver::Heap;

/// The two paths leaving the prefix of Terrain.dll 0x11340.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FramePrepared {
    /// The guard was nonzero. This is the original EAX, unchanged.
    AlreadyActive(u32),
    /// Continue at 0x113e1 with the two saved stack values.
    Select { flag_40: u32, clear_9: u32 },
}

/// Calls through the resolved live interface slots in the prepass. Each call
/// may change the heap, including the receiver's list and count.
pub trait FrameHost {
    fn heap(&mut self) -> &mut Heap;

    fn query(
        &mut self,
        receiver: u32,
        method: u32,
        iid: u32,
        out: &mut u32,
    ) -> Result<u32, LightError>;

    #[allow(clippy::too_many_arguments)]
    fn prepass(
        &mut self,
        receiver: u32,
        method: u32,
        argument: u32,
        flags: u32,
        last: u32,
    ) -> Result<u32, LightError>;
}

/// Terrain.dll RVA 0x11340 through 0x113dd. `out` is the reused QI stack word,
/// including its value on entry. A successful query alone permits reading it.
/// The caller continues with 0x113e1 only for `Select`.
pub fn prepare_11340(
    host: &mut impl FrameHost,
    receiver: u32,
    argument: u32,
    flags: u32,
    last: u32,
    out: &mut u32,
) -> Result<FramePrepared, LightError> {
    let guard = read(host.heap(), receiver.wrapping_add(0x7ae8), 0x1134e)?;
    if guard != 0 {
        return Ok(FramePrepared::AlreadyActive(guard));
    }

    let flag_40 = flags & 0x40;
    write(host.heap(), receiver.wrapping_add(0x7ae8), 1, 0x11372)?;
    if flag_40 == 0 {
        let mut count = read(host.heap(), receiver.wrapping_add(0x7a40), 0x11382)?;
        let mut index = 0u32;
        while (index as i32) < (count as i32) {
            let list = read(host.heap(), receiver.wrapping_add(0x7a3c), 0x1138e)?;
            let item = read(
                host.heap(),
                list.wrapping_add(index.wrapping_mul(4)),
                0x1139e,
            )?;
            let table = read(host.heap(), item, 0x113a1)?;
            let method = read(host.heap(), table, 0x113a3)?;
            if host.query(item, method, 0x18, out)? != 0 {
                let selected = *out;
                let table = read(host.heap(), selected, 0x113b6)?;
                let method = read(host.heap(), table.wrapping_add(0x2c), 0x113ba)?;
                host.prepass(selected, method, argument, flags, last)?;
            }
            count = read(host.heap(), receiver.wrapping_add(0x7a40), 0x113bd)?;
            index = index.wrapping_add(1);
        }
    }
    write(host.heap(), receiver.wrapping_add(0x7b50), 0, 0x113d5)?;
    Ok(FramePrepared::Select {
        flag_40,
        clear_9: u32::from(flags & 9 == 0),
    })
}

/// Terrain.dll RVA 0x16620. Adjust only the first stack argument.
pub fn prepare_16620(
    host: &mut impl FrameHost,
    secondary: u32,
    argument: u32,
    flags: u32,
    last: u32,
    out: &mut u32,
) -> Result<FramePrepared, LightError> {
    prepare_11340(host, secondary.wrapping_sub(4), argument, flags, last, out)
}

#[cfg(test)]
mod tests;
