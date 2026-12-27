//! Exercise the Agent loader's mesh query before attaching the camera.

use super::super::{started_textures, Host};
use super::{
    detach_camera, install_tables, release_camera, AGENT, CHILD, CONTROL, CONTROL_LOCAL_TABLE,
    CONTROL_MODULE, CONTROL_TABLE, LIST, MESH, MODULE,
};
use fparkan_msh::{
    animesh_agent::{
        loader::{
            load_scene_2ff0, AgentLoadCall, AgentLoadFrame, AgentLoadImage, AgentLoadReply,
            AgentLoaderHost,
        },
        name_rows::{AgentNameAllocator, AgentNameRows},
    },
    animesh_scene::{initialize_scene_image_1000, query::query_mesh_6e50},
};
use fparkan_x87::ngi32::driver::Heap;
use fparkan_x87::{
    control::owner_query::query_owner_76f0,
    world3d::camera_creation::{create_camera_07cb0, CameraObjectCreation},
    X87Stack,
};

const FILE: u32 = 0x7700_0000;
const NAME: u32 = FILE + 0x100;
const HEADER: u32 = FILE + 0x200;
const NAMES: u32 = FILE + 0x300;
const QUEUE: u32 = FILE + 0x500;
const RESOURCE: u32 = FILE + 0x600;
const FILE_BYTES: &[u8] = b"fixture.rlb\0\0\0\0";
const NAME_BYTES: &[u8] = b"fixture\0\0\0\0";

// The external mesh factory supplies the fields used by the linked test.
// Its +0x14 interface answers the five loader queries through +0x6e50.
struct Loader<'a> {
    heap: &'a mut Heap,
    queries: Vec<(u32, u32, u32)>,
    loaded: bool,
}

impl AgentNameAllocator for Loader<'_> {
    fn allocate_names(&mut self, size: u32) -> Option<Vec<u8>> {
        Some(vec![0; size as usize])
    }
    fn release_names(&mut self, _: Vec<u8>) {
        panic!("unexpected name release")
    }
}

impl AgentLoaderHost for Loader<'_> {
    type Error = &'static str;

    fn owner_address(&self, _: &AgentLoadImage) -> u32 {
        AGENT
    }
    fn names_address(&self, names: &AgentNameRows) -> u32 {
        if names.storage.is_some() {
            NAMES
        } else {
            0
        }
    }
    fn image_address(&self, rva: u32) -> u32 {
        MODULE + rva
    }

    fn invoke(
        &mut self,
        agent: &mut AgentLoadImage,
        call: AgentLoadCall,
    ) -> Result<AgentLoadReply, Self::Error> {
        use AgentLoadCall as C;
        let eax = match call {
            C::OpenResource { file, mode } => {
                assert_eq!((file, mode), (FILE, 4));
                RESOURCE
            }
            C::ResourceIndex { resource, name } => {
                assert_eq!((resource, name), (RESOURCE, NAME));
                0
            }
            C::ResourceEntry {
                resource,
                index,
                zero,
            } => {
                assert_eq!((resource, index, zero), (RESOURCE, 0, 0));
                HEADER
            }
            C::ResourceBase { resource } => {
                assert_eq!(resource, RESOURCE);
                HEADER
            }
            C::LoadMesh {
                entry,
                suffix,
                owner,
            } => {
                assert_eq!((entry, suffix, owner), (HEADER, HEADER + 0x20, AGENT));
                assert!(!self.loaded);
                self.loaded = true;
                let mut mesh = vec![0; 0x300 / 4];
                for (offset, rva) in [
                    (0, 0x2057c),
                    (4, 0x2053c),
                    (8, 0x2050c),
                    (0xc, 0x204fc),
                    (0x10, 0x204e8),
                    (0x14, 0x204e0),
                    (0x2c0, 0x20618),
                    (0x2d0, 0x20614),
                    (0x2e0, 0x20610),
                ] {
                    mesh[offset / 4] = MODULE + rva;
                }
                mesh[0x18 / 4] = owner;
                assert!(self.heap.blocks.insert(MESH, mesh).is_none());
                MESH + 0x14
            }
            C::Assign {
                object,
                selector,
                destination,
            } => {
                self.queries.push((object, selector, destination));
                let mut value = agent.words[destination as usize / 4];
                let eax = if object == MESH + 0x14 {
                    assert_eq!(self.heap.word(MESH + 0x14, 0), MODULE + 0x204e0);
                    assert_eq!(self.heap.word(MODULE + 0x204e0, 0), MODULE + 0x6e50);
                    query_mesh_6e50(object, selector, &mut value)
                } else {
                    assert_eq!(object, CONTROL + 0x14);
                    // LoadControl returns the local +0x14 interface. None of
                    // the loader selectors reads Control's field at +0x4c.
                    assert!(matches!(selector, 0xa | 0x16 | 0x202 | 0x204 | 0x26));
                    assert_eq!(self.heap.word(object, 0x2ff0), CONTROL_LOCAL_TABLE);
                    assert_eq!(
                        self.heap.word(CONTROL_LOCAL_TABLE, 0x2ff0),
                        CONTROL_MODULE + 0x76f0
                    );
                    query_owner_76f0(object, selector, 0, &mut value)
                };
                assert_eq!(eax, 1);
                agent.words[destination as usize / 4] = value;
                return Ok(AgentLoadReply { eax, output: value });
            }
            C::LoadMaterial { .. } | C::CreateLight { .. } => 0,
            C::LoadControl { owner, kind, .. } => {
                assert_eq!((owner, kind), (AGENT, 2));
                // Control's kind-2 constructor publishes the derived tables.
                let mut control = vec![0; 0x670 / 4];
                control[0] = CONTROL_TABLE;
                control[0x14 / 4] = CONTROL_LOCAL_TABLE;
                control[0x18 / 4] = owner;
                control[0x50 / 4] = kind;
                assert!(self.heap.blocks.insert(CONTROL, control).is_none());
                for (table, methods) in [
                    (CONTROL_TABLE, [0x77f0, 0x7820, 0x314f0]),
                    (CONTROL_LOCAL_TABLE, [0x76f0, 0x77d0, 0x8070]),
                ] {
                    let bytes: Vec<u8> = methods
                        .into_iter()
                        .flat_map(|rva| (CONTROL_MODULE + rva).to_le_bytes())
                        .collect();
                    self.heap.map_module(table, bytes.into());
                }
                CONTROL + 0x14
            }
            C::Queue => QUEUE,
            C::QueueEnabled { queue } => {
                assert_eq!(queue, QUEUE);
                0
            }
            C::Release { object } => {
                assert_eq!(object, RESOURCE);
                0
            }
            _ => panic!("unexpected Agent loader call {call:?}"),
        };
        Ok(AgentLoadReply { eax, output: 0 })
    }

    fn read(&mut self, address: u32, size: u32) -> Result<u32, Self::Error> {
        if address == HEADER && size == 4 {
            return Ok(0x534e_5057);
        }
        for (base, bytes) in [(FILE, FILE_BYTES), (NAME, NAME_BYTES)] {
            if let Some(offset) = address.checked_sub(base) {
                if let Some(data) = bytes.get(offset as usize..(offset + size) as usize) {
                    return Ok(data
                        .iter()
                        .enumerate()
                        .fold(0, |v, (i, b)| v | (u32::from(*b) << (i * 8))));
                }
            }
        }
        Err("unexpected loader read")
    }
    fn write(&mut self, _: u32, _: u32) -> Result<(), Self::Error> {
        Err("unexpected loader write")
    }
    fn allocate(&mut self, _: u32) -> Result<u32, Self::Error> {
        Err("unexpected loader allocation")
    }
    fn release(&mut self, _: u32) -> Result<(), Self::Error> {
        Err("unexpected loader release")
    }
}

