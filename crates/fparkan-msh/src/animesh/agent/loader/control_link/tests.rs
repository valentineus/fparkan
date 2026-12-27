use super::*;
use crate::animesh::agent::destroy::{destroy_agent_members_11b0, AgentDestroyHost};
use crate::animesh::agent::loader::{
    load_scene_2ff0, AgentLoadCall, AgentLoadFrame, AgentLoaderHost,
};
use crate::animesh::agent::name_rows::{AgentNameAllocator, AgentNameRows};
use fparkan_x87::control::owner_init::{initialize_interfaces_7830_4_0, ControlInitHost};
use fparkan_x87::{
    control::{
        collision_manager::lifetime::release_1cdf0,
        collision_object::{
            creation::create_coll_object_32600,
            lifetime::{
                delete_collision_1f450, destroy_collision_holder_1f6b0, CollisionLifetimeFault,
                CollisionLifetimeServices,
            },
            query::query_collision_1f4e0,
        },
    },
    ngi32::driver::Heap,
};
use std::num::NonZeroU32;

const SCENE: u32 = 0x1000_0000;
const CONTROL: u32 = 0x2000_0000;
const MESH: u32 = 0x3000_0000;
const RESOURCE: u32 = 0x4000_0000;
const HEADER: u32 = 0x4100_0000;
const FILE: u32 = 0x5000_0000;
const NAME: u32 = 0x5000_0100;
const NAMES: u32 = 0x6000_0000;
const EXTERNAL: u32 = 0x7000_0000;
const CONTROL_IMAGE: u32 = 0x9000_0000;
const COLLISION_BASE: u32 = 0xa100_0000;

#[derive(Debug, PartialEq, Eq)]
enum CollisionEvent {
    Delete { site: u32, address: u32 },
    Holder { site: u32, address: u32, flags: u32 },
}

/// Synthetic allocator and CRT boundary for the scene/Control linkage test.
/// All collision allocations, table reads and releases use this one heap.
struct CollisionFixture {
    queue_enabled: bool,
    queue_checks: usize,
    heap: Heap,
    allocations: Vec<(u32, u32, u32)>,
    created: Option<u32>,
    queried: Option<u32>,
    released: Option<u32>,
    events: Vec<CollisionEvent>,
    other_releases: Vec<u32>,
}

impl CollisionFixture {
    fn new(queue_enabled: bool) -> Self {
        let mut heap = Heap::default();
        // The fixture supplies the globals read by the type 9 constructor.
        for (rva, words) in [
            (0x46c18, vec![1, 2, 3, 4, 5]),
            (0x46d08, vec![6, 7, 8]),
            (0x3c2f0, vec![CONTROL_IMAGE + 0x1f6b0]),
            (0x3c2f4, vec![CONTROL_IMAGE + 0x1f4e0]),
            (0x3c2fc, {
                let mut table = vec![0; 9];
                table[1] = CONTROL_IMAGE + 0x1cdf0;
                table[8] = CONTROL_IMAGE + 0x1f450;
                table
            }),
        ] {
            let bytes: Vec<_> = words.into_iter().flat_map(u32::to_le_bytes).collect();
            heap.map_module(CONTROL_IMAGE + rva, bytes.into());
        }
        Self {
            queue_enabled,
            queue_checks: 0,
            heap,
            allocations: Vec::new(),
            created: None,
            queried: None,
            released: None,
            events: Vec::new(),
            other_releases: Vec::new(),
        }
    }

    fn create(&mut self, scene: u32, kind: u32) -> Result<u32, &'static str> {
        let mut allocations = Vec::new();
        let base = COLLISION_BASE;
        let result = create_coll_object_32600(
            &mut self.heap,
            scene,
            kind,
            CONTROL_IMAGE,
            &mut |heap, size, site| {
                let address = base + allocations.len() as u32 * 0x1000;
                heap.blocks
                    .insert(address, vec![0xa5a5_a5a5; size.div_ceil(4) as usize]);
                allocations.push((site, size, address));
                address
            },
        )
        .map_err(|_| "collision creation fault")?;
        self.allocations.extend(allocations);
        assert_eq!(result, base + 4);
        self.created = Some(base);
        Ok(result)
    }
}

