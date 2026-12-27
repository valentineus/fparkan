//! Controlled deletion with a live parent scene and the published Building.

use super::*;
use fparkan_msh::animesh_agent::child_links::remove_agent_child_14;
use fparkan_msh::animesh_scene::{
    links::invalidate_scene_25a0, mesh_child_notification::MeshChildNotifications,
    scene_notify_1ba0_eax, sphere::mesh_sphere_14580,
};
use fparkan_terrain::{
    building_notification::{
        notify_building_34f00, BuildingNotificationCall, BuildingNotificationEntry,
        BuildingNotificationError, BuildingNotificationOutcome,
    },
    building_parent::invalidate_building_33570,
    building_query::query_33ab0_at,
    building_sphere::{sphere_330a0_in_frame, BuildingSphereOutcome, BuildingSphereRegisters},
};

const PARENT: u32 = 0x6200_0000;
const LIST: u32 = 0x6200_1000;
const STACK: u32 = 0x6600_0000;
const NOTIFY_FRAME: u32 = STACK + 0x1000;
const SET_FRAME: u32 = STACK + 0x1400;
const DIRTY_FRAME: u32 = STACK + 0x1800;
const QUERY_WORDS: [u32; 2] = [STACK + 0x800, STACK + 0x804];
const SCENE_TABLE: u32 = TERRAIN + 0x654f4;
const SPHERE_TABLE: u32 = TERRAIN + 0x6546c;
const MESH_PROVIDER: u32 = 0x6300_0000;
const MESH_PROVIDER_TABLE: u32 = ANIMESH + 0x2053c;
const TREE_NIL: u32 = 0x6301_0000;

fn sphere_call(
    heap: &mut Heap,
    stack: &mut X87Stack,
    call: BuildingNotificationCall,
) -> Result<u32, MshError> {
    assert_eq!(
        (call.site, call.receiver, call.method),
        (0x34fbe, BUILDING + 0x10, TERRAIN + 0x330a0)
    );
    let outcome = sphere_330a0_in_frame(heap, TERRAIN, call.esp, |heap, nested| {
        let mesh = nested.receiver;
        let mode = heap.word(nested.esp + 8, 0);
        let out = heap.word(nested.esp + 12, 0);
        assert_eq!(mesh, MESH_PROVIDER);
        assert_eq!(nested.method, ANIMESH + 0x14580);
        assert_eq!(
            (nested.eax, nested.ecx, nested.edx),
            (mesh, nested.table, mode)
        );
        assert_eq!(nested.esp, call.esp - 16);
        assert_eq!(heap.word(nested.esp + 4, 0), mesh);
        assert_eq!(heap.word(nested.esp, 0), TERRAIN + 0x330b7);
        assert_eq!(mode, 2);
        assert_eq!(out, NOTIFY_FRAME - 0xb8 + 0x14);
        let mut sphere = [0; 4];
        if mode == 2 {
            sphere[3] = heap.word(mesh + 0x11c, 0x145b5);
            for (i, (word, site)) in sphere[..3]
                .iter_mut()
                .zip([0x145bb, 0x145c5, 0x145cf])
                .enumerate()
            {
                *word = heap.word(mesh + 0x110 + 4 * i as u32, site);
            }
        } else {
            for (i, (word, site)) in sphere
                .iter_mut()
                .zip([0x14599, 0x1459d, 0x145a3, 0x145a9])
                .enumerate()
            {
                *word = heap.word(mesh + 0x110 + 4 * i as u32, site);
            }
        }
        let mut root = [0; 16];
        if mode == 2 {
            for (i, word) in root[..12].iter_mut().enumerate() {
                *word = heap.word(mesh + 0x160 + 4 * i as u32, 0x145ec);
            }
        }
        let mut result = [0; 4];
        let eax = mesh_sphere_14580(&sphere, &root, mode, &mut result, stack);
        for (i, word) in result.into_iter().enumerate() {
            heap.set_word(out + 4 * i as u32, word, 0);
        }
        // This fixture supplies volatile registers for the mesh return.
        Ok::<_, MshError>(BuildingSphereRegisters {
            eax,
            ecx: nested.ecx,
            edx: nested.edx,
            esp: nested.esp + 16,
            eip: heap.word(nested.esp, 0),
        })
    })
    .unwrap();
    match outcome {
        BuildingSphereOutcome::Returned(registers) => {
            assert_eq!(registers.esp, call.esp + 16);
            assert_eq!(registers.eip, TERRAIN + 0x34fc1);
            Ok(registers.eax)
        }
        BuildingSphereOutcome::Transferred(_) => panic!("transferred sphere return"),
    }
}

