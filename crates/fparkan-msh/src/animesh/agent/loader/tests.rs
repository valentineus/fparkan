use super::super::destroy::AgentDestroyHost;
use super::*;
use proptest::prelude::*;
use std::process::Command;

mod building_release_dispatch;
mod manual_link;

#[test]
fn loaded_agent_primary_removes_a_child_from_the_same_owner() {
    use crate::animesh::agent::{load_agent_16a00, loader::AgentScenePipeline};

    let mut input = [0; 18];
    input[0] = 0x554c5442;
    input[12] = 0x12345678;
    input[13] = 3;
    input[14] = 3;
    input[17] = u32::MAX;
    let mut host = Host::new(input);
    let mut agent = {
        let mut pipeline = AgentScenePipeline::new(&mut host);
        load_agent_16a00(&mut pipeline, FILE, NAME, 0, 0).unwrap()
    };
    host.check_owner(agent.owner());
    let address = &**agent.owner() as *const AgentLoadImage;
    let kind = agent.owner().words[0x6d8 / 4];
    crate::animesh::scene::links::tests::remove_loaded_agent(agent.owner_mut());
    assert_eq!(&**agent.owner() as *const AgentLoadImage, address);
    assert_eq!(agent.owner().words[0x6d8 / 4], kind);
    host.check_owner(agent.owner());
}

const OWNER: u32 = 0x6000_0000;
const ENTRY: u32 = 0x4000_0000;
const HEADER: u32 = 0x4100_0040;
const FILE: u32 = 0x5000_0000;
const NAME: u32 = 0x5000_0100;
const BLOCK: u32 = 0x3000_0000;
const BLOCK_BYTES: usize = 1024;
const BLOCKS: usize = 16;
const EVENTS: usize = 128;
const REQUEST: usize = 18 * 4;
const RESPONSE: usize = (2 + EVENTS * 12 + 0x7bc / 4 + 1 + BLOCKS * BLOCK_BYTES / 4) * 4;
const RESOURCE: u32 = 1;
const PARENT: u32 = 2;
const CLASS: u32 = 3;
const MESH: u32 = 4;
const CONTROL: u32 = 5;
const QUEUE: u32 = 6;
const COLLISION: u32 = 7;
const SOUND: u32 = 8;
const EFFECTS: u32 = 9;
const WIZARD: u32 = 10;
const BEHAVIOUR: u32 = 11;
const HALLWAY: u32 = 12;
const MEN: u32 = 13;
const COLLISION_MANAGER: u32 = 14;
const CONTROL_INTERFACE: u32 = 15;
const BEHAVIOUR_INTERFACE: u32 = 16;

fn object(id: u32) -> u32 {
    0x7000_0000 + id * 4
}
fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}
fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
fn block_bytes(seed: u32, index: usize) -> Vec<u8> {
    (0..BLOCK_BYTES)
        .map(|i| {
            (seed
                .wrapping_add((index as u32).wrapping_mul(0x13579))
                .wrapping_add((i as u32).wrapping_mul(73))
                ^ (i as u32 >> 3)) as u8
        })
        .collect()
}
fn packet(input: [u32; 18]) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, value) in input.into_iter().enumerate() {
        put(&mut bytes, i * 4, value);
    }
    bytes
}

