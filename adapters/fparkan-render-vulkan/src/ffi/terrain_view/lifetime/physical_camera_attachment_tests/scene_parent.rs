//! A constructed Agent scene and the same Terrain camera across both links.

use super::{buffering_camera, camera, Host, CHILD, CHILD_COMPONENT, CHILD_OWNER};
use fparkan_msh::{
    animesh_agent::{loader::AgentLoadImage, name_rows::AgentNameRows},
    animesh_scene::{
        initialize_scene_image_1000,
        links::{attach_scene_child_17580, LinkQueryOutput, SceneLinkHost},
        mesh_child_notification::MeshChildNotificationHost,
        query::query_interface_1320,
    },
    MshError,
};
use fparkan_x87::{
    animesh::{child_links::ChildLinksHost, children::MeshChildrenHost},
    ngi32::driver::Heap,
    terrain::scene::set_parent_549f0,
    X87Stack,
};

pub(super) const AGENT: u32 = 0x7400_0000;
const MODULE: u32 = 0x1000_0000;
const MESH: u32 = 0x7500_0000;
const LIST: u32 = 0x7400_1000;
const QUERY: [u32; 2] = [0x7400_2000, 0x7400_2004];
const ALLOCATION: u32 = 0x7600_0000;
const TERRAIN_SCENE_TABLE: u32 = 0x1006_6558;

struct Links {
    allocations: u32,
    events: Vec<(&'static str, u32)>,
}

impl Links {
    fn new() -> Self {
        Self {
            allocations: 0,
            events: Vec::new(),
        }
    }
}

impl MeshChildrenHost for Links {
    type Error = MshError;

    fn register_cleanup(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
    ) -> Result<u32, MshError> {
        panic!("unexpected cleanup registration")
    }

    fn allocate(&mut self, heap: &mut Heap, _: &mut X87Stack, bytes: u32) -> Result<u32, MshError> {
        assert!(bytes.is_multiple_of(4));
        let address = ALLOCATION + self.allocations * 0x1000;
        self.allocations += 1;
        assert!(heap
            .blocks
            .insert(address, vec![0; bytes as usize / 4])
            .is_none());
        Ok(address)
    }

    fn release(&mut self, heap: &mut Heap, _: &mut X87Stack, address: u32) -> Result<(), MshError> {
        assert!(heap.blocks.remove(&address).is_some());
        Ok(())
    }

    fn sphere(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: &mut [u32; 4],
    ) -> Result<u32, MshError> {
        panic!("unexpected sphere query")
    }
}

fn query_camera(
    heap: &mut Heap,
    scene: u32,
    id: u32,
    mut out: LinkQueryOutput<'_>,
    site: u32,
) -> u32 {
    assert_eq!(scene, CHILD);
    let mut value = match &out {
        LinkQueryOutput::Local(value) => **value,
        LinkQueryOutput::Field(address) => heap.word(*address, site),
    };
    let owner: &camera::Camera = heap.blocks[&CHILD_OWNER].as_slice().try_into().unwrap();
    let eax = camera::query_object_4fe40(owner, scene, id, &mut value, |component, id, out| {
        assert_eq!(component, CHILD_COMPONENT + 8);
        buffering_camera::query_inner_4d180(component, id, out)
    });
    if eax != 0 {
        out.write(heap, value, site);
    }
    eax
}

impl ChildLinksHost for Links {
    fn query_child(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        scene: u32,
        method: u32,
        id: u32,
        out: u32,
        site: u32,
    ) -> Result<u32, MshError> {
        assert_eq!((scene, method, id), (CHILD, 0x1004_fe40, 0x18));
        self.events.push(("mesh query", id));
        Ok(query_camera(
            heap,
            scene,
            id,
            LinkQueryOutput::Field(out),
            site,
        ))
    }
}

impl MeshChildNotificationHost for Links {
    fn invalidate_scene(&mut self, _: &mut Heap, _: &mut X87Stack, _: u32) -> Result<(), MshError> {
        panic!("unexpected mesh invalidation")
    }

    fn notify_other(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: u32,
        _: &mut [u32; 2],
    ) -> Result<(), MshError> {
        panic!("unexpected mesh subscriber")
    }
}

fn query_agent(heap: &Heap, id: u32, out: &mut u32) -> u32 {
    assert_eq!(heap.word(AGENT, 0), MODULE + 0x201d4);
    query_interface_1320(
        heap.word(AGENT + 4, 0),
        id,
        out,
        |offset| Ok::<_, MshError>(heap.word(AGENT + offset, 0x1351)),
        |_, _, _| unreachable!("constructed Agent has no outer"),
    )
    .unwrap()
}

impl SceneLinkHost for Links {
    fn link_report(&mut self, _: &mut Heap, _: &mut X87Stack, site: u32) -> Result<u32, MshError> {
        panic!("unexpected link report {site:#x}")
    }

