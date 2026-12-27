use super::*;
use std::{path::PathBuf, process::Command};

const BASE: u32 = 0x24000000;
const MODULE: u32 = 0x10000000;
const PARENT: u32 = BASE + 0x100;
const CHILD: u32 = BASE + 0x900;
const MESH: u32 = BASE + 0x1100;
const TABLE: u32 = BASE + 0x1500;
const OTHER_TABLE: u32 = BASE + 0x1680;
const OTHER: u32 = BASE + 0x1700;
const PROVIDER: u32 = BASE + 0x1800;
const LIST: u32 = BASE + 0x1900;
const SCENES: u32 = BASE + 0x1a00;
const PROVIDERS: u32 = BASE + 0x1b00;
const ALLOCATION: u32 = BASE + 0x1c00;
const QUERY_WORDS: [u32; 2] = [0x25000000, 0x25000004];
const QUERY_METHOD: u32 = 0xface0001;
const OTHER_METHOD: u32 = 0xface0002;
const ARENA: usize = 4096;
const EVENTS: usize = 32;
const EVENT_WORDS: usize = 6;
const REQUEST: usize = 8;
const RESPONSE: usize = (4 + EVENTS * EVENT_WORDS + 2 * ARENA) * 4;

struct Host {
    flags: u32,
    events: Vec<[u32; EVENT_WORDS]>,
    allocations: u32,
    queries: u32,
    replace_table_on_query: bool,
}

impl Host {
    fn event(&mut self, row: [u32; EVENT_WORDS]) {
        assert!(self.events.len() < EVENTS);
        self.events.push(row);
    }

    fn query(
        &mut self,
        heap: &mut Heap,
        scene: u32,
        id: u32,
        mut out: LinkQueryOutput<'_>,
        site: u32,
    ) -> u32 {
        let before = if id == 0x18 {
            0
        } else {
            match &out {
                LinkQueryOutput::Local(value) => **value,
                LinkQueryOutput::Field(address) => heap.word(*address, site),
            }
        };
        self.event([1, scene, id, before, 0, 0]);
        match id {
            6 => {
                out.write(heap, scene, site);
                self.queries += 1;
                u32::from(self.flags & if self.queries % 2 == 1 { 16 } else { 32 } == 0)
            }
            0xb | 0x18 => {
                if self.flags & if id == 0xb { 8 } else { 4 } != 0 {
                    0
                } else {
                    out.write(heap, PROVIDER, site);
                    0x80000001
                }
            }
            _ => panic!("unexpected query {id:#x}"),
        }
    }
}

impl MeshChildrenHost for Host {
    type Error = MshError;

    fn register_cleanup(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
    ) -> Result<u32, MshError> {
        panic!("unexpected registration")
    }

    fn allocate(&mut self, _: &mut Heap, _: &mut X87Stack, bytes: u32) -> Result<u32, MshError> {
        let address = ALLOCATION + self.allocations * 0x80;
        self.allocations += 1;
        self.event([3, bytes, address, 0, 0, 0]);
        Ok(address)
    }

    fn release(&mut self, _: &mut Heap, _: &mut X87Stack, address: u32) -> Result<(), MshError> {
        self.event([4, address, 0, 0, 0, 0]);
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
        panic!("unexpected sphere")
    }
}

impl ChildLinksHost for Host {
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
        assert_eq!(method, QUERY_METHOD);
        let result = self.query(heap, scene, id, LinkQueryOutput::Field(out), site);
        if self.replace_table_on_query {
            heap.set_word(PARENT, OTHER_TABLE, site);
        }
        Ok(result)
    }
}

impl MeshChildNotificationHost for Host {
    fn invalidate_scene(&mut self, _: &mut Heap, _: &mut X87Stack, _: u32) -> Result<(), MshError> {
        panic!("unexpected invalidation")
    }

    fn notify_other(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        subscriber: u32,
        method: u32,
        code: u32,
        packet: &mut [u32; 2],
    ) -> Result<(), MshError> {
        self.notify_other_eax(heap, stack, subscriber, method, code, packet)
            .map(|_| ())
    }