struct CollisionDeletes {
    events: Vec<CollisionEvent>,
}

impl CollisionLifetimeServices for CollisionDeletes {
    fn delete(
        &mut self,
        heap: &mut Heap,
        address: u32,
        site: u32,
    ) -> Result<u32, CollisionLifetimeFault> {
        self.events.push(CollisionEvent::Delete { site, address });
        if heap.blocks.remove(&address).is_none() && address != 0 {
            return Err(CollisionLifetimeFault {
                rva: site,
                address,
                write: false,
            });
        }
        Ok(0)
    }

    fn notify(
        &mut self,
        _: &mut Heap,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
    ) -> Result<u32, CollisionLifetimeFault> {
        panic!("unexpected collision handler")
    }

    fn release_holder(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        table: u32,
        target: u32,
        flags: u32,
        site: u32,
    ) -> Result<u32, CollisionLifetimeFault> {
        assert_eq!(
            (table, target),
            (CONTROL_IMAGE + 0x3c2f0, CONTROL_IMAGE + 0x1f6b0)
        );
        self.events.push(CollisionEvent::Holder {
            site,
            address: receiver,
            flags,
        });
        destroy_collision_holder_1f6b0(heap, receiver, flags, CONTROL_IMAGE, self)
    }
}

struct Loader {
    control: ControlInitImage,
    published_during_queries: Vec<(u32, u32)>,
    collision: Option<CollisionFixture>,
}

impl AgentNameAllocator for Loader {
    fn allocate_names(&mut self, size: u32) -> Option<Vec<u8>> {
        Some(vec![0xa5; size as usize])
    }
    fn release_names(&mut self, _: Vec<u8>) {}
}

impl AgentLoaderHost for Loader {
    type Error = &'static str;

    fn owner_address(&self, _: &AgentLoadImage) -> u32 {
        SCENE
    }
    fn names_address(&self, names: &AgentNameRows) -> u32 {
        if names.storage.is_some() {
            NAMES
        } else {
            0
        }
    }
    fn image_address(&self, rva: u32) -> u32 {
        0x8000_0000 + rva
    }

    fn invoke(
        &mut self,
        scene: &mut AgentLoadImage,
        call: AgentLoadCall,
    ) -> Result<AgentLoadReply, Self::Error> {
        use AgentLoadCall as C;
        let eax = match call {
            C::OpenResource { .. } => RESOURCE,
            C::ResourceIndex { .. } => 0,
            C::ResourceEntry { .. } => HEADER,
            C::ResourceBase { .. } => HEADER,
            C::LoadMesh { .. } => MESH,
            C::Assign { object: MESH, .. } => 0,
            C::LoadMaterial { .. } | C::CreateLight { .. } => 0,
            C::LoadControl { owner, .. } => {
                assert_eq!(owner, SCENE);
                // Control +0x6c2c stores the outer supplied by LoadControlSystem.
                self.control[0x18 / 4] = owner;
                CONTROL + 0x14
            }
            C::Assign {
                object,
                selector,
                destination,
            } if object == CONTROL + 0x14 => {
                self.published_during_queries
                    .push((scene.words[0x168 / 4], scene.words[0x328 / 4]));
                return assign_control_interface_2ff0(
                    scene,
                    &self.control,
                    CONTROL,
                    selector,
                    destination,
                )
                .ok_or("control destination");
            }
            C::QueueEnabled { .. } => {
                if let Some(fixture) = self.collision.as_mut() {
                    fixture.queue_checks += 1;
                    u32::from(fixture.queue_enabled)
                } else {
                    0
                }
            }
            C::CreateCollisionObject { owner, kind } => {
                let fixture = self
                    .collision
                    .as_mut()
                    .ok_or("unexpected collision factory")?;
                assert_eq!((owner, kind), (SCENE, 9));
                fixture.create(owner, kind)?
            }
            C::Assign {
                object,
                selector,
                destination,
            } if self
                .collision
                .as_ref()
                .and_then(|fixture| fixture.created)
                .is_some_and(|primary| object == primary + 4) =>
            {
                assert_eq!((selector, destination), (0x28, 0x170));
                let fixture = self.collision.as_mut().unwrap();
                let table = fixture.heap.word(object, 0x3390);
                assert_eq!(table, CONTROL_IMAGE + 0x3c2f4);
                assert_eq!(fixture.heap.word(table, 0x3390), CONTROL_IMAGE + 0x1f4e0);
                let output = scene
                    .words
                    .get_mut(destination as usize / 4)
                    .ok_or("scene slot")?;
                let eax = query_collision_1f4e0(object, selector, |primary| {
                    *output = primary;
                    fixture.queried = Some(primary);
                    Ok::<_, &'static str>(())
                })?;
                return Ok(AgentLoadReply {
                    eax,
                    output: *output,
                });
            }
            C::Sound => 0,
            C::CreateEffects { .. } => MESH + 0x100,
            C::Assign {
                object,
                selector: 0x13,
                ..
            } if object == MESH + 0x100 => 0,
            C::Queue => 0x4200_0000,
            C::Release { .. } => 0,
            _ => return Err("unexpected loader call"),
        };
        Ok(AgentLoadReply { eax, output: 0 })
    }