fn frame(heap: &mut Heap, at: u32, return_address: u32, args: &[u32]) {
    heap.set_word(at, return_address, 0);
    for (index, &arg) in args.iter().enumerate() {
        heap.set_word(at + 4 + index as u32 * 4, arg, 0);
    }
}

fn notification_entry(esp: u32) -> BuildingNotificationEntry {
    BuildingNotificationEntry {
        ebx: 1,
        ebp: 2,
        esi: 3,
        edi: 4,
        esp,
    }
}

#[derive(Default)]
struct ParentLinks {
    calls: Vec<(u32, u32, u32)>,
}

impl MeshChildrenHost for ParentLinks {
    type Error = MshError;
    fn register_cleanup(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
    ) -> Result<u32, MshError> {
        panic!("registration")
    }
    fn allocate(&mut self, _: &mut Heap, _: &mut X87Stack, _: u32) -> Result<u32, MshError> {
        panic!("allocation")
    }
    fn release(&mut self, _: &mut Heap, _: &mut X87Stack, _: u32) -> Result<(), MshError> {
        panic!("release")
    }
    fn sphere(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: &mut [u32; 4],
    ) -> Result<u32, MshError> {
        panic!("sphere")
    }
}

impl ChildLinksHost for ParentLinks {
    fn query_child(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
    ) -> Result<u32, MshError> {
        panic!("child query")
    }
}

impl MeshChildNotificationHost for ParentLinks {
    fn invalidate_scene(&mut self, _: &mut Heap, _: &mut X87Stack, _: u32) -> Result<(), MshError> {
        panic!("invalidation")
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
        panic!("subscriber")
    }
}

impl ParentLinks {
    fn query_building(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        method: u32,
        iid: u32,
        out: u32,
    ) -> u32 {
        assert_eq!((receiver, method), (BUILDING, TERRAIN + 0x33ab0));
        self.calls.push((0x33ab0, iid, receiver));
        let mut value = heap.word(out, 0);
        let eax = query_33ab0_at(
            heap,
            receiver,
            iid,
            &mut value,
            TERRAIN,
            |heap, mesh, method, iid, value, _| {
                assert_eq!((mesh, method), (AGENT + 0x130, ANIMESH + 0x12d0));
                self.calls.push((0x12d0, iid, mesh));
                query_secondary_12d0(iid, value, |offset| {
                    Ok::<_, ()>(heap.word(mesh + offset, 0))
                })
                .unwrap()
            },
        );
        heap.set_word(out, value, 0);
        eax
    }
}

impl SceneLinkHost for ParentLinks {
    fn link_report(&mut self, _: &mut Heap, _: &mut X87Stack, site: u32) -> Result<u32, MshError> {
        panic!("diagnostic {site:#x}")
    }

