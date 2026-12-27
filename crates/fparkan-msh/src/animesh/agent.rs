//! Ownership boundary for the scene returned by LoadAgent.

/// Operations called by AniMesh.dll RVA 0x16a00.
pub trait AgentLoadHost {
    /// Uninitialized allocation returned by operator new.
    type Allocation;
    /// The one constructed scene owner.
    type Agent;

    /// Allocate the requested number of bytes.
    fn allocate_agent(&mut self, size: u32) -> Option<Self::Allocation>;

    /// AniMesh.dll RVA 0x1000. Consumes the allocation. If construction
    /// returns None, the host must release or retain that allocation itself.
    fn construct_1000(
        &mut self,
        allocation: Self::Allocation,
        owner: u32,
        argument: u32,
    ) -> Option<Self::Agent>;

    /// AniMesh.dll RVA 0x2ff0. Only the zero/nonzero result is tested here.
    fn load_2ff0(&mut self, agent: &mut Self::Agent, file: u32, name: u32) -> u32;

    /// Dispatch the scene's virtual slot +0x58 with the supplied flags.
    fn destroy_1190(&mut self, agent: Self::Agent, flags: u32);
}

/// The secondary interface at scene +0x130 keeps the single scene owner alive.
/// Dropping this wrapper does not dispatch the native virtual destructor.
#[must_use]
pub struct AgentInterface<A> {
    agent: A,
}

impl<A> AgentInterface<A> {
    /// The native offset of the returned interface within its owner.
    pub const OFFSET: u32 = 0x130;

    /// Borrow the scene behind the secondary interface.
    pub fn owner(&self) -> &A {
        &self.agent
    }

    /// Borrow the same scene mutably.
    pub fn owner_mut(&mut self) -> &mut A {
        &mut self.agent
    }

    /// Invoke the scene's virtual destruction path once through the same host
    /// that created the owner.
    pub fn destroy(self, host: &mut impl AgentLoadHost<Agent = A>, flags: u32) {
        host.destroy_1190(self.agent, flags);
    }
}

/// AniMesh.dll RVA 0x16a00, exported as LoadAgent.
///
/// The two input addresses are checked before allocation. A failed load
/// dispatches the virtual destructor with flag 1. A successful load returns
/// the secondary interface of the constructed scene.
pub fn load_agent_16a00<H: AgentLoadHost>(
    host: &mut H,
    file: u32,
    name: u32,
    owner: u32,
    argument: u32,
) -> Option<AgentInterface<H::Agent>> {
    if file == 0 || name == 0 {
        return None;
    }
    let allocation = host.allocate_agent(0x7bc)?;
    let mut agent = host.construct_1000(allocation, owner, argument)?;
    if host.load_2ff0(&mut agent, file, name) == 0 {
        host.destroy_1190(agent, 1);
        return None;
    }
    Some(AgentInterface { agent })
}

pub mod child_links;
pub mod destroy;
pub mod loader;
pub mod name_rows;

#[cfg(test)]
mod tests;