    fn read(&mut self, address: u32, size: u32) -> Result<u32, Self::Error> {
        match (address, size) {
            (FILE | NAME, 1) => Ok(0),
            (HEADER, 4) => Ok(if self.collision.is_some() {
                0x4c4c_5542
            } else {
                0
            }),
            _ => Err("unexpected read"),
        }
    }
    fn write(&mut self, _: u32, _: u32) -> Result<(), Self::Error> {
        Err("unexpected write")
    }
    fn allocate(&mut self, _: u32) -> Result<u32, Self::Error> {
        Err("unexpected allocation")
    }
    fn release(&mut self, _: u32) -> Result<(), Self::Error> {
        Err("unexpected release")
    }
}

impl AgentDestroyHost for Loader {
    type Agent = AgentLoadImage;
    type Error = &'static str;

    fn object_address(&self, _: &Self::Agent) -> u32 {
        SCENE
    }

    fn word(&mut self, agent: &Self::Agent, offset: u32) -> Result<u32, &'static str> {
        if offset & 3 != 0 {
            return Err("unaligned scene word");
        }
        agent
            .words
            .get((offset / 4) as usize)
            .copied()
            .ok_or("scene word")
    }

    fn set_vtable(
        &mut self,
        agent: &mut Self::Agent,
        offset: u32,
        rva: u32,
    ) -> Result<(), &'static str> {
        let value = self.image_address(rva);
        *agent
            .words
            .get_mut((offset / 4) as usize)
            .ok_or("scene table")? = value;
        Ok(())
    }

    fn child_word(&mut self, _: u32, _: u32) -> Result<u32, &'static str> {
        Err("unexpected scene child")
    }

    fn delete_game_object(
        &mut self,
        _: &mut Self::Agent,
        _: u32,
        _: u32,
    ) -> Result<(), &'static str> {
        Err("unexpected scene child deletion")
    }

    fn destroy_interface(
        &mut self,
        scene: &mut Self::Agent,
        interface: u32,
    ) -> Result<(), &'static str> {
        let fixture = self
            .collision
            .as_mut()
            .ok_or("unexpected interface release")?;
        if fixture.created != Some(interface) {
            // The other scene interfaces are synthetic resources in this test.
            if !(CONTROL..=CONTROL + 0x14).contains(&interface) {
                return Err("unexpected interface");
            }
            fixture.other_releases.push(interface);
            return Ok(());
        }
        assert_eq!(scene.words[0x170 / 4], interface);
        assert_eq!(scene.words[0x238 / 4], interface);
        let table = fixture.heap.word(interface, 0x1290);
        assert_eq!(
            fixture.heap.word(table + 4, 0x1292),
            CONTROL_IMAGE + 0x1cdf0
        );
        assert_eq!(
            fixture.heap.word(table + 0x20, 0x1cdf8),
            CONTROL_IMAGE + 0x1f450
        );
        let mut deletes = CollisionDeletes { events: Vec::new() };
        let mut result = Ok(0);
        let eax = release_1cdf0(
            &mut fixture.heap,
            interface,
            |heap, this, table, flags, site| {
                assert_eq!((table, flags, site), (CONTROL_IMAGE + 0x3c2fc, 1, 0x1cdf8));
                result = delete_collision_1f450(heap, this, flags, CONTROL_IMAGE, &mut deletes);
            },
        );
        result.map_err(|_| "collision destruction fault")?;
        assert_eq!(eax, 0);
        fixture.events.extend(deletes.events);
        fixture.released = Some(interface);
        Ok(())
    }

    fn delete_allocation(
        &mut self,
        scene: &mut Self::Agent,
        address: u32,
    ) -> Result<(), &'static str> {
        if address != NAMES || scene.names.storage.take().is_none() {
            return Err("unexpected scene allocation");
        }
        Ok(())
    }
}

