use super::*;
use crate::{animesh_scene::scene_notify_1ba0, oracle};
use fparkan_x87::animesh::children::MeshChildrenHost;
use std::{path::PathBuf, process::Command};

const BASE: u32 = 0x24000000;
const MODULE: u32 = 0x10000000;
const SCENE: u32 = BASE + 0x600;
const TABLE: u32 = BASE + 0x800;
const OUT: u32 = 0x30000;
const SCENES: u32 = BASE + 0x400;
const PROVIDERS: u32 = BASE + 0x440;
const ALLOCATIONS: u32 = BASE + 0xa00;
const METHOD: u32 = 0xdec0de01;
const ARENA: usize = 1024;
const STEPS: usize = 4;
const EVENTS: usize = 24;
const REQUEST: usize = 7 * 4;
const RESPONSE: usize = (2 + STEPS * 8 + EVENTS * 4 + ARENA) * 4;
const SEQUENCES: [&[u32]; 4] = [&[2, 3], &[2, 2, 3, 3], &[3, 2, 3, 3], &[2, 3, 2, 3]];

struct Host {
    input: [u32; 7],
    events: Vec<[u32; 4]>,
    allocations: u32,
}

impl Host {
    fn event(&mut self, event: [u32; 4]) {
        assert!(self.events.len() < EVENTS);
        self.events.push(event);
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
        let ordinal = self.allocations;
        self.allocations += 1;
        self.event([1, bytes, ordinal, 0]);
        Ok(if (self.input[3] >> ordinal) & 1 != 0 {
            0
        } else {
            ALLOCATIONS + ordinal * 0x40
        })
    }

    fn release(&mut self, _: &mut Heap, _: &mut X87Stack, address: u32) -> Result<(), MshError> {
        self.event([2, address, 0, 0]);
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
        output: u32,
        site: u32,
    ) -> Result<u32, MshError> {
        assert_eq!(
            (scene, method, id, output, site),
            (SCENE, METHOD, 0x18, OUT, 0xb662)
        );
        self.event([3, scene, id, self.input[6]]);
        heap.set_word(output, self.input[6], site);
        Ok(self.input[2])
    }
}

impl MeshChildNotificationHost for Host {
    fn invalidate_scene(&mut self, _: &mut Heap, _: &mut X87Stack, _: u32) -> Result<(), MshError> {
        panic!("unexpected invalidation")
    }

    fn notify_other(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        subscriber: u32,
        method: u32,
        code: u32,
        packet: &mut [u32; 2],
    ) -> Result<(), MshError> {
        assert_eq!((code, packet[1]), (0x15, SCENE));
        self.event([4, subscriber, method, packet[0]]);
        Ok(())
    }
}

fn fixture(interface: u32, capacity: u32) -> Heap {
    let mut arena: Vec<u32> = (0..ARENA as u32).map(|i| 0xabc00000 + i).collect();
    let index = |address: u32| ((address - BASE) / 4) as usize;
    arena[0] = MODULE + 0x2057c;
    arena[1] = MODULE + 0x2053c;
    arena[2] = MODULE + 0x2050c;
    arena[index(BASE + 0x2c4)] = SCENES;
    arena[index(BASE + 0x2c8)] = 0;
    arena[index(BASE + 0x2cc)] = 4 * capacity;
    arena[index(BASE + 0x2d4)] = PROVIDERS;
    arena[index(BASE + 0x2d8)] = 0;
    arena[index(BASE + 0x2dc)] = 4 * capacity;
    arena[index(SCENE)] = TABLE;
    arena[index(SCENE + 0x140)] = BASE + 4 + 4 * interface;
    arena[index(SCENE + 0x158)] = 0;
    arena[index(SCENE + 0x170)] = 0;
    arena[index(TABLE)] = METHOD;
    let mut heap = Heap::default();
    heap.blocks.insert(BASE, arena);
    heap.blocks.insert(OUT, vec![0x87654321]);
    heap.blocks
        .insert(MODULE + 0x2053c, vec![0, 0, MODULE + 0x75b0]);
    heap.blocks
        .insert(MODULE + 0x2050c, vec![0, 0, MODULE + 0x75e0]);
    heap
}