#[test]
fn loaded_agent_mesh_notifies_the_same_camera() {
    let (mut dx7, mut ngi) = started_textures();
    let mut host = Host {
        heap: std::mem::take(&mut ngi.heap),
        stack: X87Stack::EMPTY,
        guard: 0,
        child: None,
        drivers: Some(std::mem::take(&mut ngi.drivers)),
        calls: Vec::new(),
    };
    let mut agent = AgentLoadImage {
        words: [0; 0x7bc / 4],
        names: AgentNameRows {
            storage: None,
            length: 0,
            capacity: 0,
        },
    };
    initialize_scene_image_1000(
        &mut agent,
        &mut host.stack,
        AGENT,
        MODULE,
        0,
        0,
        |_, _, bytes| {
            assert_eq!(bytes, 0x28);
            host.heap.blocks.insert(LIST, vec![0; 10]);
            Ok::<_, ()>(LIST)
        },
    )
    .unwrap();
    install_tables(&mut host.heap);
    let mut loader = Loader {
        heap: &mut host.heap,
        queries: Vec::new(),
        loaded: false,
    };
    assert_eq!(
        load_scene_2ff0(
            &mut loader,
            &mut agent,
            FILE,
            NAME,
            &mut AgentLoadFrame([0; 0xa8])
        ),
        Ok(1)
    );
    assert!(loader.loaded);
    assert_eq!(
        &loader.queries[..5],
        &[
            (MESH + 0x14, 0xb, 0x13c),
            (MESH + 0x14, 0x18, 0x140),
            (MESH + 0x14, 0x20, 0x144),
            (MESH + 0x14, 0x25, 0x148),
            (MESH + 0x14, 0x26, 0x188)
        ]
    );
    assert_eq!(agent.words[0x140 / 4], MESH + 4);
    assert_eq!(agent.words[0x1f8 / 4], MESH + 4);
    assert_eq!(
        [0x158, 0x160, 0x164, 0x168, 0x18c].map(|offset| agent.words[offset / 4]),
        [
            CONTROL,
            CONTROL + 4,
            CONTROL + 8,
            CONTROL + 0xc,
            CONTROL + 0x10
        ]
    );
    assert_eq!(agent.words[0x170 / 4], 0);
    assert!(host
        .heap
        .blocks
        .insert(
            AGENT,
            std::mem::replace(&mut agent.words, [0; 0x7bc / 4]).into()
        )
        .is_none());
    let mut matrix = [0; 16];
    for i in [0, 5, 10, 15] {
        matrix[i] = 0x3f80_0000;
    }
    let created = create_camera_07cb0(
        &mut host,
        CameraObjectCreation {
            name: 0,
            metadata: 0,
            parent: Some((AGENT, u32::MAX)),
            matrix: Some(&matrix),
        },
    )
    .unwrap();
    assert_eq!(created, Some(CHILD));
    assert_eq!(host.heap.word(AGENT + 0x14, 0), 1);
    assert_eq!(host.heap.word(MESH + 0x2c8, 0), 1);
    assert_eq!(host.child.as_ref().unwrap().owner[0xc / 4], AGENT);
    detach_camera(&mut host);
    agent.words = host.heap.blocks.remove(&AGENT).unwrap().try_into().unwrap();
    assert_eq!(agent.words[0x1f8 / 4], MESH + 4);
    release_camera(&mut host, &mut dx7, &mut ngi);
}
