//! Controlled World3D deletion through the building's published scene.

use fparkan_msh::animesh_agent::destroy::{
    destroy_agent_1190, release_secondary_1300, AgentDestroyHost,
};
use fparkan_msh::animesh_scene::{
    links::{parent_17570, set_parent_17510, SceneLinkHost},
    mesh_child_notification::MeshChildNotificationHost,
    query::query_secondary_12d0,
    SceneStateWord,
};
use fparkan_msh::MshError;
use fparkan_terrain::building_agent::{publish_agent_329c1, AgentDiagnostic, BuildingAgentCalls};
use fparkan_terrain::building_identity::identity_33540;
use fparkan_terrain::building_parent::{
    get_parent_334a0, set_parent_33480, BuildingParentOutcome, BuildingParentRegisters,
};
use fparkan_terrain::building_release::{
    dispatch_335b0::{release_building_slot_4, BuildingDispatchOutcome},
    normal_33280::BuildingReleaseEntry,
};
use fparkan_world::registry::deletion::{delete_game_object_87e0, DeletionContext};
use fparkan_x87::{
    animesh::{child_links::ChildLinksHost, children::MeshChildrenHost},
    ngi32::driver::Heap,
    X87Stack,
};
use std::cell::RefCell;

const TERRAIN: u32 = 0x2000_0000;
const ANIMESH: u32 = 0x1000_0000;
const WORLD: u32 = 0x3000_0000;
const BUILDING: u32 = 0x10000;
const AGENT: u32 = 0x6000_0000;
const AGENT_TABLE: u32 = ANIMESH + 0x201d4;
const SECONDARY_TABLE: u32 = ANIMESH + 0x201cc;
const IFACE1: u32 = 0x6100_0000;
const IFACE2: u32 = 0x6100_1000;
const TABLE1: u32 = 0x6100_2000;
const TABLE2: u32 = 0x6100_3000;
const HEADER: u32 = 0x6100_4000;
const FRAME: u32 = 0x6500_0100;
const FS: u32 = 0x1357_2468;

struct Queries;
impl BuildingAgentCalls for Queries {
    type Error = &'static str;
    fn query(
        &mut self,
        heap: &mut Heap,
        receiver: u32,
        method: u32,
        iid: u32,
        out: u32,
    ) -> Result<u32, Self::Error> {
        assert_eq!((receiver, method), (AGENT + 0x130, ANIMESH + 0x12d0));
        let mut value = heap.word(out, 0);
        let eax = query_secondary_12d0(iid, &mut value, |offset| {
            Ok::<_, &'static str>(heap.word(receiver + offset, 0))
        })?;
        heap.set_word(out, value, 0);
        Ok(eax)
    }
    fn diagnostic_4fe60(&mut self, _: &mut Heap, _: AgentDiagnostic) -> Result<(), Self::Error> {
        panic!("unexpected publication diagnostic")
    }
}

struct HeapDestroy<'a>(&'a mut Heap);
impl AgentDestroyHost for HeapDestroy<'_> {
    type Agent = u32;
    type Error = &'static str;
    fn object_address(&self, agent: &u32) -> u32 {
        *agent
    }
    fn word(&mut self, agent: &u32, offset: u32) -> Result<u32, Self::Error> {
        Ok(self.0.word(*agent + offset, 0))
    }
    fn set_vtable(&mut self, agent: &mut u32, offset: u32, table: u32) -> Result<(), Self::Error> {
        self.0.set_word(*agent + offset, ANIMESH + table, 0);
        Ok(())
    }
    fn child_word(&mut self, _: u32, _: u32) -> Result<u32, Self::Error> {
        panic!("unexpected child")
    }
    fn delete_game_object(&mut self, _: &mut u32, _: u32, _: u32) -> Result<(), Self::Error> {
        panic!("unexpected child deletion")
    }
    fn destroy_interface(&mut self, _: &mut u32, _: u32) -> Result<(), Self::Error> {
        panic!("unexpected member")
    }
    fn delete_allocation(&mut self, _: &mut u32, address: u32) -> Result<(), Self::Error> {
        assert_eq!(address, AGENT);
        assert!(self.0.blocks.remove(&address).is_some());
        Ok(())
    }
}

