//! The AniMesh scene loader at RVA 0x2ff0 and its behaviour registration.

use super::name_rows::{
    resize_agent_name_rows_3ed0, AgentNameAllocator, AgentNameRows, NameRowsError,
};
use super::{
    destroy::{destroy_agent_1190, AgentDestroyHost},
    AgentLoadHost,
};

/// One live scene owner. The name backing is stored separately from its
/// 32-bit address in `words` and belongs to this same owner. The host maps
/// `names.storage` to the address at +0x6e4 and keeps its length and capacity
/// consistent with +0x6e8 and +0x6ec when it constructs the owner.
pub struct AgentLoadImage {
    /// Native DWORDs at offsets 0 through 0x7b8.
    pub words: [u32; 0x7bc / 4],
    /// The array at +0x6e0.
    pub names: AgentNameRows,
}

/// Storage below the native loader's stack pointer. Bytes after each copied
/// NUL are retained when the 0x4c-byte name record is copied.
pub struct AgentLoadFrame(pub [u8; 0xa8]);

/// Calls made by the loader. Offsets in `destination` refer to the same
/// owner supplied to `invoke`; selectors are passed in native EDX.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentLoadCall {
    OpenResource {
        file: u32,
        mode: u32,
    },
    ResourceIndex {
        resource: u32,
        name: u32,
    },
    ResourceEntry {
        resource: u32,
        index: u32,
        zero: u32,
    },
    ResourceBase {
        resource: u32,
    },
    ParentInterface {
        parent: u32,
        selector: u32,
    },
    ClassKind {
        interface: u32,
    },
    LoadMesh {
        entry: u32,
        suffix: u32,
        owner: u32,
    },
    Assign {
        object: u32,
        selector: u32,
        destination: u32,
    },
    LoadMaterial {
        first: u32,
        second: u32,
        owner: u32,
    },
    CreateLight {
        first: u32,
        second: u32,
        owner: u32,
    },
    LoadControl {
        names: [u32; 6],
        owner: u32,
        kind: u32,
    },
    Queue,
    QueueEnabled {
        queue: u32,
    },
    CreateCollisionObject {
        owner: u32,
        kind: u32,
    },
    Sound,
    CreateSound {
        sound: u32,
        first: u32,
        second: u32,
        owner: u32,
    },
    Release {
        object: u32,
    },
    CreateEffects {
        first: u32,
        second: u32,
        owner: u32,
    },
    CreateWizard {
        first: u32,
        second: u32,
        owner: u32,
    },
    CreateBehaviour {
        first: u32,
        second: u32,
        owner: u32,
    },
    BehaviourInterface {
        behaviour: u32,
        selector: u32,
    },
    BehaviourCount {
        interface: u32,
    },
    CreateHallway {
        first: u32,
        second: u32,
        owner: u32,
    },
    CreateMen {
        first: u32,
        second: u32,
        owner: u32,
    },
    CreateCollisionManager {
        owner: u32,
    },
}

/// The EAX value and, for calls with an output pointer, the value written
/// through that pointer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AgentLoadReply {
    pub eax: u32,
    pub output: u32,
}

/// Native resource, memory and virtual-call boundaries of the loader.
pub trait AgentLoaderHost: AgentNameAllocator {
    type Error;

    /// The 32-bit address of this same owner throughout loading and destruction.
    fn owner_address(&self, agent: &AgentLoadImage) -> u32;
    /// Address assigned to the current name backing, or zero for null.
    fn names_address(&self, names: &AgentNameRows) -> u32;
    /// Resolve a module-relative table or global address.
    fn image_address(&self, rva: u32) -> u32;
    /// Invoke a native boundary. Calls may change the owner and external memory.
    fn invoke(
        &mut self,
        agent: &mut AgentLoadImage,
        call: AgentLoadCall,
    ) -> Result<AgentLoadReply, Self::Error>;
    /// Read a byte or DWORD from external memory. `size` is 1 or 4.
    fn read(&mut self, address: u32, size: u32) -> Result<u32, Self::Error>;
    /// Write a DWORD into external memory.
    fn write(&mut self, address: u32, value: u32) -> Result<(), Self::Error>;
    /// Operator new and delete used by the auxiliary behaviour owner.
    fn allocate(&mut self, size: u32) -> Result<u32, Self::Error>;
    fn release(&mut self, address: u32) -> Result<(), Self::Error>;
}