fn execute(input: [u32; 7]) -> Vec<u32> {
    assert!(input[0] <= 1 && input[1] <= 1 && input[3] <= 7 && input[4] <= 3 && input[5] <= 2);
    let mut heap = fixture(input[0], input[5]);
    let index = |address: u32| ((address - BASE) / 4) as usize;
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x3f800000);
    let before = stack;
    let mut host = Host {
        input,
        events: Vec::new(),
        allocations: 0,
    };
    let mut output = vec![SEQUENCES[input[4] as usize].len() as u32, 0];
    let mut headers = [[0u32; 8]; STEPS];
    for (i, &kind) in SEQUENCES[input[4] as usize].iter().enumerate() {
        let eax = if input[1] == 0 {
            let mut calls =
                MeshChildNotifications::new(&mut heap, &mut stack, &mut host, BASE, OUT, MODULE);
            scene_notify_1ba0(SCENE, SCENE, kind, &mut calls).unwrap();
            u32::MAX
        } else {
            let dispatch = if input[0] == 0 {
                mesh_child_notify_75b0::<Host>
            } else {
                mesh_child_notify_75e0::<Host>
            };
            dispatch(
                &mut heap,
                &mut stack,
                BASE + 4 + 4 * input[0],
                0x15,
                &[kind, SCENE],
                OUT,
                &mut host,
            )
            .unwrap()
        };
        let arena = &heap.blocks[&BASE];
        headers[i] = [
            eax,
            arena[index(BASE + 0x2c8)],
            arena[index(BASE + 0x2d8)],
            arena[index(BASE + 0x2c4)],
            arena[index(BASE + 0x2d4)],
            arena[index(BASE + 0x2cc)],
            arena[index(BASE + 0x2dc)],
            host.events.len() as u32,
        ];
    }
    assert_eq!(stack, before);
    output[1] = host.events.len() as u32;
    output.extend(headers.into_iter().flatten());
    for i in 0..EVENTS {
        output.extend_from_slice(host.events.get(i).unwrap_or(&[0; 4]));
    }
    let mut snapshot = heap.blocks[&BASE].clone();
    snapshot[..3].copy_from_slice(&[0x2057c, 0x2053c, 0x2050c]);
    output.extend_from_slice(&snapshot);
    output
}