struct Host {
    input: [u32; 18],
    events: Vec<[u32; 12]>,
    blocks: Vec<Vec<u8>>,
    name_pointers: Vec<(usize, usize)>,
    owner_pointer: Option<usize>,
    retained: Option<Box<AgentLoadImage>>,
    fault_on_control: bool,
}
impl Host {
    fn new(input: [u32; 18]) -> Self {
        Self {
            input,
            events: Vec::new(),
            blocks: Vec::new(),
            name_pointers: Vec::new(),
            owner_pointer: None,
            retained: None,
            fault_on_control: false,
        }
    }
    fn check_owner(&self, agent: &AgentLoadImage) {
        if let Some(expected) = self.owner_pointer {
            assert_eq!(agent as *const AgentLoadImage as usize, expected);
        }
    }
    fn event(&mut self, kind: u32, args: &[u32], eax: u32, output: u32) {
        let mut event = [0; 12];
        event[0] = kind;
        event[1..1 + args.len()].copy_from_slice(args);
        event[10] = eax;
        event[11] = output;
        self.events.push(event);
    }
    fn block(&mut self, size: u32) -> u32 {
        if self.blocks.len() == BLOCKS
            || size as usize > BLOCK_BYTES
            || (size == 0x24 && self.input[7] != 0)
        {
            self.event(26, &[size], 0, 0);
            return 0;
        }
        let i = self.blocks.len();
        self.blocks.push(block_bytes(self.input[12], i));
        let address = BLOCK + i as u32 * 0x1000;
        self.event(26, &[size], address, 0);
        address
    }
    fn take_name(&mut self, index: usize) -> Vec<u8> {
        let storage = self.blocks[index].clone();
        self.name_pointers.push((storage.as_ptr() as usize, index));
        storage
    }
    fn name_index(&self, storage: &[u8]) -> usize {
        self.name_pointers
            .iter()
            .find(|(p, _)| *p == storage.as_ptr() as usize)
            .unwrap()
            .1
    }
    fn block_index(address: u32) -> Result<(usize, usize), &'static str> {
        let offset = address.checked_sub(BLOCK).ok_or("not a block")? as usize;
        let index = offset / 0x1000;
        let offset = offset % 0x1000;
        if index >= BLOCKS || offset >= BLOCK_BYTES {
            return Err("outside block");
        }
        Ok((index, offset))
    }
}
impl AgentNameAllocator for Host {
    fn allocate_names(&mut self, size: u32) -> Option<Vec<u8>> {
        let address = self.block(size);
        if address == 0 {
            return None;
        }
        let (index, _) = Self::block_index(address).unwrap();
        Some(self.take_name(index))
    }
    fn release_names(&mut self, storage: Vec<u8>) {
        let index = self.name_index(&storage);
        self.blocks[index] = storage;
        self.event(27, &[BLOCK + index as u32 * 0x1000], 0, 0);
    }
}
impl AgentLoaderHost for Host {
    type Error = &'static str;
    fn owner_address(&self, _: &AgentLoadImage) -> u32 {
        OWNER
    }
    fn names_address(&self, names: &AgentNameRows) -> u32 {
        names.storage.as_ref().map_or(0, |storage| {
            BLOCK + self.name_index(storage) as u32 * 0x1000
        })
    }
    fn image_address(&self, rva: u32) -> u32 {
        0x1000_0000 + rva
    }
    fn invoke(
        &mut self,
        agent: &mut AgentLoadImage,
        call: AgentLoadCall,
    ) -> Result<AgentLoadReply, &'static str> {
        self.check_owner(agent);
        if self.fault_on_control && matches!(call, AgentLoadCall::LoadControl { .. }) {
            self.event(90, &[], 0, 0);
            return Err("control fault");
        }
        use AgentLoadCall as C;
        let (kind, args, eax, output): (u32, Vec<u32>, u32, u32) = match call {
            C::OpenResource { file, mode } => (1, vec![file, mode], object(RESOURCE), 0),
            C::ResourceIndex { resource, name } => (2, vec![resource, name], 1, 0),
            C::ResourceEntry {
                resource,
                index,
                zero,
            } => (3, vec![resource, index, zero], ENTRY, 0),
            C::ResourceBase { resource } => (4, vec![resource], 0x4100_0000, 0),
            C::ParentInterface { parent, selector } => {
                let result = self.input[3];
                (
                    5,
                    vec![parent, selector],
                    result,
                    if result != 0 { object(CLASS) } else { 0 },
                )
            }
            C::ClassKind { interface } => (6, vec![interface], self.input[4], 0),
            C::LoadMesh {
                entry,
                suffix,
                owner,
            } => (7, vec![entry, suffix, owner], object(MESH), 0),
            C::Assign {
                object: target,
                selector,
                destination,
            } => {
                agent.words[(destination / 4) as usize] = target ^ selector;
                if target == object(EFFECTS) && selector == 0x13 && self.input[17] != u32::MAX {
                    agent.words[0x6d8 / 4] = self.input[17];
                }
                (8, vec![target, selector, destination], 0, 0)
            }
            C::LoadMaterial {
                first,
                second,
                owner,
            } => (9, vec![first, second, owner], 0x7100_0000, 0),
            C::CreateLight {
                first,
                second,
                owner,
            } => (10, vec![first, second, owner], 0x7100_0004, 0),
            C::LoadControl { names, owner, kind } => {
                let mut args = names.to_vec();
                args.extend([owner, kind]);
                (12, args, object(CONTROL), 0)
            }
            C::Queue => (13, vec![], object(QUEUE), 0),
            C::QueueEnabled { queue } => (11, vec![queue], self.input[5], 0),
            C::CreateCollisionObject { owner, kind } => {
                (16, vec![owner, kind], object(COLLISION), 0)
            }
            C::Sound => (
                17,
                vec![],
                if self.input[6] != 0 { object(SOUND) } else { 0 },
                0,
            ),
            C::CreateSound {
                sound,
                first,
                second,
                owner,
            } => (14, vec![sound, first, second, owner], object(SOUND), 0),
            C::Release { object: target } => {
                if target == object(RESOURCE) {
                    agent.words[0x13c / 4] ^= 0x1234;
                }
                (15, vec![target], 0, 0)
            }
            C::CreateEffects {
                first,
                second,
                owner,
            } => (18, vec![first, second, owner], object(EFFECTS), 0),
            C::CreateWizard {
                first,
                second,
                owner,
            } => (19, vec![first, second, owner], object(WIZARD), 0),
            C::CreateBehaviour {
                first,
                second,
                owner,
            } => (22, vec![first, second, owner], object(BEHAVIOUR), 0),
            C::BehaviourInterface {
                behaviour,
                selector,
            } => {
                let (result, iface) = if behaviour == object(CONTROL) {
                    (self.input[8], CONTROL_INTERFACE)
                } else {
                    (self.input[10], BEHAVIOUR_INTERFACE)
                };
                (
                    20,
                    vec![behaviour, selector],
                    result,
                    if result != 0 { object(iface) } else { 0 },
                )
            }
            C::BehaviourCount { interface } => {
                let count = if interface == object(CONTROL_INTERFACE) {
                    self.input[9]
                } else {
                    self.input[11]
                };
                (21, vec![interface], count, 0)
            }
            C::CreateHallway {
                first,
                second,
                owner,
            } => (23, vec![first, second, owner], object(HALLWAY), 0),
            C::CreateMen {
                first,
                second,
                owner,
            } => (24, vec![first, second, owner], object(MEN), 0),
            C::CreateCollisionManager { owner } => (25, vec![owner], object(COLLISION_MANAGER), 0),
        };
        self.event(kind, &args, eax, output);
        Ok(AgentLoadReply { eax, output })
    }
    fn read(&mut self, address: u32, size: u32) -> Result<u32, &'static str> {
        if address == HEADER && size == 4 {
            return Ok(self.input[0]);
        }
        for (base, length, first) in [(FILE, self.input[13], b'a'), (NAME, self.input[14], b'A')] {
            if let Some(offset) = address.checked_sub(base).filter(|&offset| offset < 0x100) {
                let mut result = 0;
                for i in 0..size {
                    let index = offset + i;
                    let byte = if index == length {
                        0
                    } else {
                        first + (index % 26) as u8
                    };
                    result |= u32::from(byte) << (i * 8);
                }
                return Ok(result);
            }
        }
        let (index, offset) = Self::block_index(address)?;
        let block = self.blocks.get(index).ok_or("missing block")?;
        let bytes = block
            .get(offset..offset + size as usize)
            .ok_or("block read")?;
        Ok(bytes
            .iter()
            .enumerate()
            .fold(0, |v, (i, b)| v | (u32::from(*b) << (i * 8))))
    }
    fn write(&mut self, address: u32, value: u32) -> Result<(), &'static str> {
        let (index, offset) = Self::block_index(address)?;
        self.blocks
            .get_mut(index)
            .and_then(|b| b.get_mut(offset..offset + 4))
            .ok_or("block write")?
            .copy_from_slice(&value.to_le_bytes());
        Ok(())
    }
    fn allocate(&mut self, size: u32) -> Result<u32, &'static str> {
        Ok(self.block(size))
    }
    fn release(&mut self, address: u32) -> Result<(), &'static str> {
        self.event(27, &[address], 0, 0);
        Ok(())
    }
}