fn load() -> (AgentLoadImage, Loader) {
    load_with_collision(None)
}

fn load_with_collision(collision: Option<CollisionFixture>) -> (AgentLoadImage, Loader) {
    let mut scene = AgentLoadImage {
        words: [0; 0x7bc / 4],
        names: AgentNameRows {
            storage: None,
            length: 0,
            capacity: 0,
        },
    };
    let mut host = Loader {
        control: [0; 0x5c4 / 4],
        published_during_queries: Vec::new(),
        collision,
    };
    let mut frame = AgentLoadFrame([0; 0xa8]);
    assert_eq!(
        load_scene_2ff0(&mut host, &mut scene, FILE, NAME, &mut frame),
        Ok(1)
    );
    (scene, host)
}

struct Init<'a> {
    link: ControlSceneLink<'a>,
    calls: Vec<(u32, u32)>,
}

impl ControlInitHost for Init<'_> {
    type Error = ControlLinkError<&'static str>;

    fn query(
        &mut self,
        owner: &mut ControlInitImage,
        selector: u32,
        offset: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        let outer = owner[0x18 / 4];
        let field = owner[0x4c / 4];
        let output = &mut owner[offset as usize / 4];
        let status =
            self.link
                .query_77f0(outer, field, selector, output, stack, |_, _, _, _| {
                    Err("external scene")
                })?;
        self.calls.push((selector, status));
        Ok(())
    }
    fn get_queue(
        &mut self,
        _: &mut ControlInitImage,
        _: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        Ok(0)
    }
    fn get_world(
        &mut self,
        _: &mut ControlInitImage,
        _: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        Ok(0)
    }
    fn device(&mut self, _: u32, _: u32) -> Result<&mut [u32; 18], Self::Error> {
        Err(ControlLinkError::External("unexpected device"))
    }
}

#[test]
fn loaded_scene_publishes_control_before_initialization_queries_it() {
    let (scene, mut loader) = load();
    assert_eq!(scene.words[1], 0);
    assert_eq!(loader.control[0x18 / 4], SCENE);
    assert_eq!(loader.control[0x38 / 4], 0);
    assert_eq!(loader.published_during_queries.len(), 5);
    assert!(loader
        .published_during_queries
        .iter()
        .all(|&(_, published)| published == 0));
    assert_eq!(loader.published_during_queries[4].0, CONTROL + 0xc);
    assert_eq!(scene.words[0x168 / 4], CONTROL + 0xc);
    assert_eq!(scene.words[0x328 / 4], scene.words[0x168 / 4]);

    let mut init = Init {
        link: ControlSceneLink {
            scene: &scene,
            scene_address: SCENE,
            control_address: CONTROL,
        },
        calls: Vec::new(),
    };
    let mut stack = X87Stack::EMPTY;
    initialize_interfaces_7830_4_0(
        &mut loader.control,
        NonZeroU32::new(CONTROL).unwrap(),
        &mut init,
        &mut stack,
    )
    .unwrap();
    assert_eq!(loader.control[0x38 / 4], scene.words[0x328 / 4]);
    assert!(init.calls.contains(&(0x204, 1)));
}