/// Construction and fault handling for a scene using the loader and destructor.
/// Construction must retain the allocated owner without copying it. The host's
/// `delete_allocation` releases the guest address. The pipeline drops the Box
/// when bit zero is set and transfers it to `retain_destroyed` when clear.
pub trait AgentSceneHost:
    AgentLoaderHost + AgentDestroyHost<Agent = AgentLoadImage, Error = <Self as AgentLoaderHost>::Error>
{
    type Allocation;

    fn allocate_owner(&mut self, size: u32) -> Option<Self::Allocation>;
    /// Construct in the allocation returned by `allocate_owner`.
    fn construct_owner_1000(
        &mut self,
        allocation: Self::Allocation,
        owner: u32,
        argument: u32,
    ) -> Option<Box<AgentLoadImage>>;
    /// Supply the native caller's stack bytes used by +0x2ff0.
    fn load_frame(&mut self) -> AgentLoadFrame;
    /// Propagate a native fault without converting it into a zero return.
    fn raise_fault(&mut self, error: AgentLoadError<<Self as AgentLoaderHost>::Error>) -> !;
    /// Preserve the allocation when the deleting flag is clear.
    fn retain_destroyed(&mut self, agent: Box<AgentLoadImage>);
}

/// Connect LoadAgent to the same owner used by the loader and destructor.
pub struct AgentScenePipeline<'a, H: AgentSceneHost> {
    host: &'a mut H,
}

impl<'a, H: AgentSceneHost> AgentScenePipeline<'a, H> {
    pub fn new(host: &'a mut H) -> Self {
        Self { host }
    }
}

impl<H: AgentSceneHost> AgentLoadHost for AgentScenePipeline<'_, H> {
    type Allocation = H::Allocation;
    type Agent = Box<AgentLoadImage>;

    fn allocate_agent(&mut self, size: u32) -> Option<Self::Allocation> {
        self.host.allocate_owner(size)
    }

    fn construct_1000(
        &mut self,
        allocation: Self::Allocation,
        owner: u32,
        argument: u32,
    ) -> Option<Self::Agent> {
        self.host.construct_owner_1000(allocation, owner, argument)
    }

    fn load_2ff0(&mut self, agent: &mut Self::Agent, file: u32, name: u32) -> u32 {
        let mut frame = self.host.load_frame();
        match load_scene_2ff0(self.host, agent, file, name, &mut frame) {
            Ok(result) => result,
            Err(error) => self.host.raise_fault(error),
        }
    }

    fn destroy_1190(&mut self, mut agent: Self::Agent, flags: u32) {
        if let Err(error) = destroy_agent_1190(self.host, &mut agent, flags) {
            self.host.raise_fault(AgentLoadError::Host(error));
        }
        if flags & 1 == 0 {
            self.host.retain_destroyed(agent);
        }
    }
}

/// A native fault or an input that leaves the modelled stack or name backing.
#[derive(Debug, PartialEq, Eq)]
pub enum AgentLoadError<E> {
    Host(E),
    FrameAccess(u32),
    Names(NameRowsError),
    NameRow { index: u32, address: u32 },
}

fn invoke<H: AgentLoaderHost>(
    host: &mut H,
    agent: &mut AgentLoadImage,
    call: AgentLoadCall,
) -> Result<AgentLoadReply, AgentLoadError<H::Error>> {
    host.invoke(agent, call).map_err(AgentLoadError::Host)
}