// The controlled parent-clear call has no query or diagnostic. Other external
// boundaries remain explicit failures in this fixture.
struct Links;
impl MeshChildrenHost for Links {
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
impl ChildLinksHost for Links {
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
impl MeshChildNotificationHost for Links {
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
        panic!("notification")
    }
}
impl SceneLinkHost for Links {
    fn link_report(&mut self, _: &mut Heap, _: &mut X87Stack, _: u32) -> Result<u32, MshError> {
        panic!("diagnostic")
    }
}

struct Fixture {
    heap: Heap,
    stack: X87Stack,
    fs: u32,
    calls: Vec<u32>,
}

impl Fixture {
    fn new() -> Self {
        let mut heap = Heap::default();
        heap.blocks.insert(BUILDING, vec![0; 0x118 / 4]);
        heap.blocks.insert(AGENT, vec![0; 0x7bc / 4]);
        heap.blocks.insert(FRAME - 0x80, vec![0; 0x100 / 4]);
        heap.blocks
            .insert(SECONDARY_TABLE, vec![ANIMESH + 0x12d0, ANIMESH + 0x1300]);
        heap.blocks.insert(AGENT_TABLE, vec![0; 0x5c / 4]);
        for (offset, rva) in [
            (0, 0x1320),
            (4, 0x17500),
            (8, 0x17510),
            (0xc, 0x17570),
            (0x14, 0x1f80),
            (0x24, 0x17d60),
            (0x58, 0x1190),
        ] {
            heap.set_word(AGENT_TABLE + offset, ANIMESH + rva, 0);
        }
        heap.set_word(AGENT, AGENT_TABLE, 0);
        heap.set_word(AGENT + 0x130, SECONDARY_TABLE, 0);
        for (index, iid) in [6u32, 0x18, 0xb, 0xa, 0xd, 0x20, 0x202, 0x16]
            .into_iter()
            .enumerate()
        {
            let slot = 0x130 + 0x68 + ((iid >> 8) * 48 + (iid & 0xff)) * 4;
            let pointer = if iid == 6 {
                AGENT
            } else {
                AGENT + 0x400 + index as u32 * 4
            };
            heap.set_word(AGENT + slot, pointer, 0);
        }
        publish_agent_329c1(&mut heap, &mut Queries, BUILDING, AGENT + 0x130, TERRAIN).unwrap();
        assert_eq!(heap.word(BUILDING + 0x30, 0), AGENT);
        heap.blocks.insert(TERRAIN + 0x6551c, vec![0; 0x54 / 4]);
        for (offset, rva) in [
            (0, 0x33ab0),
            (4, 0x335b0),
            (8, 0x33480),
            (0xc, 0x334a0),
            (0x24, 0x33540),
        ] {
            heap.set_word(TERRAIN + 0x6551c + offset, TERRAIN + rva, 0);
        }
        heap.set_word(BUILDING, TERRAIN + 0x6551c, 0);
        heap.blocks.insert(IFACE1, vec![TABLE1]);
        heap.blocks.insert(IFACE2, vec![TABLE2]);
        heap.blocks.insert(TABLE1, vec![0, 0x1111]);
        heap.blocks.insert(TABLE2, vec![0, 0x2222]);
        heap.blocks.insert(HEADER, vec![HEADER, 0, HEADER]);
        heap.blocks.insert(TERRAIN + 0x72694, vec![2, 0]);
        for (offset, value) in [(0xc4, IFACE1), (0xc0, IFACE2), (0x108, HEADER)] {
            heap.set_word(BUILDING + offset, value, 0);
        }
        Self {
            heap,
            stack: X87Stack::EMPTY,
            fs: FS,
            calls: Vec::new(),
        }
    }

    fn frame(&mut self, return_address: u32, arguments: &[u32]) {
        self.heap.set_word(FRAME, return_address, 0);
        for (i, &arg) in arguments.iter().enumerate() {
            self.heap.set_word(FRAME + 4 + i as u32 * 4, arg, 0);
        }
    }