impl AgentDestroyHost for Host {
    type Agent = AgentLoadImage;
    type Error = &'static str;

    fn object_address(&self, agent: &Self::Agent) -> u32 {
        self.check_owner(agent);
        OWNER
    }
    fn word(&mut self, agent: &Self::Agent, offset: u32) -> Result<u32, &'static str> {
        self.check_owner(agent);
        agent
            .words
            .get((offset / 4) as usize)
            .copied()
            .ok_or("owner word")
    }
    fn set_vtable(
        &mut self,
        agent: &mut Self::Agent,
        offset: u32,
        rva: u32,
    ) -> Result<(), &'static str> {
        self.check_owner(agent);
        agent.words[(offset / 4) as usize] = self.image_address(rva);
        Ok(())
    }
    fn child_word(&mut self, _: u32, _: u32) -> Result<u32, &'static str> {
        Err("unexpected child")
    }
    fn delete_game_object(
        &mut self,
        _: &mut Self::Agent,
        _: u32,
        _: u32,
    ) -> Result<(), &'static str> {
        Err("unexpected child")
    }
    fn destroy_interface(
        &mut self,
        agent: &mut Self::Agent,
        interface: u32,
    ) -> Result<(), &'static str> {
        self.check_owner(agent);
        self.event(31, &[interface], 0, 0);
        Ok(())
    }
    fn delete_allocation(
        &mut self,
        agent: &mut Self::Agent,
        address: u32,
    ) -> Result<(), &'static str> {
        self.check_owner(agent);
        if address == OWNER {
            self.event(32, &[address], 0, 0);
        } else {
            if address == agent.words[0x6e4 / 4] {
                let storage = agent.names.storage.take().ok_or("missing names")?;
                let index = self.name_index(&storage);
                self.blocks[index] = storage;
            }
            self.event(27, &[address], 0, 0);
        }
        Ok(())
    }
}

impl AgentSceneHost for Host {
    type Allocation = Box<AgentLoadImage>;