fn read_frame<E>(frame: &AgentLoadFrame, offset: u32, size: u32) -> Result<u32, AgentLoadError<E>> {
    let start = offset as usize;
    let bytes = frame
        .0
        .get(start..start.saturating_add(size as usize))
        .ok_or(AgentLoadError::FrameAccess(offset))?;
    Ok(bytes
        .iter()
        .enumerate()
        .fold(0, |value, (i, byte)| value | (u32::from(*byte) << (i * 8))))
}

fn write_frame<E>(
    frame: &mut AgentLoadFrame,
    offset: u32,
    size: u32,
    value: u32,
) -> Result<(), AgentLoadError<E>> {
    let start = offset as usize;
    let bytes = frame
        .0
        .get_mut(start..start.saturating_add(size as usize))
        .ok_or(AgentLoadError::FrameAccess(offset))?;
    bytes.copy_from_slice(&value.to_le_bytes()[..size as usize]);
    Ok(())
}

// SCASB followed by MOVSD and MOVSB. A frame source is read again after
// every store, preserving the native overlap order.
fn copy_string<H: AgentLoaderHost>(
    host: &mut H,
    frame: &mut AgentLoadFrame,
    source: Option<(bool, u32)>,
    destination: u32,
) -> Result<(), AgentLoadError<H::Error>> {
    let Some((local, source)) = source else {
        return write_frame(frame, destination, 1, 0);
    };
    let mut length = 0_u32;
    loop {
        let address = source.wrapping_add(length);
        let byte = if local {
            read_frame(frame, address, 1)?
        } else {
            host.read(address, 1).map_err(AgentLoadError::Host)?
        };
        length = length.wrapping_add(1);
        if byte == 0 || length == u32::MAX {
            break;
        }
    }
    let mut offset = 0_u32;
    while length.wrapping_sub(offset) >= 4 {
        let address = source.wrapping_add(offset);
        let value = if local {
            read_frame(frame, address, 4)?
        } else {
            host.read(address, 4).map_err(AgentLoadError::Host)?
        };
        write_frame(frame, destination.wrapping_add(offset), 4, value)?;
        offset = offset.wrapping_add(4);
    }
    while offset < length {
        let address = source.wrapping_add(offset);
        let value = if local {
            read_frame(frame, address, 1)?
        } else {
            host.read(address, 1).map_err(AgentLoadError::Host)?
        };
        write_frame(frame, destination.wrapping_add(offset), 1, value)?;
        offset = offset.wrapping_add(1);
    }
    Ok(())
}

fn append_4990<H: AgentLoaderHost>(
    host: &mut H,
    helper: u32,
    slot: u32,
    value: u32,
) -> Result<(), AgentLoadError<H::Error>> {
    let length = host
        .read(helper.wrapping_add(slot + 4), 4)
        .map_err(AgentLoadError::Host)?;
    let capacity = host
        .read(helper.wrapping_add(slot + 8), 4)
        .map_err(AgentLoadError::Host)?;
    let requested = length.wrapping_add(2);
    if capacity < requested {
        let fresh = host
            .allocate(requested.wrapping_mul(4))
            .map_err(AgentLoadError::Host)?;
        if fresh != 0 {
            let count = host
                .read(helper.wrapping_add(slot + 4), 4)
                .map_err(AgentLoadError::Host)?;
            if count != 0 {
                let old = host
                    .read(helper.wrapping_add(slot), 4)
                    .map_err(AgentLoadError::Host)?;
                for i in 0..count {
                    let delta = i.wrapping_mul(4);
                    let word = host
                        .read(old.wrapping_add(delta), 4)
                        .map_err(AgentLoadError::Host)?;
                    host.write(fresh.wrapping_add(delta), word)
                        .map_err(AgentLoadError::Host)?;
                }
            }
            let old = host
                .read(helper.wrapping_add(slot), 4)
                .map_err(AgentLoadError::Host)?;
            if old != 0 {
                host.release(old).map_err(AgentLoadError::Host)?;
            }
            host.write(helper.wrapping_add(slot + 8), requested)
                .map_err(AgentLoadError::Host)?;
            host.write(helper.wrapping_add(slot), fresh)
                .map_err(AgentLoadError::Host)?;
        }
    }
    let storage = host
        .read(helper.wrapping_add(slot), 4)
        .map_err(AgentLoadError::Host)?;
    host.write(helper.wrapping_add(slot + 4), length.wrapping_add(1))
        .map_err(AgentLoadError::Host)?;
    host.write(storage.wrapping_add(length.wrapping_mul(4)), value)
        .map_err(AgentLoadError::Host)
}