    fn slot(&self, scene: u32, slot: u32) -> u32 {
        let table = self.heap.word(scene, 0);
        self.heap.word(table + slot, 0)
    }
}

impl DeletionContext for Fixture {
    fn pending_count(&mut self) -> u32 {
        0
    }
    fn set_pending_count(&mut self, _: u32) {
        panic!("pending count")
    }
    fn pending(&mut self, _: u32) -> u32 {
        panic!("pending")
    }
    fn set_pending(&mut self, _: u32, _: u32) {
        panic!("pending")
    }
    fn delay(&mut self) -> u32 {
        panic!("delay")
    }
    fn handler(&mut self) -> u32 {
        panic!("handler")
    }
    fn queue(&mut self) -> u32 {
        panic!("queue")
    }
    fn get_id(&mut self, scene: u32) -> u32 {
        assert_eq!(self.slot(scene, 0x24), TERRAIN + 0x33540);
        self.calls.push(0x33540);
        identity_33540(
            &mut self.heap,
            &mut self.stack,
            scene,
            0,
            |heap, _, receiver, table, method, _| {
                assert_eq!(
                    (receiver, table, method),
                    (AGENT, AGENT_TABLE, ANIMESH + 0x17d60)
                );
                SceneStateWord::from_scene_17d60(&heap.blocks[&receiver]).unwrap()
            },
        )
    }
    fn get_parent(&mut self, scene: u32) -> u32 {
        assert_eq!(self.slot(scene, 0xc), TERRAIN + 0x334a0);
        self.calls.push(0x334a0);
        self.frame(WORLD + 0x8864, &[scene]);
        let result = get_parent_334a0(&mut self.heap, TERRAIN, FRAME, 0, |heap, call| {
            assert_eq!(
                (call.receiver, call.table, call.method),
                (AGENT, AGENT_TABLE, ANIMESH + 0x17570)
            );
            let eax = parent_17570(heap, call.receiver);
            Ok::<_, ()>(BuildingParentRegisters {
                eax,
                ecx: call.ecx,
                edx: call.edx,
                esp: call.esp + 8,
                eip: heap.word(call.esp, 0x17577),
            })
        })
        .unwrap();
        match result {
            BuildingParentOutcome::Returned(regs) => regs.eax,
            _ => panic!("transfer"),
        }
    }
    fn parent_vtable(&mut self, _: u32) -> u32 {
        panic!("parent")
    }
    fn detach(&mut self, _: u32, _: u32, _: u32) -> u32 {
        panic!("detach")
    }
    fn callback(&mut self, _: u32, _: u32, _: u32) -> u32 {
        panic!("callback")
    }
    fn unregister(&mut self, _: u32, _: u32) -> u32 {
        panic!("unregister")
    }
    fn release(&mut self, scene: u32) -> u32 {
        assert_eq!(self.slot(scene, 4), TERRAIN + 0x335b0);
        self.calls.push(0x335b0);
        self.frame(WORLD + 0x8891, &[]);
        let frees = RefCell::new(Vec::new());
        let result = release_building_slot_4(
            &mut self.heap,
            TERRAIN,
            BuildingReleaseEntry {
                ecx: scene,
                ebx: 1,
                esi: 2,
                edi: 3,
                esp: FRAME,
            },
            WORLD + 0x888e,
            &mut self.fs,
            |heap, _, block, site| {
                frees.borrow_mut().push((site, block));
                if site == 0x369c1 || site == 0x335bd {
                    assert!(heap.blocks.remove(&block).is_some());
                }
                Ok::<_, &'static str>(0)
            },
            |heap, _, receiver, table, method| {
                if receiver == AGENT + 0x130 {
                    assert_eq!((table, method), (SECONDARY_TABLE, ANIMESH + 0x1300));
                    release_secondary_1300(heap, receiver, |heap, owner, table, method, flags| {
                        assert_eq!(
                            (owner, table, method, flags),
                            (AGENT, AGENT_TABLE, ANIMESH + 0x1190, 1)
                        );
                        destroy_agent_1190(&mut HeapDestroy(heap), &mut { owner }, flags)
                    })
                    .map_err(|_| "secondary")
                } else {
                    assert!(matches!(
                        (receiver, table, method),
                        (IFACE1, TABLE1, 0x1111) | (IFACE2, TABLE2, 0x2222)
                    ));
                    Ok(0)
                }
            },
        )
        .unwrap();
        assert_eq!(
            frees.into_inner(),
            [
                (0x333a0, 0),
                (0x333ac, 0),
                (0x369c1, HEADER),
                (0x335bd, BUILDING)
            ]
        );
        match result {
            BuildingDispatchOutcome::Returned(regs) => regs.eax,
            _ => panic!("transfer"),
        }
    }
}

#[test]
fn world_deletes_the_published_building_with_zero_id_and_parent() {
    let mut fixture = Fixture::new();
    assert_eq!(delete_game_object_87e0(&mut fixture, BUILDING, 1), 0);
    assert_eq!(fixture.calls, [0x33540, 0x334a0, 0x33540, 0x335b0]);
    assert_eq!((fixture.fs, fixture.stack), (FS, X87Stack::EMPTY));
    assert!(!fixture.heap.mapped(AGENT));
    assert!(!fixture.heap.mapped(BUILDING));
}

#[test]
fn building_parent_clear_uses_the_published_agent() {
    let mut fixture = Fixture::new();
    fixture.frame(ANIMESH + 0x176cf, &[BUILDING, 0, u32::MAX]);
    let result = set_parent_33480(&mut fixture.heap, TERRAIN, FRAME, |heap, call| {
        assert_eq!(
            (call.receiver, call.table, call.method, call.eax, call.edx),
            (AGENT, AGENT_TABLE, ANIMESH + 0x17510, AGENT, 0)
        );
        let parent = heap.word(call.esp + 8, 0);
        let joint = heap.word(call.esp + 12, 0);
        let eax = set_parent_17510(
            heap,
            &mut fixture.stack,
            &mut Links,
            ANIMESH,
            call.receiver,
            parent,
            joint,
            call.eax,
        )
        .unwrap();
        Ok::<_, ()>(BuildingParentRegisters {
            eax,
            ecx: parent,
            edx: call.edx,
            esp: call.esp + 16,
            eip: heap.word(call.esp, 0x17565),
        })
    })
    .unwrap();
    assert!(
        matches!(result, BuildingParentOutcome::Returned(regs) if regs.eax == AGENT && regs.eip == ANIMESH + 0x176cf)
    );
    assert_eq!(fixture.heap.word(AGENT + 8, 0), 0);
    assert_eq!(fixture.heap.word(AGENT + 0x128, 0), 0);
    assert_eq!(fixture.heap.word(AGENT + 0xc, 0), u32::MAX);
}

mod parent;