    fn allocate_owner(&mut self, size: u32) -> Option<Self::Allocation> {
        assert_eq!(size, 0x7bc);
        let owner = Box::new(AgentLoadImage {
            words: [0; 0x7bc / 4],
            names: AgentNameRows {
                storage: None,
                length: 0,
                capacity: 0,
            },
        });
        self.owner_pointer = Some(owner.as_ref() as *const AgentLoadImage as usize);
        Some(owner)
    }
    fn construct_owner_1000(
        &mut self,
        mut allocation: Self::Allocation,
        owner: u32,
        argument: u32,
    ) -> Option<Box<AgentLoadImage>> {
        self.check_owner(&allocation);
        let mut stack = fparkan_x87::X87Stack::EMPTY;
        let result = crate::animesh_scene::initialize_scene_image_1000(
            &mut allocation,
            &mut stack,
            OWNER,
            self.image_address(0),
            owner,
            argument,
            |_, _, size| {
                assert_eq!(size, 0x28);
                Ok::<_, ()>(0x6100_0000)
            },
        )
        .unwrap();
        assert_eq!(result, OWNER);
        Some(allocation)
    }
    fn load_frame(&mut self) -> AgentLoadFrame {
        let seed = self.input[12];
        AgentLoadFrame(std::array::from_fn(|i| {
            (seed.wrapping_add((i as u32).wrapping_mul(73)) ^ (i as u32 >> 3)) as u8
        }))
    }
    fn raise_fault(&mut self, error: AgentLoadError<&'static str>) -> ! {
        std::panic::panic_any(error)
    }
    fn retain_destroyed(&mut self, agent: Box<AgentLoadImage>) {
        self.check_owner(&agent);
        assert!(self.retained.replace(agent).is_none());
    }
}