fn packet(input: [u32; 7]) -> Vec<u8> {
    let mut bytes: Vec<_> = input.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    let input =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap()));
    for (chunk, word) in bytes[REQUEST..].chunks_exact_mut(4).zip(execute(input)) {
        chunk.copy_from_slice(&word.to_le_bytes());
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_ANIMESH_SCENE_CHILD_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/animesh_scene_mesh_child.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut command = Command::new(exe);
    command.arg(root.join("AniMesh.dll")).current_dir(root);
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn scene_add_and_remove_use_the_same_owner_and_scene() {
    for interface in 0..=1 {
        let output = execute([interface, 0, 1, 0, 1, 1, 0x12345678]);
        let headers = &output[2..2 + STEPS * 8];
        assert_eq!([headers[1], headers[2]], [1, 1]);
        assert_eq!([headers[9], headers[10]], [2, 2]);
        assert_eq!([headers[17], headers[18]], [1, 1]);
        assert_eq!([headers[25], headers[26]], [0, 0]);
        let events = &output[2 + STEPS * 8..2 + STEPS * 8 + EVENTS * 4];
        assert_eq!(
            &events[..8],
            &[3, SCENE, 0x18, 0x12345678, 3, SCENE, 0x18, 0x12345678]
        );
    }
    for interface in 0..=1 {
        let mut heap = Heap::default();
        let mut stack = X87Stack::EMPTY;
        let mut host = Host {
            input: [0; 7],
            events: Vec::new(),
            allocations: 0,
        };
        let result = if interface == 0 {
            mesh_child_notify_75b0(
                &mut heap,
                &mut stack,
                BASE + 4,
                0x15,
                &[9, SCENE],
                OUT,
                &mut host,
            )
        } else {
            mesh_child_notify_75e0(
                &mut heap,
                &mut stack,
                BASE + 8,
                0x15,
                &[9, SCENE],
                OUT,
                &mut host,
            )
        };
        assert!(result.is_err());
        assert!(host.events.is_empty());
    }
}

#[test]
fn broadcast_preserves_the_mesh_child_return() {
    use crate::animesh_scene::scene_notify_1ba0_eax;

    let make_host = || Host {
        input: [0, 0, 0x8000_0000, 0, 1, 1, 0x1234_5678],
        events: Vec::new(),
        allocations: 0,
    };
    let mut direct_heap = fixture(0, 1);
    let mut broadcast_heap = fixture(0, 1);
    let mut direct_stack = X87Stack::EMPTY;
    let mut broadcast_stack = X87Stack::EMPTY;
    let mut direct_host = make_host();
    let mut broadcast_host = make_host();
    let direct = mesh_child_notify_75b0(
        &mut direct_heap,
        &mut direct_stack,
        BASE + 4,
        0x15,
        &[2, SCENE],
        OUT,
        &mut direct_host,
    )
    .unwrap();
    let mut calls = MeshChildNotifications::new(
        &mut broadcast_heap,
        &mut broadcast_stack,
        &mut broadcast_host,
        BASE,
        OUT,
        MODULE,
    );
    let broadcast = scene_notify_1ba0_eax(SCENE, SCENE, 2, 0xfeed_face, &mut calls).unwrap();
    assert_eq!(direct, 0x1234_5678);
    assert_eq!(broadcast, direct);
    assert_eq!(broadcast_heap.blocks, direct_heap.blocks);
    assert_eq!(broadcast_stack, direct_stack);
    assert_eq!(broadcast_host.events, direct_host.events);
}

#[test]
fn replaced_virtual_slot_is_forwarded_without_touching_child_lists() {
    for (table, method) in [
        (MODULE + 0x20600, MODULE + 0x1234),
        (MODULE + 0x2050c, MODULE + 0x75e0),
    ] {
        let mut heap = fixture(0, 1);
        heap.blocks
            .insert(MODULE + 0x20600, vec![0, 0, MODULE + 0x1234]);
        heap.set_word(BASE + 4, table, 0);
        let before = heap.blocks.clone();
        let mut stack = X87Stack::EMPTY;
        let mut host = Host {
            input: [0; 7],
            events: Vec::new(),
            allocations: 0,
        };
        let mut calls =
            MeshChildNotifications::new(&mut heap, &mut stack, &mut host, BASE, OUT, MODULE);
        scene_notify_1ba0(SCENE, SCENE, 2, &mut calls).unwrap();
        assert_eq!(host.events, [[4, BASE + 4, method, 2]]);
        assert_eq!(heap.blocks, before);
    }
}

#[test]
#[ignore = "requires the GOG AniMesh.dll and the x86 scene-child oracle"]
fn scene_chain_matches_native() {
    let mut cases = Vec::new();
    for interface in 0..=1 {
        for direct in 0..=1 {
            for query in [0, 0x80000000] {
                for fail in 0..=7 {
                    for sequence in 0..=3 {
                        for capacity in 0..=2 {
                            for value in [0, 0x12345678] {
                                cases.push(packet([
                                    interface, direct, query, fail, sequence, capacity, value,
                                ]));
                            }
                        }
                    }
                }
            }
        }
    }
    for (input, (_, expected)) in cases.iter().zip(original(&cases)) {
        let mut actual = input.clone();
        run(&mut actual);
        if let Some(i) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
            panic!(
                "input {:02x?}, byte {i:#x}: Rust {:02x}, native {:02x}",
                &input[..REQUEST],
                actual[i],
                expected[i]
            );
        }
    }
}
