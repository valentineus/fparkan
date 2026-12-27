//! Destruction of the scene owner created by LoadAgent.

use fparkan_x87::ngi32::driver::Heap;

#[derive(Debug, PartialEq, Eq)]
pub enum SecondaryReleaseError<E> {
    Access { site: u32, address: u32 },
    Call { site: u32, error: E },
}

fn read_release_word<E>(
    heap: &Heap,
    address: u32,
    site: u32,
) -> Result<u32, SecondaryReleaseError<E>> {
    let mut bytes = [0; 4];
    for (index, byte) in bytes.iter_mut().enumerate() {
        let at = address.wrapping_add(index as u32);
        if at == 0 || !heap.mapped(at) {
            return Err(SecondaryReleaseError::Access { site, address: at });
        }
        *byte = heap.byte(at, site);
    }
    Ok(u32::from_le_bytes(bytes))
}

/// AniMesh.dll +0x1300. Adjust the secondary interface to its owner and
/// dispatch the owner's current slot +0x58 with flag 1. The wrapper returns
/// zero after a successful call, regardless of the destructor's EAX.
///
/// # Errors
/// Reports an invalid read or a failure at the virtual call boundary.
pub fn release_secondary_1300<E>(
    heap: &mut Heap,
    secondary: u32,
    invoke: impl FnOnce(&mut Heap, u32, u32, u32, u32) -> Result<u32, E>,
) -> Result<u32, SecondaryReleaseError<E>> {
    let owner = secondary.wrapping_sub(0x130);
    if owner == 0 {
        return Ok(0);
    }
    let table = read_release_word(heap, owner, 0x130a)?;
    let method = read_release_word(heap, table.wrapping_add(0x58), 0x130e)?;
    invoke(heap, owner, table, method, 1).map_err(|error| SecondaryReleaseError::Call {
        site: 0x130e,
        error,
    })?;
    Ok(0)
}

/// Memory and virtual calls made by the AniMesh scene destructors.
pub trait AgentDestroyHost {
    type Agent;
    type Error;

    /// The original address of the scene, retained as the return value.
    fn object_address(&self, agent: &Self::Agent) -> u32;
    /// Read a word from the live owner.
    fn word(&mut self, agent: &Self::Agent, offset: u32) -> Result<u32, Self::Error>;
    /// Store the address of a table in AniMesh.dll at the given offset.
    fn set_vtable(
        &mut self,
        agent: &mut Self::Agent,
        offset: u32,
        table_rva: u32,
    ) -> Result<(), Self::Error>;
    /// Read a child pointer from the current array.
    fn child_word(&mut self, storage: u32, byte_offset: u32) -> Result<u32, Self::Error>;
    /// DeleteGameObject receives the child pointer, including null.
    fn delete_game_object(
        &mut self,
        agent: &mut Self::Agent,
        child: u32,
        flags: u32,
    ) -> Result<(), Self::Error>;
    /// Invoke the manager's virtual slot +4.
    fn destroy_interface(
        &mut self,
        agent: &mut Self::Agent,
        interface: u32,
    ) -> Result<(), Self::Error>;
    /// Invoke operator delete for an allocation. If this is the owner, the
    /// host must invalidate its backing and keep `Agent` only as an inert handle.
    fn delete_allocation(
        &mut self,
        agent: &mut Self::Agent,
        address: u32,
    ) -> Result<(), Self::Error>;
}

/// AniMesh.dll RVA 0x174a0. The child count is read once, the array pointer
/// is read again for each child after the preceding deletion.
pub fn delete_agent_children_174a0<H: AgentDestroyHost>(
    host: &mut H,
    agent: &mut H::Agent,
) -> Result<(), H::Error> {
    let mut index = host.word(agent, 0x14)?.wrapping_sub(1);
    while (index as i32) >= 0 {
        let storage = host.word(agent, 0x10)?;
        let child = host.child_word(storage, index.wrapping_mul(4))?;
        host.delete_game_object(agent, child, 1)?;
        index = index.wrapping_sub(1);
    }
    Ok(())
}

/// AniMesh.dll RVA 0x17480. The freed pointer remains in the object.
pub fn destroy_scene_base_17480<H: AgentDestroyHost>(
    host: &mut H,
    agent: &mut H::Agent,
) -> Result<(), H::Error> {
    host.set_vtable(agent, 0, 0x20d28)?;
    let storage = host.word(agent, 0x10)?;
    if storage != 0 {
        host.delete_allocation(agent, storage)?;
    }
    Ok(())
}

/// AniMesh.dll RVA 0x11b0. Each nullable slot is read immediately before
/// its virtual call, since the preceding call may change the owner.
pub fn destroy_agent_members_11b0<H: AgentDestroyHost>(
    host: &mut H,
    agent: &mut H::Agent,
) -> Result<(), H::Error> {
    host.set_vtable(agent, 0, 0x201d4)?;
    host.set_vtable(agent, 0x130, 0x201cc)?;
    host.set_vtable(agent, 0x134, 0x201c0)?;
    delete_agent_children_174a0(host, agent)?;
    for offset in [
        0x17c, 0x180, 0x178, 0x158, 0x15c, 0x14c, 0x140, 0x174, 0x150, 0x154, 0x184, 0x16c, 0x170,
        0x6f4,
    ] {
        let interface = host.word(agent, offset)?;
        if interface != 0 {
            host.destroy_interface(agent, interface)?;
        }
    }
    let names = host.word(agent, 0x6e4)?;
    host.set_vtable(agent, 0x6e0, 0x20230)?;
    if names != 0 {
        host.delete_allocation(agent, names)?;
    }
    destroy_scene_base_17480(host, agent)
}

/// AniMesh.dll RVA 0x1190. Bit zero of the low flag byte controls deletion
/// of the owner after its members. The return value is the original address as
/// a word, including after deletion. When bit zero is set, the caller must not
/// use the owner again.
pub fn destroy_agent_1190<H: AgentDestroyHost>(
    host: &mut H,
    agent: &mut H::Agent,
    flags: u32,
) -> Result<u32, H::Error> {
    let address = host.object_address(agent);
    destroy_agent_members_11b0(host, agent)?;
    if flags & 1 != 0 {
        host.delete_allocation(agent, address)?;
    }
    Ok(address)
}

#[cfg(test)]
mod tests;