fn run(bytes: &mut [u8]) -> u32 {
    let input: [u32; 18] = std::array::from_fn(|i| word(bytes, i * 4));
    let seed = input[12];
    let mut host = Host::new(input);
    let mut words =
        std::array::from_fn(|i| seed.wrapping_add((i as u32).wrapping_mul(73)) ^ (i as u32 >> 3));
    words[1] = if input[2] != 0 { object(PARENT) } else { 0 };
    words[0x6d8 / 4] = input[1];
    words[0x6f4 / 4] = 0;
    words[0x6e8 / 4] = input[15];
    words[0x6ec / 4] = if input[16] != 0 {
        input[15] + 2
    } else if input[15] != 0 {
        input[15] + 1
    } else {
        0
    };
    let storage = if words[0x6ec / 4] != 0 {
        host.blocks.push(block_bytes(seed, 0));
        Some(host.take_name(0))
    } else {
        None
    };
    words[0x6e4 / 4] = if storage.is_some() { BLOCK } else { 0 };
    let mut agent = AgentLoadImage {
        words,
        names: AgentNameRows {
            storage,
            length: input[15],
            capacity: words[0x6ec / 4],
        },
    };
    let mut frame = AgentLoadFrame(std::array::from_fn(|i| {
        (seed.wrapping_add((i as u32).wrapping_mul(73)) ^ (i as u32 >> 3)) as u8
    }));
    let file = if input[13] == u32::MAX { 0 } else { FILE };
    let name = if input[14] == u32::MAX { 0 } else { NAME };
    let result = load_scene_2ff0(&mut host, &mut agent, file, name, &mut frame).unwrap();
    if let Some(storage) = &agent.names.storage {
        let index = host.name_index(storage);
        host.blocks[index].copy_from_slice(storage);
    }
    let reply = &mut bytes[REQUEST..];
    put(reply, 0, result);
    put(reply, 4, host.events.len() as u32);
    for (i, event) in host.events.iter().enumerate() {
        for (j, &value) in event.iter().enumerate() {
            put(reply, (2 + i * 12 + j) * 4, value);
        }
    }
    let scene_offset = (2 + EVENTS * 12) * 4;
    for (i, value) in agent.words.into_iter().enumerate() {
        put(reply, scene_offset + i * 4, value);
    }
    let count_offset = scene_offset + 0x7bc;
    put(reply, count_offset, host.blocks.len() as u32);
    for (i, block) in host.blocks.iter().enumerate() {
        let offset = count_offset + 4 + i * BLOCK_BYTES;
        reply[offset..offset + BLOCK_BYTES].copy_from_slice(block);
    }
    0
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let mut command =
        Command::new(std::env::var_os("FPARKAN_ANIMESH_LOADER_ORACLE").expect("x86 loader oracle"));
    let root = std::env::var_os("FPARKAN_GOG_ROOT").expect("GOG root");
    command.arg(std::path::Path::new(&root).join("AniMesh.dll"));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn loader_uses_same_owner_and_preserves_stack_padding() {
    let mut bytes = packet([
        0x554c_5442,
        0,
        0,
        1,
        3,
        1,
        1,
        0,
        1,
        2,
        1,
        2,
        17,
        5,
        6,
        0,
        0,
        u32::MAX,
    ]);
    assert_eq!(run(&mut bytes), 0);
    let reply = &bytes[REQUEST..];
    assert_eq!(word(reply, 0), 1);
    assert!(word(reply, 4) > 40);
    let scene = (2 + EVENTS * 12) * 4;
    assert_eq!(word(reply, scene + 0x6d8), 4);
    assert_eq!(word(reply, scene + 0x1c4), object(MESH) ^ 0xb ^ 0x1234);
    assert_eq!(word(reply, scene + 0x1b4), word(reply, scene + 0x6f4));
    assert_eq!(word(reply, scene + 0x6e8), 1);
}

#[test]
fn load_agent_and_destroy_keep_the_same_owner() {
    let input = [
        0x554c_5442,
        0,
        0,
        1,
        3,
        1,
        1,
        0,
        1,
        2,
        1,
        2,
        17,
        5,
        6,
        0,
        0,
        u32::MAX,
    ];
    for flags in [0, 1] {
        let mut host = Host::new(input);
        {
            let mut pipeline = AgentScenePipeline::new(&mut host);
            let interface =
                super::super::load_agent_16a00(&mut pipeline, FILE, NAME, 0, 0).unwrap();
            assert_eq!(
                interface.owner().as_ref() as *const AgentLoadImage as usize,
                pipeline.host.owner_pointer.unwrap()
            );
            assert_ne!(interface.owner().words[0x6f4 / 4], 0);
            assert_eq!(
                interface.owner().words[0x1b4 / 4],
                interface.owner().words[0x6f4 / 4]
            );
            interface.destroy(&mut pipeline, flags);
        }
        assert!(host.events.iter().any(|e| e[0] == 31));
        assert_eq!(
            host.events.iter().filter(|e| e[0] == 32).count(),
            usize::from(flags == 1)
        );
        assert_eq!(host.retained.is_some(), flags == 0);
        if let Some(retained) = &host.retained {
            host.check_owner(retained);
            assert!(retained.names.storage.is_none());
        }
    }
}

#[test]
fn loaded_constructor_uses_the_supplied_parent_and_argument() {
    use crate::animesh::agent::{load_agent_16a00, loader::AgentScenePipeline};

    let mut input = [0; 18];
    input[0] = 0x554c_5442;
    input[1] = 7;
    input[12] = 17;
    input[13] = 5;
    input[14] = 6;
    input[17] = u32::MAX;
    let mut host = Host::new(input);
    let mut pipeline = AgentScenePipeline::new(&mut host);
    let interface =
        load_agent_16a00(&mut pipeline, FILE, NAME, object(PARENT), 0x89ab_cdef).unwrap();
    let scene = interface.owner();
    assert_eq!(scene.words[1], object(PARENT));
    assert_eq!(scene.words[0x6dc / 4], 0x89ab_cdef);
    assert_eq!(scene.words[0x6d8 / 4], 0);
    interface.destroy(&mut pipeline, 1);
}

fn identity_results(values: &[u32]) -> Vec<[u32; 4]> {
    use crate::animesh_scene::{query::query_secondary_12d0, SceneStateWord};
    use fparkan_terrain::building_identity::identity_33540;
    use fparkan_x87::{ngi32::driver::Heap, X87Stack};

    let input = [
        0x554c_5442,
        0,
        0,
        1,
        3,
        1,
        1,
        0,
        1,
        2,
        1,
        2,
        17,
        5,
        6,
        0,
        0,
        u32::MAX,
    ];
    let mut host = Host::new(input);
    let mut results = Vec::new();
    {
        let mut pipeline = AgentScenePipeline::new(&mut host);
        let mut interface =
            super::super::load_agent_16a00(&mut pipeline, FILE, NAME, 0, 0).unwrap();
        let mut primary = 0xaaaa_aaaa;
        let found = query_secondary_12d0(6, &mut primary, |offset| {
            interface
                .owner()
                .words
                .get(((offset + 0x130) / 4) as usize)
                .copied()
                .ok_or("scene query slot")
        })
        .unwrap();
        assert_eq!((found, primary), (1, OWNER));
        assert_eq!(interface.owner().words[0x1b0 / 4], primary);

        let mut heap = Heap::default();
        let building = 0x1000;
        let table = interface.owner().words[0];
        heap.blocks.insert(building, vec![0; 16]);
        // The guest object and table are mapped for the virtual dispatch.
        // Its state remains in the same loaded owner.
        heap.blocks.insert(primary, vec![table]);
        heap.blocks.insert(table, vec![0; 10]);
        heap.set_word(building + 0x30, primary, 0);
        heap.set_word(table + 0x24, 0x1001_7d60, 0);
        let mut stack = X87Stack::EMPTY;
        stack.fld_m32(0x3fc0_0000);
        let initial_stack = stack;
        for &value in values {
            let mut expected = interface.owner().words;
            expected[0x120 / 4] = value;
            let written_to =
                SceneStateWord::set_scene_17d70(&mut interface.owner_mut().words, primary, value)
                    .unwrap();
            assert_eq!(written_to, primary);
            let eax = identity_33540(
                &mut heap,
                &mut stack,
                building,
                0x1234_5678,
                |_, _, receiver, actual_table, method, edx| {
                    assert_eq!(
                        (receiver, actual_table, method, edx),
                        (primary, table, 0x1001_7d60, 0x1234_5678)
                    );
                    SceneStateWord::from_scene_17d60(&interface.owner().words).unwrap()
                },
            );
            assert_eq!(eax, value);
            assert_eq!(stack, initial_stack);
            assert_eq!(interface.owner().words, expected);
            results.push([1, found, primary, eax]);
        }
        interface.destroy(&mut pipeline, 1);
    }
    assert!(host.events.iter().any(|event| event[0] == 32));
    results
}

#[test]
fn loaded_scene_identity_reaches_terrain_consumer() {
    let values = [0, 1, 0x8000_0000, 0x7fc1_2345, u32::MAX];
    for (result, value) in identity_results(&values).into_iter().zip(values) {
        assert_eq!(result, [1, 1, OWNER, value]);
    }
    assert!(crate::animesh_scene::SceneStateWord::from_scene_17d60(&[]).is_err());
    assert!(crate::animesh_scene::SceneStateWord::set_scene_17d70(&mut [], OWNER, 1).is_err());
}

#[test]
#[ignore = "requires the SHA-checked GOG AniMesh/Terrain DLLs and x86 loader oracle"]
fn loaded_scene_identity_matches_original() {
    use std::fmt::Write;
    let exe = std::env::var_os("FPARKAN_ANIMESH_LOADER_ORACLE").expect("x86 loader oracle");
    let root = std::env::var_os("FPARKAN_GOG_ROOT").expect("GOG root");
    let root = std::path::Path::new(&root);
    let output = Command::new(exe)
        .arg(root.join("AniMesh.dll"))
        .arg("--identity")
        .arg(root.join("Terrain.dll"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let mut expected = String::new();
    for [loaded, found, primary, value] in
        identity_results(&[0, 1, 0x8000_0000, 0x7fc1_2345, u32::MAX])
    {
        writeln!(
            expected,
            "I {loaded:08x} {found:08x} {primary:08x} {value:08x}"
        )
        .unwrap();
    }
    assert_eq!(
        String::from_utf8(output.stdout)
            .unwrap()
            .replace("\r\n", "\n"),
        expected
    );
}

#[test]
#[ignore = "requires the SHA-checked GOG AniMesh/Terrain DLLs and x86 loader oracle"]
fn loaded_scene_identity_generated_matches_original() {
    crate::property::compare(
        "AniMesh.dll 0x17d60 / Terrain.dll 0x33540",
        crate::property::seed(0x17d60),
        1024,
        prop_oneof![
            Just(0_u32),
            Just(1),
            Just(0x8000_0000),
            Just(u32::MAX),
            any::<u32>()
        ],
        |value| {
            let mut packet = vec![0; 20];
            put(&mut packet, 0, value);
            packet
        },
        |inputs| {
            let mut command = Command::new(
                std::env::var_os("FPARKAN_ANIMESH_LOADER_ORACLE").expect("x86 loader oracle"),
            );
            let root = std::env::var_os("FPARKAN_GOG_ROOT").expect("GOG root");
            let root = std::path::Path::new(&root);
            command
                .arg(root.join("AniMesh.dll"))
                .arg("--identity-stdio")
                .arg(root.join("Terrain.dll"));
            crate::oracle::standalone_results(command, 4, 16, inputs)
        },
        |packet| {
            let value = word(packet, 0);
            for (index, result) in identity_results(&[value])[0].into_iter().enumerate() {
                put(packet, 4 + index * 4, result);
            }
            0
        },
    );
}

#[test]
fn loader_fault_after_acquisition_does_not_dispatch_delete() {
    let input = [
        0x554c_5442,
        0,
        0,
        1,
        3,
        1,
        1,
        0,
        1,
        2,
        1,
        2,
        17,
        5,
        6,
        0,
        0,
        u32::MAX,
    ];
    let mut host = Host::new(input);
    host.fault_on_control = true;
    let fault = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut pipeline = AgentScenePipeline::new(&mut host);
        let _ = super::super::load_agent_16a00(&mut pipeline, FILE, NAME, 0, 0);
    }))
    .unwrap_err();
    assert_eq!(
        fault.downcast_ref::<AgentLoadError<&'static str>>(),
        Some(&AgentLoadError::Host("control fault"))
    );
    assert!(host.events.iter().any(|e| e[0] == 7));
    assert!(host.events.iter().any(|e| e[0] == 9));
    assert!(host.events.iter().any(|e| e[0] == 10));
    assert_eq!(host.events.last().unwrap()[0], 90);
    assert!(!host.events.iter().any(|e| matches!(e[0], 15 | 31 | 32)));
}

