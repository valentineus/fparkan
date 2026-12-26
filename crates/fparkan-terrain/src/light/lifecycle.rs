//! LightManager's component interface and its connection to the current CShade.

use super::{read, write, LightError, VTABLE};
use crate::shade_lights::ShadeLightHost;
use fparkan_x87::ngi32::driver::Heap;

/// The owner, GetShade singleton, and its virtual calls share one heap.
/// Each call may change that heap, so no heap borrow spans a callback.
pub trait LifecycleHost {
    fn heap(&mut self) -> &mut Heap;
    fn get_shade(&mut self) -> Result<u32, LightError>;
    fn register(&mut self, shade: u32, owner: u32) -> Result<u32, LightError>;
    fn unregister(&mut self, shade: u32, owner: u32) -> Result<u32, LightError>;
    fn delete(&mut self, address: u32, rva: u32) -> Result<(), LightError>;
}

/// Terrain.dll RVA 0x4c070, delegate to the parent or expose this interface.
pub fn query_4c070(
    host: &mut (impl ShadeLightHost + ?Sized),
    heap: &mut Heap,
    owner: u32,
    iid: u32,
    out: &mut u32,
) -> Result<u32, LightError> {
    let parent = read(heap, owner.wrapping_add(4), 0x4c070)?;
    if parent != 0 {
        return host.query_parent(heap, parent, iid, out);
    }
    if iid == 0 || iid == 0x0e {
        *out = owner;
        Ok(1)
    } else {
        Ok(0)
    }
}

/// Terrain.dll RVA 0x4c050, process the scene's activation event.
pub fn event_4c050(
    host: &mut impl LifecycleHost,
    owner: u32,
    event: u32,
    payload: u32,
    entry_eax: u32,
) -> Result<u32, LightError> {
    if event != 4 {
        return Ok(entry_eax);
    }
    if payload != 0 {
        return Ok(payload);
    }
    let shade = host.get_shade()?;
    if shade == 0 {
        return Err(LightError::Read {
            rva: 0x4c065,
            address: 0,
        });
    }
    host.register(shade, owner)
}

/// Terrain.dll RVA 0x4bfd0, unregister before freeing the current row block.
pub fn destroy_4bfd0(host: &mut impl LifecycleHost, owner: u32) -> Result<(), LightError> {
    write(host.heap(), owner, VTABLE, 0x4bfed)?;
    let shade = host.get_shade()?;
    if shade == 0 {
        return Err(LightError::Read {
            rva: 0x4c000,
            address: 0,
        });
    }
    host.unregister(shade, owner)?;
    let rows = read(host.heap(), owner.wrapping_add(0xc), 0x4c007)?;
    if rows != 0 {
        host.delete(rows, 0x4c00f)?;
    }
    Ok(())
}

/// Terrain.dll RVA 0x4c030, release the manager through its current table.
pub fn release_4c030(host: &mut impl LifecycleHost, owner: u32) -> Result<u32, LightError> {
    if owner != 0 {
        destroy_4bfd0(host, owner)?;
        host.delete(owner, 0x4c03d)?;
    }
    Ok(0)
}

#[cfg(test)]
mod tests;