    fn query_other(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        scene: u32,
        method: u32,
        id: u32,
        out: LinkQueryOutput<'_>,
        site: u32,
    ) -> Result<u32, MshError> {
        assert_eq!((scene, method), (CHILD, 0x1004_fe40));
        Ok(query_camera(heap, scene, id, out, site))
    }

    fn parent_other(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        scene: u32,
        method: u32,
        _: u32,
    ) -> Result<u32, MshError> {
        assert_eq!((scene, method), (CHILD, 0x1005_4a50));
        let owner: &camera::Camera = heap.blocks[&CHILD_OWNER].as_slice().try_into().unwrap();
        Ok(fparkan_x87::terrain::scene::parent_54a50(
            owner[1..0x134 / 4].try_into().unwrap(),
        ))
    }

    fn set_parent_other(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        scene: u32,
        method: u32,
        parent: u32,
        joint: u32,
        eax: u32,
        _: u32,
    ) -> Result<u32, MshError> {
        assert_eq!((scene, method), (CHILD, 0x1005_49f0));
        let mut owner: camera::Camera = heap
            .blocks
            .remove(&CHILD_OWNER)
            .unwrap()
            .try_into()
            .unwrap();
        let result = set_parent_549f0(
            (&mut owner[1..0x134 / 4]).try_into().unwrap(),
            eax,
            parent,
            joint,
            |receiver, id, out| {
                assert_eq!(receiver, AGENT);
                query_agent(heap, id, out)
            },
            |site| panic!("unexpected parent report {site:#x}"),
        );
        assert!(heap.blocks.insert(CHILD_OWNER, owner.into()).is_none());
        Ok(result)
    }

    fn notify_scene_other(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        receiver: u32,
        method: u32,
        source: u32,
        kind: u32,
        eax: u32,
        _: u32,
    ) -> Result<u32, MshError> {
        assert_eq!((receiver, method, source), (CHILD, 0x1005_5370, AGENT));
        self.events.push(("camera notify", kind));
        Ok(camera::notify_55370(eax, receiver, source, kind))
    }