    fn set_parent_other(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        child: u32,
        method: u32,
        parent: u32,
        joint: u32,
        _entry_eax: u32,
        _: u32,
    ) -> Result<u32, MshError> {
        assert_eq!(
            (child, method, parent, joint),
            (BUILDING, TERRAIN + 0x33480, 0, u32::MAX)
        );
        self.calls.push((0x33480, parent, child));
        frame(heap, SET_FRAME, ANIMESH + 0x176cf, &[child, parent, joint]);
        let result = set_parent_33480(heap, TERRAIN, SET_FRAME, |heap, call| {
            assert_eq!(
                (call.receiver, call.table, call.method),
                (AGENT, AGENT_TABLE, ANIMESH + 0x17510)
            );
            let parent = heap.word(call.esp + 8, 0);
            let joint = heap.word(call.esp + 12, 0);
            let eax = set_parent_17510(
                heap,
                stack,
                self,
                ANIMESH,
                call.receiver,
                parent,
                joint,
                call.eax,
            )
            .unwrap();
            Ok::<_, ()>(BuildingParentRegisters {
                eax,
                ecx: call.ecx,
                edx: call.edx,
                esp: call.esp + 16,
                eip: heap.word(call.esp, 0),
            })
        })
        .unwrap();
        match result {
            BuildingParentOutcome::Returned(regs) => Ok(regs.eax),
            _ => panic!("transfer"),
        }
    }

    fn notify_scene_other(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        receiver: u32,
        method: u32,
        source: u32,
        kind: u32,
        _: u32,
        site: u32,
    ) -> Result<u32, MshError> {
        assert_eq!((receiver, method), (BUILDING, TERRAIN + 0x34f00));
        self.calls.push((0x34f00, kind, source));
        frame(
            heap,
            NOTIFY_FRAME,
            ANIMESH + site + 3,
            &[receiver, source, kind],
        );
        let result = notify_building_34f00(
            heap,
            TERRAIN,
            notification_entry(NOTIFY_FRAME),
            |heap, call| {
                if call.site == 0x34f27 {
                    assert_eq!(
                        (call.receiver, call.table, call.method),
                        (AGENT, AGENT_TABLE, ANIMESH + 0x1ba0)
                    );
                    let source = heap.word(call.esp + 8, 0);
                    let kind = heap.word(call.esp + 12, 0);
                    let mut calls = MeshChildNotifications::new(
                        heap,
                        stack,
                        self,
                        AGENT + 0x14,
                        QUERY_WORDS[0],
                        ANIMESH,
                    );
                    return scene_notify_1ba0_eax(
                        call.receiver,
                        source,
                        kind,
                        call.eax,
                        &mut calls,
                    );
                }
                if call.site == 0x34fbe {
                    return sphere_call(heap, stack, call);
                }
                let out = heap.word(call.esp + 4, 0);
                Ok(self.query_building(heap, call.receiver, call.method, call.edx, out))
            },
        );
        match result {
            Ok(BuildingNotificationOutcome::Returned(state)) => Ok(state.eax),
            other => panic!("building notification {other:?}"),
        }
    }

    fn dirty_other_eax(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        scene: u32,
        method: u32,
        _entry_eax: u32,
        site: u32,
    ) -> Result<u32, MshError> {
        assert_eq!((scene, method), (BUILDING, TERRAIN + 0x33570));
        self.calls.push((0x33570, scene, 0));
        frame(heap, DIRTY_FRAME, ANIMESH + site + 3, &[scene]);
        // The invalidation path does not inspect EDX. The dispatcher exposes
        // entry EAX only, so the fixture supplies a controlled EDX seed.
        let edx = 0;
        let result = invalidate_building_33570(heap, TERRAIN, DIRTY_FRAME, edx, |heap, call| {
            assert_eq!(
                (call.receiver, call.table, call.method),
                (AGENT, AGENT_TABLE, ANIMESH + 0x25a0)
            );
            let eax = invalidate_scene_25a0(heap, stack, self, ANIMESH, call.receiver).unwrap();
            Ok::<_, ()>(BuildingParentRegisters {
                eax,
                ecx: call.ecx,
                edx,
                esp: call.esp + 8,
                eip: heap.word(call.esp, 0),
            })
        })
        .unwrap();
        match result {
            BuildingParentOutcome::Returned(state) => Ok(state.eax),
            _ => panic!("transfer"),
        }
    }
}

struct ParentFixture {
    inner: Fixture,
    links: ParentLinks,
}