    fn notify_other_eax(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        subscriber: u32,
        method: u32,
        code: u32,
        packet: &mut [u32; 2],
    ) -> Result<Option<u32>, MshError> {
        assert_eq!(method, OTHER_METHOD);
        self.event([5, subscriber, code, packet[0], packet[1], 0]);
        Ok(Some(0xdead0000 | packet[0]))
    }
}

impl SceneLinkHost for Host {
    fn link_report(&mut self, _: &mut Heap, _: &mut X87Stack, site: u32) -> Result<u32, MshError> {
        self.event([2, site, 0, 0, 0, 0]);
        Ok(0x68000000 | site)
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
        assert_eq!(method, QUERY_METHOD);
        Ok(self.query(heap, scene, id, out, site))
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
        self.event([6, receiver, method, source, kind, eax]);
        Ok(0x87654321)
    }
}

fn fixture(flags: u32) -> Heap {
    let mut arena: Vec<u32> = (0..ARENA as u32).map(|i| 0xbaad0000 + i).collect();
    let mut field = |address: u32, value: u32| arena[((address - BASE) / 4) as usize] = value;
    for object in [PARENT, CHILD] {
        field(object, TABLE);
        field(object + 4, 0);
        field(
            object + 8,
            if object == CHILD && flags & 64 != 0 {
                PARENT
            } else {
                0
            },
        );
        field(object + 0xc, u32::MAX);
        field(
            object + 0x10,
            if object == PARENT && flags & 1 == 0 {
                LIST
            } else {
                0
            },
        );
        field(object + 0x14, 0);
        field(
            object + 0x18,
            if object == PARENT && flags & 1 == 0 {
                10
            } else {
                0
            },
        );
        field(object + 0x128, 0);
        field(object + 0x12c, 0);
        field(
            object + 0x140,
            if object == PARENT {
                MESH + 4
            } else if flags & 2 != 0 {
                OTHER
            } else {
                0
            },
        );
        field(object + 0x158, 0);
        field(object + 0x170, 0);
        if flags & 0x100 != 0 {
            field(object + 0x198 + 6 * 4, object);
            field(
                object + 0x198 + 0xb * 4,
                if flags & 8 != 0 { 0 } else { PROVIDER },
            );
            field(
                object + 0x198 + 0x18 * 4,
                if flags & 4 != 0 { 0 } else { PROVIDER },
            );
        }
    }
    field(
        TABLE,
        if flags & 0x100 != 0 {
            MODULE + 0x1320
        } else if flags & 0x80 != 0 {
            MODULE + 0x174c0
        } else {
            QUERY_METHOD
        },
    );
    field(TABLE + 8, MODULE + 0x17510);
    field(TABLE + 0xc, MODULE + 0x17570);
    field(TABLE + 0x30, MODULE + 0x25a0);
    field(TABLE + 0x50, MODULE + 0x1ba0);
    field(OTHER, OTHER_TABLE);
    field(OTHER_TABLE + 8, OTHER_METHOD);
    field(MESH, MODULE + 0x2057c);
    field(MESH + 4, MODULE + 0x2053c);
    field(MESH + 8, MODULE + 0x2050c);
    field(MESH + 0x2c4, SCENES);
    field(MESH + 0x2c8, 0);
    field(MESH + 0x2cc, 4);
    field(MESH + 0x2d4, PROVIDERS);
    field(MESH + 0x2d8, 0);
    field(MESH + 0x2dc, 4);
    let mut heap = Heap::default();
    heap.blocks.insert(BASE, arena);
    heap.blocks.insert(QUERY_WORDS[0], vec![0; 2]);
    heap.blocks
        .insert(MODULE + 0x2053c, vec![0, 0, MODULE + 0x75b0]);
    heap.blocks
        .insert(MODULE + 0x2050c, vec![0, 0, MODULE + 0x75e0]);
    heap
}