    fn dirty_other_eax(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        scene: u32,
        method: u32,
        _: u32,
        _: u32,
    ) -> Result<u32, MshError> {
        assert_eq!((scene, method), (CHILD, 0x1005_5280));
        self.events.push(("camera dirty", 0));
        let mut owner: camera::Camera = heap
            .blocks
            .remove(&CHILD_OWNER)
            .unwrap()
            .try_into()
            .unwrap();
        let result = camera::mark_dirty_55280(&mut owner, |_, _| panic!("unexpected camera child"));
        assert!(heap.blocks.insert(CHILD_OWNER, owner.into()).is_none());
        Ok(result)
    }
}

fn put_camera(host: &mut Host) {
    let owner = &mut host.child.as_mut().unwrap().owner;
    let words = std::mem::replace(owner, [0; 0x1a4 / 4]);
    assert!(host.heap.blocks.insert(CHILD_OWNER, words.into()).is_none());
}

fn take_camera(host: &mut Host) {
    let words = host
        .heap
        .blocks
        .remove(&CHILD_OWNER)
        .unwrap()
        .try_into()
        .unwrap();
    host.child.as_mut().unwrap().owner = words;
}

pub(super) fn attach(host: &mut Host) {
    let table = host.heap.word(AGENT, 0);
    assert_eq!(host.heap.word(table + 0x10, 0), MODULE + 0x17580);
    put_camera(host);
    let mut links = Links::new();
    attach_scene_child_17580(
        &mut host.heap,
        &mut host.stack,
        &mut links,
        MODULE,
        MESH,
        QUERY,
        AGENT,
        CHILD,
        u32::MAX,
        table,
    )
    .unwrap();
    assert_eq!(links.events, [("mesh query", 0x18), ("camera notify", 6)]);
    take_camera(host);
}

#[test]
fn constructed_agent_parent_notifies_mesh_for_the_camera_lifetime() {
    use fparkan_msh::animesh_agent::child_links::remove_agent_child_14;
    use fparkan_x87::world3d::camera_creation::{create_camera_07cb0, CameraObjectCreation};

    let (mut dx7, mut ngi) = super::started_textures();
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
            assert!(host.heap.blocks.insert(LIST, vec![0; 10]).is_none());
            Ok::<_, ()>(LIST)
        },
    )
    .unwrap();
    // Bind only the synthetic mesh subscriber. Control and collision are absent.
    assert_eq!(agent.words[0x158 / 4], 0);
    assert_eq!(agent.words[0x170 / 4], 0);
    agent.words[0x140 / 4] = MESH + 4;
    assert!(host.heap.blocks.insert(AGENT, agent.words.into()).is_none());
    let mut primary = vec![0; 0x54 / 4];
    for (offset, rva) in [
        (0, 0x1320),
        (8, 0x17510),
        (0xc, 0x17570),
        (0x10, 0x17580),
        (0x14, 0x1f80),
        (0x30, 0x25a0),
        (0x50, 0x1ba0),
    ] {
        primary[offset / 4] = MODULE + rva;
    }
    host.heap.blocks.insert(MODULE + 0x201d4, primary);
    host.heap
        .blocks
        .insert(MODULE + 0x2053c, vec![0, 0, MODULE + 0x75b0]);
    let mut mesh = vec![0; 0x300 / 4];
    mesh[0] = MODULE + 0x2057c;
    mesh[1] = MODULE + 0x2053c;
    mesh[2] = MODULE + 0x2050c;
    host.heap.blocks.insert(MESH, mesh);
    host.heap.blocks.insert(QUERY[0], vec![0; 2]);
    let mut terrain_table = vec![0; 0x54 / 4];
    for (offset, rva) in [
        (0, 0x4fe40),
        (8, 0x549f0),
        (0xc, 0x54a50),
        (0x30, 0x55280),
        (0x50, 0x55370),
    ] {
        terrain_table[offset / 4] = MODULE + rva;
    }
    host.heap.blocks.insert(TERRAIN_SCENE_TABLE, terrain_table);

    let mut matrix = [0; 16];
    for i in [0, 5, 10, 15] {
        matrix[i] = 0x3f80_0000;
    }
    matrix[3] = 0x41a0_0000;
    let result = create_camera_07cb0(
        &mut host,
        CameraObjectCreation {
            name: 0,
            metadata: 0,
            parent: Some((AGENT, u32::MAX)),
            matrix: Some(&matrix),
        },
    )
    .unwrap();
    assert_eq!(result, Some(CHILD));
    assert_eq!(host.heap.word(AGENT + 0x14, 0), 1);
    assert_eq!(host.heap.word(LIST, 0), CHILD);
    assert_eq!(host.heap.word(MESH + 0x2c8, 0), 1);
    assert_eq!(host.heap.word(MESH + 0x2d8, 0), 1);
    let providers = host.heap.word(MESH + 0x2d4, 0);
    assert_eq!(host.heap.word(providers, 0), 0);
    assert_eq!(host.child.as_ref().unwrap().owner[0xc / 4], AGENT);
    assert_eq!(
        &host.child.as_ref().unwrap().owner[0x20 / 4..0x60 / 4],
        &matrix
    );

    let before_detach = host.stack;
    let parent_table = host.heap.word(AGENT, 0x8868);
    put_camera(&mut host);
    let mut links = Links::new();
    let detached = remove_agent_child_14(
        &mut host.heap,
        &mut host.stack,
        &mut links,
        MODULE,
        MESH,
        QUERY,
        AGENT,
        CHILD,
        parent_table,
        0x886c,
    )
    .unwrap();
    assert_eq!(detached, 1);
    assert_eq!(
        links.events,
        [
            ("camera notify", 7),
            ("camera dirty", 0),
            ("camera dirty", 0)
        ]
    );
    take_camera(&mut host);
    assert_eq!(host.heap.word(AGENT + 0x14, 0), 0);
    assert_eq!(host.heap.word(MESH + 0x2c8, 0), 0);
    assert_eq!(host.heap.word(MESH + 0x2d8, 0), 0);
    let child = &host.child.as_ref().unwrap().owner;
    assert_eq!(child[0xc / 4], 0);
    assert_eq!(child[0x120 / 4], 1);
    assert_eq!(host.stack, before_detach);

    let mut child = host.child.take().unwrap();
    ngi.drivers = host.drivers.take().unwrap();
    std::mem::swap(&mut host.heap, &mut ngi.heap);
    let released = camera::release_object_4fe50(CHILD, |object, flags| {
        camera::delete_4ee80(
            object,
            flags,
            |object| {
                assert_eq!(object, CHILD);
                ngi.destroy_camera_4eeb0(&mut dx7, &mut child, object);
            },
            |address| assert_eq!(address, CHILD_OWNER),
        )
    });
    assert_eq!(released, 0);
    assert_eq!(child.component_address, 0);
}