#[test]
fn loader_reports_frame_access_after_the_resource_calls() {
    let input = [
        0x554c_5442,
        0,
        0,
        1,
        3,
        1,
        1,
        0,
        1,
        2,
        1,
        2,
        17,
        140,
        6,
        0,
        0,
        u32::MAX,
    ];
    let mut host = Host::new(input);
    let mut agent = AgentLoadImage {
        words: [0; 0x7bc / 4],
        names: AgentNameRows {
            storage: None,
            length: 0,
            capacity: 0,
        },
    };
    let mut frame = AgentLoadFrame([0; 0xa8]);
    let result = load_scene_2ff0(&mut host, &mut agent, FILE, NAME, &mut frame);
    assert_eq!(result, Err(AgentLoadError::FrameAccess(0xa8)));
    assert_eq!(
        host.events.iter().map(|event| event[0]).collect::<Vec<_>>(),
        [1, 2, 3, 4]
    );
    assert_eq!(frame.0[0x1c], b'a');
    assert!(agent.names.storage.is_none());
    assert_eq!(agent.words[0x6e8 / 4], 0);
}

#[test]
#[ignore = "requires the SHA-checked GOG AniMesh.dll and x86 loader oracle"]
fn loader_fixed_native_paths() {
    let common = [
        0x554c_5442,
        0,
        0,
        1,
        3,
        1,
        1,
        0,
        1,
        2,
        1,
        2,
        17,
        5,
        6,
        0,
        0,
        u32::MAX,
    ];
    let mut inputs = vec![packet(common)];
    for (field, value) in [
        (0, 0x4c4c_5542),
        (0, 0x534e_5057),
        (0, 0x5441_5453),
        (2, 1),
        (5, 0),
        (6, 0),
        (7, 1),
        (8, 0),
        (10, 0),
        (13, u32::MAX),
        (14, u32::MAX),
        (15, 2),
        (16, 1),
        (17, 3),
    ] {
        let mut input = common;
        input[field] = value;
        inputs.push(packet(input));
    }
    for (file, name) in [(0, 32), (3, 33), (7, 35), (31, 31)] {
        let mut input = common;
        input[13] = file;
        input[14] = name;
        inputs.push(packet(input));
    }
    let results = native(&inputs);
    for (case, (input, (_, expected))) in inputs.iter().zip(results).enumerate() {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), 0);
        if let Some((offset, (a, b))) = actual
            .iter()
            .zip(&expected)
            .enumerate()
            .find(|(_, (a, b))| a != b)
        {
            panic!("case {case}, offset {offset:#x}: Rust {a:#04x}, native {b:#04x}");
        }
    }
}