/// AniMesh.dll RVA 0x4990. The interface returned by selector 7 is stored
/// repeatedly in the first array. The second array stores the indices.
pub fn register_behaviour_4990<H: AgentLoaderHost>(
    host: &mut H,
    agent: &mut AgentLoadImage,
    helper: u32,
    behaviour: u32,
) -> Result<(), AgentLoadError<H::Error>> {
    let reply = invoke(
        host,
        agent,
        AgentLoadCall::BehaviourInterface {
            behaviour,
            selector: 7,
        },
    )?;
    if reply.eax == 0 {
        return Ok(());
    }
    let count = invoke(
        host,
        agent,
        AgentLoadCall::BehaviourCount {
            interface: reply.output,
        },
    )?
    .eax;
    for index in 0..count {
        append_4990(host, helper, 8, reply.output)?;
        append_4990(host, helper, 0x18, index)?;
    }
    Ok(())
}

fn assign<H: AgentLoaderHost>(
    host: &mut H,
    agent: &mut AgentLoadImage,
    object: u32,
    selector: u32,
    destination: u32,
) -> Result<(), AgentLoadError<H::Error>> {
    invoke(
        host,
        agent,
        AgentLoadCall::Assign {
            object,
            selector,
            destination,
        },
    )?;
    Ok(())
}

fn attach_behaviour<H: AgentLoaderHost>(
    host: &mut H,
    agent: &mut AgentLoadImage,
    behaviour: u32,
) -> Result<(), AgentLoadError<H::Error>> {
    assign(host, agent, behaviour, 0x10, 0x17c)?;
    assign(host, agent, behaviour, 0x26, 0x190)?;
    let helper = agent.words[0x6f4 / 4];
    if helper != 0 {
        register_behaviour_4990(host, agent, helper, behaviour)?;
    }
    Ok(())
}