impl ParentFixture {
    fn new() -> Self {
        let mut inner = Fixture::new();
        let heap = &mut inner.heap;
        heap.blocks.insert(PARENT, vec![0; 0x7bc / 4]);
        heap.blocks.insert(LIST, vec![BUILDING; 10]);
        heap.blocks.insert(STACK, vec![0xcccc_cccc; 0x2000 / 4]);
        heap.blocks.insert(SCENE_TABLE, vec![0; 0x54 / 4]);
        heap.blocks.insert(SPHERE_TABLE, vec![0; 0x28 / 4]);
        for (address, value) in [
            (PARENT, AGENT_TABLE),
            (PARENT + 0x10, LIST),
            (PARENT + 0x14, 1),
            (PARENT + 0x18, 10),
            (PARENT + 0x198 + 6 * 4, PARENT),
            (AGENT + 8, PARENT),
            (AGENT + 0xc, u32::MAX),
            (TERRAIN + 0x6551c + 0x30, TERRAIN + 0x33570),
            (TERRAIN + 0x6551c + 0x50, TERRAIN + 0x34f00),
            (SCENE_TABLE, TERRAIN + 0x339f0),
            (SPHERE_TABLE + 0x24, TERRAIN + 0x330a0),
        ] {
            heap.set_word(address, value, 0);
        }
        for (offset, rva) in [(0x14, 0x1f80), (0x30, 0x25a0), (0x50, 0x1ba0)] {
            heap.set_word(AGENT_TABLE + offset, ANIMESH + rva, 0);
        }
        Self {
            inner,
            links: ParentLinks::default(),
        }
    }
}

impl DeletionContext for ParentFixture {
    fn pending_count(&mut self) -> u32 {
        self.inner.pending_count()
    }
    fn set_pending_count(&mut self, count: u32) {
        self.inner.set_pending_count(count)
    }
    fn pending(&mut self, index: u32) -> u32 {
        self.inner.pending(index)
    }
    fn set_pending(&mut self, index: u32, scene: u32) {
        self.inner.set_pending(index, scene)
    }
    fn delay(&mut self) -> u32 {
        self.inner.delay()
    }
    fn handler(&mut self) -> u32 {
        self.inner.handler()
    }
    fn queue(&mut self) -> u32 {
        self.inner.queue()
    }
    fn get_id(&mut self, scene: u32) -> u32 {
        self.inner.get_id(scene)
    }
    fn get_parent(&mut self, scene: u32) -> u32 {
        self.inner.get_parent(scene)
    }
    fn parent_vtable(&mut self, parent: u32) -> u32 {
        self.inner.heap.word(parent, 0)
    }
    fn detach(&mut self, parent: u32, scene: u32, entry_ecx: u32) -> u32 {
        remove_agent_child_14(
            &mut self.inner.heap,
            &mut self.inner.stack,
            &mut self.links,
            ANIMESH,
            AGENT + 0x14,
            QUERY_WORDS,
            parent,
            scene,
            entry_ecx,
            0x8868,
        )
        .unwrap()
    }
    fn callback(&mut self, handler: u32, id: u32, event: u32) -> u32 {
        self.inner.callback(handler, id, event)
    }
    fn unregister(&mut self, queue: u32, scene: u32) -> u32 {
        self.inner.unregister(queue, scene)
    }
    fn release(&mut self, scene: u32) -> u32 {
        self.inner.release(scene)
    }
}

#[test]
fn world_detaches_the_published_building_from_a_live_parent() {
    let mut fixture = ParentFixture::new();
    assert_eq!(delete_game_object_87e0(&mut fixture, BUILDING, 1), 0);
    assert_eq!(fixture.inner.calls, [0x33540, 0x334a0, 0x33540, 0x335b0]);
    assert_eq!(
        fixture.links.calls,
        [
            (0x33480, 0, BUILDING),
            (0x34f00, 7, PARENT),
            (0x33570, BUILDING, 0),
            (0x33570, BUILDING, 0),
        ]
    );
    assert_eq!(fixture.inner.heap.word(PARENT + 0x14, 0), 0);
    assert!(!fixture.inner.heap.mapped(AGENT));
    assert!(!fixture.inner.heap.mapped(BUILDING));
    assert_eq!(
        (fixture.inner.fs, fixture.inner.stack),
        (FS, X87Stack::EMPTY)
    );
}

