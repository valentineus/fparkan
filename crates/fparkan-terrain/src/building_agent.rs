//! Publication of a loaded agent's interfaces in the building constructor.

use fparkan_x87::ngi32::driver::Heap;

/// The arguments to Terrain.dll +0x4fe60 after a failed interface query.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AgentDiagnostic {
    pub site: u32,
    pub ecx: u32,
    pub edx: u32,
    pub argument: u32,
}

/// The two calls made while publishing the already loaded agent.
pub trait BuildingAgentCalls {
    type Error;

    /// Dispatch the freshly read virtual method. The destination is a field of
    /// the same building, and may be written even when EAX is zero.
    fn query(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        method: u32,
        iid: u32,
        destination: u32,
    ) -> Result<u32, Self::Error>;

    /// Execute the diagnostic boundary. A returning handler resumes the next
    /// query, while an error preserves all preceding writes.
    fn diagnostic_4fe60(
        &mut self,
        heap: &mut Heap,
        diagnostic: AgentDiagnostic,
    ) -> Result<(), Self::Error>;
}

#[derive(Debug, PartialEq, Eq)]
pub enum AgentPublicationError<E> {
    Call { site: u32, error: E },
    Access { site: u32, address: u32 },
}

fn read<E>(heap: &Heap, address: u32, site: u32) -> Result<u32, AgentPublicationError<E>> {
    let mut bytes = [0; 4];
    for byte in 0..4 {
        let at = address.wrapping_add(byte);
        if at == 0 || !heap.mapped(at) {
            return Err(AgentPublicationError::Access { site, address: at });
        }
        bytes[byte as usize] = heap.byte(at, site);
    }
    Ok(u32::from_le_bytes(bytes))
}

/// Terrain.dll +0x329c1 through +0x32b08. `agent` is the secondary interface
/// returned by LoadAgent, and `image` is the Terrain image base. The caller
/// supplies the actual virtual calls and diagnostic handler.
pub fn publish_agent_329c1<C: BuildingAgentCalls>(
    heap: &mut Heap,
    calls: &mut C,
    building: u32,
    agent: u32,
    image: u32,
) -> Result<(), AgentPublicationError<C::Error>> {
    let queries = [
        (6, 0x30, 0x329c3, 0x329d0, 0x329e5, 0x6c6f4),
        (0x18, 0x2c, 0x329ea, 0x329f7, 0x32a0c, 0x6c6dc),
        (0x0b, 0x24, 0x32a11, 0x32a1e, 0x32a33, 0x6c6c0),
        (0x0a, 0x28, 0x32a38, 0x32a45, 0x32a5a, 0x6c6a4),
        (0x0d, 0x20, 0x32a5f, 0x32a6c, 0x32a81, 0x6c684),
        (0x20, 0x38, 0x32a86, 0x32a93, 0x32aa8, 0x6c668),
        (0x202, 0x3c, 0x32aad, 0x32aba, 0x32acf, 0x6c648),
        (0x16, 0x40, 0x32ad4, 0x32ae1, 0x32af6, 0x6c628),
    ];
    for (iid, offset, load, invoke, diagnostic, argument) in queries {
        let table = read(heap, agent, load)?;
        let method = read(heap, table, invoke)?;
        let destination = building.wrapping_add(offset);
        let eax = calls
            .query(heap, agent, method, iid, destination)
            .map_err(|error| AgentPublicationError::Call {
                site: invoke,
                error,
            })?;
        if eax == 0 {
            calls
                .diagnostic_4fe60(
                    heap,
                    AgentDiagnostic {
                        site: diagnostic,
                        ecx: image.wrapping_add(0x6a3fc),
                        edx: image.wrapping_add(0x6c72c),
                        argument: image.wrapping_add(argument),
                    },
                )
                .map_err(|error| AgentPublicationError::Call {
                    site: diagnostic,
                    error,
                })?;
        }
    }
    for (offset, value, site) in [
        (0x34, agent, 0x32b02),
        (0x48, 0, 0x32b05),
        (0x44, 0, 0x32b08),
    ] {
        heap.try_store_u32(building.wrapping_add(offset), value)
            .map_err(|address| AgentPublicationError::Access { site, address })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