/// AniMesh.dll RVA 0x2ff0. Returns 1 after the resource release. Native
/// callees own their effects on the same scene, including partial acquisition.
pub fn load_scene_2ff0<H: AgentLoaderHost>(
    host: &mut H,
    agent: &mut AgentLoadImage,
    file: u32,
    name: u32,
    frame: &mut AgentLoadFrame,
) -> Result<u32, AgentLoadError<H::Error>> {
    use AgentLoadCall as C;
    let resource = invoke(host, agent, C::OpenResource { file, mode: 4 })?.eax;
    let index = invoke(host, agent, C::ResourceIndex { resource, name })?.eax;
    let entry = invoke(
        host,
        agent,
        C::ResourceEntry {
            resource,
            index,
            zero: 0,
        },
    )?
    .eax;
    let base = invoke(host, agent, C::ResourceBase { resource })?.eax;
    let header = base.wrapping_add(index.wrapping_mul(0x40));

    copy_string(host, frame, (file != 0).then_some((false, file)), 0x1c)?;
    copy_string(host, frame, (name != 0).then_some((false, name)), 0x3c)?;
    copy_string(host, frame, Some((true, 0x1c)), 0x5c)?;
    copy_string(host, frame, Some((true, 0x3c)), 0x7c)?;
    let name_index = agent.words[0x6e8 / 4];
    write_frame(frame, 0x9c, 4, u32::MAX)?;
    write_frame(frame, 0xa0, 4, u32::MAX)?;
    write_frame(frame, 0xa4, 4, 0)?;
    agent.names.length = name_index;
    agent.names.capacity = agent.words[0x6ec / 4];
    resize_agent_name_rows_3ed0(&mut agent.names, name_index.wrapping_add(1) as i32, host)
        .map_err(AgentLoadError::Names)?;
    agent.words[0x6e4 / 4] = host.names_address(&agent.names);
    agent.words[0x6e8 / 4] = agent.names.length;
    agent.words[0x6ec / 4] = agent.names.capacity;
    let address = agent.words[0x6e4 / 4].wrapping_add(name_index.wrapping_mul(0x4c));
    let offset = name_index.wrapping_mul(0x4c) as usize;
    let row = agent
        .names
        .storage
        .as_mut()
        .and_then(|bytes| bytes.get_mut(offset..offset.saturating_add(0x4c)))
        .ok_or(AgentLoadError::NameRow {
            index: name_index,
            address,
        })?;
    row.copy_from_slice(&frame.0[0x5c..0xa8]);

    let parent = agent.words[1];
    let owner = if parent == 0 {
        host.owner_address(agent)
    } else {
        parent
    };
    if parent == 0 {
        let magic = host.read(header, 4).map_err(AgentLoadError::Host)?;
        let kind = match magic {
            0x554c_5442 => Some(4),
            0x4c4c_5542 => Some(9),
            0x534e_5057 => Some(2),
            0x5441_5453 => Some(10),
            _ => None,
        };
        if let Some(kind) = kind {
            agent.words[0x6d8 / 4] = kind;
        }
    } else {
        let query = invoke(
            host,
            agent,
            C::ParentInterface {
                parent,
                selector: 6,
            },
        )?;
        if query.eax != 0 {
            agent.words[0x6d8 / 4] = invoke(
                host,
                agent,
                C::ClassKind {
                    interface: query.output,
                },
            )?
            .eax;
        }
    }
    if matches!(agent.words[0x6d8 / 4], 4 | 3 | 10) {
        let helper = host.allocate(0x24).map_err(AgentLoadError::Host)?;
        if helper != 0 {
            for (offset, value) in [
                (8, 0),
                (0xc, 0),
                (0x10, 0),
                (4, host.image_address(0x20328)),
                (0x18, 0),
                (0x1c, 0),
                (0x20, 0),
                (0x14, host.image_address(0x20324)),
                (0, host.image_address(0x202f8)),
            ] {
                host.write(helper.wrapping_add(offset), value)
                    .map_err(AgentLoadError::Host)?;
            }
        }
        agent.words[0x6f4 / 4] = helper;
    }
    let mesh = invoke(
        host,
        agent,
        C::LoadMesh {
            entry,
            suffix: entry.wrapping_add(0x20),
            owner,
        },
    )?
    .eax;
    for (selector, destination) in [
        (0xb, 0x13c),
        (0x18, 0x140),
        (0x20, 0x144),
        (0x25, 0x148),
        (0x26, 0x188),
    ] {
        assign(host, agent, mesh, selector, destination)?;
    }
    agent.words[0x14c / 4] = invoke(
        host,
        agent,
        C::LoadMaterial {
            first: entry.wrapping_add(0x40),
            second: entry.wrapping_add(0x60),
            owner,
        },
    )?
    .eax;
    agent.words[0x150 / 4] = invoke(
        host,
        agent,
        C::CreateLight {
            first: 0,
            second: 0,
            owner,
        },
    )?
    .eax;
    let names = [0x100, 0x120, 0xc0, 0xe0, 0x80, 0xa0].map(|n| entry.wrapping_add(n));
    let control = invoke(
        host,
        agent,
        C::LoadControl {
            names,
            owner,
            kind: agent.words[0x6d8 / 4],
        },
    )?
    .eax;
    for (selector, destination) in [
        (0xa, 0x158),
        (0x16, 0x160),
        (0x202, 0x164),
        (0x204, 0x168),
        (0x26, 0x18c),
    ] {
        assign(host, agent, control, selector, destination)?;
    }
    let helper = agent.words[0x6f4 / 4];
    if helper != 0 {
        register_behaviour_4990(host, agent, helper, control)?;
    }
    let queue = invoke(host, agent, C::Queue)?.eax;
    if invoke(host, agent, C::QueueEnabled { queue })?.eax != 0 {
        let collision = invoke(
            host,
            agent,
            C::CreateCollisionObject {
                owner,
                kind: agent.words[0x6d8 / 4],
            },
        )?
        .eax;
        assign(host, agent, collision, 0x28, 0x170)?;
        let sound = invoke(host, agent, C::Sound)?.eax;
        if sound != 0 {
            agent.words[0x154 / 4] = invoke(
                host,
                agent,
                C::CreateSound {
                    sound,
                    first: 0,
                    second: 0,
                    owner,
                },
            )?
            .eax;
            invoke(host, agent, C::Release { object: sound })?;
        }
        let effects = invoke(
            host,
            agent,
            C::CreateEffects {
                first: 0,
                second: 0,
                owner,
            },
        )?
        .eax;
        assign(host, agent, effects, 0x13, 0x174)?;
        let kind = agent.words[0x6d8 / 4];
        if kind == 3 || kind == 4 {
            let wizard = invoke(
                host,
                agent,
                C::CreateWizard {
                    first: 0,
                    second: 0,
                    owner,
                },
            )?
            .eax;
            assign(host, agent, wizard, 0x201, 0x178)?;
            assign(host, agent, wizard, 0x26, 0x194)?;
            let (first, second) = if kind == 3 {
                (0, 0)
            } else {
                (entry.wrapping_add(0x140), entry.wrapping_add(0x160))
            };
            let behaviour = invoke(
                host,
                agent,
                C::CreateBehaviour {
                    first,
                    second,
                    owner,
                },
            )?
            .eax;
            attach_behaviour(host, agent, behaviour)?;
            if kind == 3 {
                let hallway = invoke(
                    host,
                    agent,
                    C::CreateHallway {
                        first: entry,
                        second: entry.wrapping_add(0x20),
                        owner,
                    },
                )?
                .eax;
                assign(host, agent, hallway, 0x303, 0x180)?;
            }
            let (first, second) = if kind == 3 {
                let global = host.image_address(0x256e4);
                (global, global)
            } else {
                (entry.wrapping_add(0x180), entry.wrapping_add(0x1a0))
            };
            let men = invoke(
                host,
                agent,
                C::CreateMen {
                    first,
                    second,
                    owner,
                },
            )?
            .eax;
            assign(host, agent, men, 0x19, 0x184)?;
            if kind == 3 {
                let collision = invoke(host, agent, C::CreateCollisionManager { owner })?.eax;
                assign(host, agent, collision, 0x203, 0x16c)?;
            }
        }
    }
    invoke(host, agent, C::Release { object: resource })?;
    for (source, destination) in [
        (0x13c, 0x1c4),
        (0x140, 0x1f8),
        (0x144, 0x218),
        (0x148, 0x22c),
        (0x14c, 0x1cc),
        (0x150, 0x1d0),
        (0x154, 0x27c),
        (0x158, 0x1c0),
        (0x15c, 0x23c),
        (0x160, 0x1f0),
        (0x164, 0x320),
        (0x168, 0x328),
        (0x16c, 0x324),
        (0x170, 0x238),
        (0x174, 0x1e4),
        (0x178, 0x31c),
        (0x17c, 0x1d8),
        (0x180, 0x3e4),
        (0x184, 0x1fc),
        (0x6f4, 0x1b4),
    ] {
        agent.words[destination / 4] = agent.words[source / 4];
    }
    Ok(1)
}

#[cfg(test)]
mod control_link;

#[cfg(test)]
mod hallway_link;

#[cfg(test)]
mod tests;