#[test]
fn building_notification_queries_the_live_building_and_agent() {
    let mut fixture = ParentFixture::new();
    let heap = &mut fixture.inner.heap;
    heap.blocks.insert(MESH_PROVIDER, vec![0; 0x190 / 4]);
    heap.blocks.insert(MESH_PROVIDER_TABLE, vec![0; 0x28 / 4]);
    heap.blocks.insert(TREE_NIL, vec![0; 0x24 / 4]);
    heap.set_word(TERRAIN + 0x72698, TREE_NIL, 0);
    heap.set_word(HEADER + 4, TREE_NIL, 0);
    heap.set_word(MESH_PROVIDER, MESH_PROVIDER_TABLE, 0);
    heap.set_word(MESH_PROVIDER_TABLE + 0x24, ANIMESH + 0x14580, 0);
    heap.set_word(AGENT + 0x1f8, MESH_PROVIDER, 0);
    publish_agent_329c1(heap, &mut Queries, BUILDING, AGENT + 0x130, TERRAIN).unwrap();
    assert_eq!(heap.word(BUILDING + 0x2c, 0), MESH_PROVIDER);
    heap.set_word(BUILDING + 0x60, 1, 0);
    heap.set_word(BUILDING + 8, SCENE_TABLE, 0);
    heap.set_word(BUILDING + 0x10, SPHERE_TABLE, 0);
    let sphere = [0x3f80_0000, 0x4000_0000, 0x4040_0000, 0x4080_0000];
    let mesh = heap.word(BUILDING + 0x2c, 0);
    for (i, word) in sphere.into_iter().enumerate() {
        heap.set_word(mesh + 0x110 + 4 * i as u32, word, 0);
    }
    for i in [0, 5, 10] {
        heap.set_word(mesh + 0x160 + 4 * i, 0x3f80_0000, 0);
    }
    frame(
        heap,
        NOTIFY_FRAME,
        ANIMESH + 0x176fc,
        &[BUILDING, BUILDING, 3],
    );
    let result = notify_building_34f00(
        heap,
        TERRAIN,
        notification_entry(NOTIFY_FRAME),
        |heap, call| {
            if call.site == 0x34f27 {
                let mut calls = MeshChildNotifications::new(
                    heap,
                    &mut fixture.inner.stack,
                    &mut fixture.links,
                    AGENT + 0x14,
                    QUERY_WORDS[0],
                    ANIMESH,
                );
                return scene_notify_1ba0_eax(call.receiver, BUILDING, 3, call.eax, &mut calls);
            }
            if call.site == 0x34fbe {
                return sphere_call(heap, &mut fixture.inner.stack, call);
            }
            let out = heap.word(call.esp + 4, 0);
            Ok(fixture
                .links
                .query_building(heap, call.receiver, call.method, call.edx, out))
        },
    );
    assert!(matches!(
        result,
        Err(BuildingNotificationError::Unported { site: 0x3508c })
    ));
    assert_eq!(
        fixture.links.calls,
        [
            (0x33ab0, 0x18, BUILDING),
            (0x33ab0, 0x16, BUILDING),
            (0x12d0, 0x16, AGENT + 0x130)
        ]
    );
    assert_eq!(heap.word(NOTIFY_FRAME - 0xb8 + 0x6c, 0), BUILDING + 0x10);
    let frame = NOTIFY_FRAME - 0xb8;
    assert_eq!(
        (0..4)
            .map(|i| heap.word(frame - 32 + 4 * i, 0))
            .collect::<Vec<_>>(),
        [3, BUILDING, 0, 1]
    );
    for (i, word) in sphere.into_iter().enumerate() {
        assert_eq!(
            heap.word(NOTIFY_FRAME - 0xb8 + 0x14 + 4 * i as u32, 0),
            word
        );
    }
}