#[test]
fn collision_scene_control_and_release_share_one_allocation() {
    for queue_enabled in [false, true] {
        let (mut scene, mut loader) =
            load_with_collision(Some(CollisionFixture::new(queue_enabled)));
        let created = loader.collision.as_ref().unwrap().created.unwrap_or(0);
        let fixture = loader.collision.as_ref().unwrap();
        assert_eq!(fixture.queue_checks, 1);
        assert_eq!(fixture.queried.unwrap_or(0), created);
        assert_eq!(scene.words[0x170 / 4], created);
        assert_eq!(scene.words[0x238 / 4], created);
        assert_eq!(fixture.allocations.len(), if queue_enabled { 4 } else { 0 });

        {
            let mut init = Init {
                link: ControlSceneLink {
                    scene: &scene,
                    scene_address: SCENE,
                    control_address: CONTROL,
                },
                calls: Vec::new(),
            };
            let mut stack = X87Stack::EMPTY;
            initialize_interfaces_7830_4_0(
                &mut loader.control,
                NonZeroU32::new(CONTROL).unwrap(),
                &mut init,
                &mut stack,
            )
            .unwrap();
            assert!(init.calls.contains(&(0x28, u32::from(queue_enabled))));
        }
        assert_eq!(loader.control[0x34 / 4], created);
        if queue_enabled {
            assert!(loader.collision.as_ref().unwrap().heap.mapped(created));
        }

        destroy_agent_members_11b0(&mut loader, &mut scene).unwrap();
        let fixture = loader.collision.as_ref().unwrap();
        assert_eq!(fixture.released, queue_enabled.then_some(created));
        assert!(fixture.heap.blocks.is_empty());
        for &(_, _, address) in &fixture.allocations {
            assert!(!fixture.heap.mapped(address));
        }
        if queue_enabled {
            let addresses: Vec<_> = fixture
                .allocations
                .iter()
                .map(|&(_, _, address)| address)
                .collect();
            assert_eq!(addresses[0], created);
            assert_eq!(
                fixture.events,
                [
                    CollisionEvent::Delete {
                        site: 0x1f4b7,
                        address: addresses[2]
                    },
                    CollisionEvent::Holder {
                        site: 0x1f4cd,
                        address: addresses[3],
                        flags: 1
                    },
                    CollisionEvent::Delete {
                        site: 0x1f6d1,
                        address: addresses[3]
                    },
                    CollisionEvent::Delete {
                        site: 0x1f4d3,
                        address: addresses[1]
                    },
                    CollisionEvent::Delete {
                        site: 0x1f460,
                        address: created
                    },
                ]
            );
        } else {
            assert_eq!(created, 0);
            assert!(fixture.events.is_empty());
        }
        // Native destructors leave the published words in place after release.
        assert_eq!(scene.words[0x170 / 4], created);
        assert_eq!(scene.words[0x238 / 4], created);
        assert_eq!(loader.control[0x34 / 4], created);
        assert!(scene.names.storage.is_none());
    }
}

#[test]
fn scene_outer_delegates_and_preserves_external_effects() {
    let (mut scene, loader) = load();
    // Supply only the external-query boundary. This does not load an aggregated scene.
    scene.words[1] = EXTERNAL;
    let link = ControlSceneLink {
        scene: &scene,
        scene_address: SCENE,
        control_address: CONTROL,
    };
    let mut output = 0x1234;
    let mut stack = X87Stack::EMPTY;
    let result = link.query_77f0(
        loader.control[0x18 / 4],
        loader.control[0x4c / 4],
        0x204,
        &mut output,
        &mut stack,
        |receiver, selector, out, stack| {
            assert_eq!((receiver, selector, *out), (EXTERNAL, 0x204, 0x1234));
            *out = 0x5678;
            stack.fld_m32(0x3f80_0000);
            Ok::<_, &'static str>(0x89ab_cdef)
        },
    );
    assert_eq!(result, Ok(0x89ab_cdef));
    assert_eq!(output, 0x5678);
    assert_eq!(stack.fstp_m32(), 0x3f80_0000);
    assert_eq!(
        link.query_77f0(
            loader.control[0x18 / 4],
            loader.control[0x4c / 4],
            0x204,
            &mut output,
            &mut stack,
            |_, _, _, _| Err("external scene")
        ),
        Err(ControlLinkError::External("external scene"))
    );
    assert_eq!(output, 0x5678);
}