fn execute(flags: u32, joint: u32) -> Vec<u32> {
    assert!(flags <= 0x1ff && flags & 0x180 != 0x180);
    let mut heap = fixture(flags);
    let mut stack = X87Stack::EMPTY;
    let mut host = Host {
        flags,
        events: Vec::new(),
        allocations: 0,
        queries: 0,
        replace_table_on_query: false,
    };
    let attached = attach_scene_child_17580(
        &mut heap,
        &mut stack,
        &mut host,
        MODULE,
        MESH,
        QUERY_WORDS,
        PARENT,
        CHILD,
        joint,
        CHILD,
    )
    .unwrap();
    let after_attach = heap.blocks[&BASE].clone();
    let attach_events = host.events.len() as u32;
    let detached = detach_scene_child_17680(
        &mut heap,
        &mut stack,
        &mut host,
        MODULE,
        MESH,
        QUERY_WORDS,
        PARENT,
        CHILD,
        CHILD,
    )
    .unwrap();
    assert_eq!(stack, X87Stack::EMPTY);
    let mut output = vec![attached, detached, attach_events, host.events.len() as u32];
    for i in 0..EVENTS {
        output.extend_from_slice(host.events.get(i).unwrap_or(&[0; EVENT_WORDS]));
    }
    output.extend(after_attach);
    output.extend_from_slice(&heap.blocks[&BASE]);
    output
}

#[test]
fn attach_detach_preserves_live_notifications() {
    for flags in [0, 1, 2, 4, 8, 16, 32, 64, 0x80, 0x100, 0x14f] {
        for joint in [0, u32::MAX] {
            let output = execute(flags, joint);
            assert_eq!(output[1], 1);
            assert!(output[2] <= output[3]);
        }
    }
}

#[test]
fn notification_reads_the_current_table_after_a_callback() {
    let mut heap = fixture(0);
    heap.set_word(OTHER_TABLE + 0x50, OTHER_METHOD, 0);
    let mut stack = X87Stack::EMPTY;
    let mut host = Host {
        flags: 0,
        events: Vec::new(),
        allocations: 0,
        queries: 0,
        replace_table_on_query: true,
    };
    let mut calls = Calls {
        host: &mut host,
        stack: &mut stack,
        base: MODULE,
        owner: MESH,
        query_words: QUERY_WORDS,
        query_index: 0,
        notify_index: 0,
        attaching: true,
    };
    assert_eq!(calls.notify(&mut heap, PARENT, CHILD, 2).unwrap(), PROVIDER);
    assert_eq!(heap.word(PARENT, 0), OTHER_TABLE);
    assert_eq!(
        calls.notify(&mut heap, PARENT, CHILD, 2).unwrap(),
        0x87654321
    );
    assert_eq!(
        host.events.last(),
        Some(&[6, PARENT, OTHER_METHOD, CHILD, 2, PARENT])
    );
}

#[test]
#[ignore = "requires GOG AniMesh.dll and the x86 scene-link-chain oracle"]
fn scene_link_chain_matches_original() {
    let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/animesh_scene_link_chain.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let cases: Vec<_> = (0..=0x1ff)
        .filter(|flags| flags & 0x180 != 0x180)
        .flat_map(|flags| [0, u32::MAX].map(|joint| (flags, joint)))
        .collect();
    let inputs: Vec<Vec<u8>> = cases
        .iter()
        .map(|&(flags, joint)| {
            let mut bytes: Vec<_> = [flags, joint]
                .iter()
                .flat_map(|word| word.to_le_bytes())
                .collect();
            bytes.resize(REQUEST + RESPONSE, 0);
            bytes
        })
        .collect();
    let mut command = Command::new(exe);
    command.arg(root.join("AniMesh.dll")).current_dir(root);
    let results = crate::oracle::standalone_results(command, REQUEST, RESPONSE, &inputs);
    assert_eq!(results.len(), cases.len());
    for ((flags, joint), (status, bytes)) in cases.into_iter().zip(results) {
        assert_eq!(status, 0);
        let native: Vec<_> = bytes[REQUEST..]
            .chunks_exact(4)
            .map(|chunk| u32::from_le_bytes(chunk.try_into().unwrap()))
            .collect();
        let rust = execute(flags, joint);
        assert_eq!(native.len(), rust.len());
        if let Some(i) = native.iter().zip(&rust).position(|(a, b)| a != b) {
            panic!(
                "flags {flags:#x}, joint {joint:#x}, word {i:#x}: native {:#x}, Rust {:#x}",
                native[i], rust[i]
            );
        }
    }
}