#[test]
#[ignore = "requires the SHA-checked GOG AniMesh.dll and x86 loader oracle"]
fn loader_matches_animesh_2ff0() {
    crate::property::compare(
        "AniMesh.dll RVA 0x2ff0 + 0x3ed0 + 0x4990",
        crate::property::seed(0x2ff0),
        1024,
        (
            prop_oneof![
                Just(0x554c_5442),
                Just(0x4c4c_5542),
                Just(0x534e_5057),
                Just(0x5441_5453),
                any::<u32>()
            ],
            (0u32..=1, 0u32..=1, 0u32..=1, 0u32..=1, 0u32..=1),
            prop_oneof![0u32..=4, Just(9), Just(10), any::<u32>()],
            prop_oneof![0u32..=4, Just(9), Just(10), any::<u32>()],
            (0u32..=1, 0u32..=3, 0u32..=1, 0u32..=3),
            any::<u32>(),
            prop_oneof![Just(u32::MAX), 0u32..=31],
            prop_oneof![Just(u32::MAX), 0u32..=31],
            0u32..=2,
            0u32..=1,
            prop_oneof![Just(u32::MAX), 0u32..=4],
        ),
        |(
            magic,
            (parent, query, queue, sound, fail),
            previous_kind,
            parent_kind,
            (cq, cc, bq, bc),
            seed,
            file,
            name,
            count,
            pre,
            mutation,
        )| {
            packet([
                magic,
                previous_kind,
                parent,
                query,
                parent_kind,
                queue,
                sound,
                fail,
                cq,
                cc,
                bq,
                bc,
                seed,
                file,
                name,
                count,
                pre,
                mutation,
            ])
        },
        native,
        run,
    );
}

#[test]
fn loaded_secondary_publishes_and_releases_the_same_owner() {
    use super::super::destroy::release_secondary_1300;
    use crate::animesh_scene::query::query_secondary_12d0;
    use fparkan_terrain::building_agent::{
        publish_agent_329c1, AgentDiagnostic, BuildingAgentCalls,
    };
    use fparkan_terrain::building_ray::ray_33170;
    use fparkan_terrain::building_release::release_building_agent_33280;
    use fparkan_x87::ngi32::driver::Heap;

    const BUILDING: u32 = 0x10000;
    const RAY_TABLE: u32 = 0x1002_053c;
    const QUERY_METHOD: u32 = 0x1000_12d0;
    const RAY_METHOD: u32 = 0x1001_3fe0;
    const ORIGIN: u32 = 0x6000_0000;
    const FILTER: u32 = 0x6000_0040;
    const HIT: u32 = 0x6000_0080;

    struct Queries<'a> {
        scene: &'a AgentLoadImage,
        diagnostics: Vec<AgentDiagnostic>,
    }
    impl BuildingAgentCalls for Queries<'_> {
        type Error = &'static str;

        fn query(
            &mut self,
            heap: &mut Heap,
            receiver: u32,
            method: u32,
            iid: u32,
            destination: u32,
        ) -> Result<u32, Self::Error> {
            assert_eq!((receiver, method), (OWNER + 0x130, QUERY_METHOD));
            let mut out = heap.word(destination, 0);
            let eax = query_secondary_12d0(iid, &mut out, |offset| {
                self.scene
                    .words
                    .get(((offset + 0x130) / 4) as usize)
                    .copied()
                    .ok_or("scene query slot")
            })?;
            heap.set_word(destination, out, 0);
            Ok(eax)
        }

        fn diagnostic_4fe60(
            &mut self,
            _: &mut Heap,
            diagnostic: AgentDiagnostic,
        ) -> Result<(), Self::Error> {
            self.diagnostics.push(diagnostic);
            Ok(())
        }
    }

    let input = [
        0x554c_5442,
        0,
        0,
        1,
        3,
        1,
        1,
        0,
        1,
        2,
        1,
        2,
        17,
        5,
        6,
        0,
        0,
        u32::MAX,
    ];
    // Controlled Rust +16a00/+2ff0 using AgentLoadImage. The +13fe0
    // call is intercepted here; this test does not load an MSH resource.
    let mut host = Host::new(input);
    {
        let mut pipeline = AgentScenePipeline::new(&mut host);
        let interface = super::super::load_agent_16a00(&mut pipeline, FILE, NAME, 0, 0).unwrap();
        let scene = interface.owner();
        let table = scene.words[0x130 / 4];
        let mut heap = Heap::default();
        heap.blocks.insert(BUILDING, vec![0xaaaa_aaaa; 0x118 / 4]);
        heap.blocks.insert(OWNER + 0x130, vec![table]);
        heap.blocks.insert(table, vec![QUERY_METHOD, 0x1000_1300]);
        let mut calls = Queries {
            scene,
            diagnostics: Vec::new(),
        };
        publish_agent_329c1(&mut heap, &mut calls, BUILDING, OWNER + 0x130, 0x2000_0000).unwrap();

        // IID 0x18 selects the ray provider, while IID 0x0b is distinct.
        let provider = heap.word(BUILDING + 0x2c, 0);
        let other = heap.word(BUILDING + 0x24, 0);
        assert_eq!(provider, scene.words[0x1f8 / 4]);
        assert_eq!(other, scene.words[0x1c4 / 4]);
        assert_ne!(provider, 0);
        assert_ne!(provider, other);
        assert_eq!(heap.word(BUILDING + 0x30, 0), OWNER);
        // The building's embedded ray interface reads the published IID 0x18
        // pointer directly from building +0x2c.
        let mesh = provider;
        heap.blocks.insert(mesh, vec![RAY_TABLE]);
        heap.blocks.insert(RAY_TABLE, vec![0; 8]);
        heap.set_word(RAY_TABLE + 0x1c, RAY_METHOD, 0);
        let eax = ray_33170(
            &mut heap,
            BUILDING + 0x10,
            0x1234_5678,
            ORIGIN,
            FILTER,
            HIT,
            |heap, receiver, slot| {
                assert_eq!((receiver, slot), (mesh, RAY_TABLE + 0x1c));
                Ok(heap.word(slot, 0))
            },
            |_, receiver, method, mode, origin, filter, hit| {
                assert_eq!(
                    (receiver, method, mode, origin, filter, hit),
                    (mesh, RAY_METHOD, 0x1234_5678, ORIGIN, FILTER, HIT)
                );
                Ok::<_, &'static str>(0x8765_4321)
            },
        )
        .unwrap();
        assert_eq!(eax, 0x8765_4321);
        let owner_table = scene.words[0];
        assert_eq!(owner_table, 0x1002_01d4);
        heap.blocks.insert(OWNER, vec![owner_table]);
        heap.blocks.insert(owner_table, vec![0; 0x5c / 4]);
        heap.set_word(owner_table + 0x58, 0x1000_1190, 0);
        let eax = release_building_agent_33280(
            &mut heap,
            BUILDING,
            0x1000_0000,
            |heap, secondary, table, method| {
                assert_eq!(
                    (secondary, table, method),
                    (OWNER + 0x130, 0x1002_01cc, 0x1000_1300)
                );
                let eax =
                    release_secondary_1300(heap, secondary, |_, owner, table, method, flags| {
                        assert_eq!(
                            (owner, table, method, flags),
                            (OWNER, owner_table, 0x1000_1190, 1)
                        );
                        interface.destroy(&mut pipeline, flags);
                        Ok::<_, ()>(owner)
                    })
                    .unwrap();
                Ok::<_, ()>(eax)
            },
        )
        .unwrap();
        assert_eq!(eax, 0);
    }
    assert_eq!(host.events.iter().filter(|event| event[0] == 32).count(), 1);
    assert_eq!(&host.events.last().unwrap()[..2], &[32, OWNER]);
}
