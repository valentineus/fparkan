use super::*;

const SCENE: u32 = 0x10000;
const SECOND: u32 = 0x10100;
const BUILDING: u32 = 0x10200;
const BEFORE: u32 = 0x11000;
const AFTER: u32 = 0x11100;
const SECOND_TABLE: u32 = 0x11200;
const A: u32 = 0x20000;
const B: u32 = 0x20100;
const OUT: u32 = 0x20200;
const QUERY: u32 = 1;
const SEARCH: u32 = 2;
const BASE: u32 = 3;
const MESH: u32 = 4;
const POISON: u32 = 5;
const WORDS: usize = 27;
const RESPONSE: usize = WORDS * 4 + 80;

fn put(heap: &mut Heap, address: u32, value: u32) {
    heap.try_store_u32(address, value).unwrap();
}

fn get(heap: &Heap, address: u32) -> u32 {
    heap.word(address, 0)
}

fn slot(heap: &Heap, scene: u32, offset: u32) -> u32 {
    get(heap, get(heap, scene) + offset)
}

fn token(scene: u32) -> u32 {
    match scene {
        SCENE => 1,
        SECOND => 2,
        _ => panic!("unknown scene {scene:#x}"),
    }
}

struct Host {
    mode: u32,
    output: u32,
    events: Vec<[u32; 3]>,
    packet: [u32; 7],
    forwards: u32,
}

impl SceneChildrenHost for Host {
    type Error = ();

    fn dispatch(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        call: SceneChildrenDispatch<'_>,
    ) -> Result<u32, ()> {
        match call {
            SceneChildrenDispatch::Query { scene, iid, output } => {
                assert_eq!(
                    (scene, iid, *output, slot(heap, scene, 0)),
                    (SCENE, 0x18, SCENE, QUERY)
                );
                self.events.push([1, token(scene), iid]);
                put(heap, A, 0xaabbccdd);
                put(heap, B + 8, 0x7f812345);
                put(heap, scene, AFTER);
                if self.mode & 1 == 0 {
                    *output = SECOND;
                }
                Ok(if self.mode & 2 == 0 { 0x80000001 } else { 0 })
            }
            SceneChildrenDispatch::Search {
                receiver,
                query,
                output_slot,
            } => {
                assert_eq!(slot(heap, receiver, 0x20), SEARCH);
                assert_eq!(output_slot, self.output);
                self.events
                    .push([2, token(receiver), u32::from(output_slot == A + 4)]);
                self.packet = *query;
                put(heap, output_slot, 0x22334455);
                Ok(0x8000000d)
            }
            SceneChildrenDispatch::BaseList { scene, output_slot } => {
                assert_eq!(
                    (scene, slot(heap, scene, 0x18), output_slot),
                    (SCENE, BASE, self.output)
                );
                self.events
                    .push([3, token(scene), u32::from(output_slot == A + 4)]);
                put(heap, output_slot, 0x99887766);
                Ok(0xfedcba98)
            }
            SceneChildrenDispatch::Forward { query } => {
                assert_eq!((query.scene, slot(heap, query.scene, 0x3c)), (SCENE, MESH));
                self.forwards += 1;
                Ok(scene_children_17e00(heap, stack, query, self).unwrap())
            }
        }
    }
}

fn setup(mode: u32) -> (Heap, Host, SceneChildrenQuery) {
    let mut heap = Heap::default();
    for (base, words) in [
        (SCENE, 1),
        (SECOND, 1),
        (BUILDING, 0x34 / 4),
        (BEFORE, 16),
        (AFTER, 16),
        (SECOND_TABLE, 16),
        (A, 3),
        (B, 3),
        (OUT, 1),
    ] {
        heap.blocks.insert(base, vec![0; words]);
    }
    for (address, value) in [
        (SCENE, BEFORE),
        (SECOND, SECOND_TABLE),
        (BUILDING + 0x30, SCENE),
        (BEFORE, QUERY),
        (BEFORE + 0x3c, POISON),
        (AFTER, QUERY),
        (AFTER + 0x18, BASE),
        (AFTER + 0x20, SEARCH),
        (AFTER + 0x3c, MESH),
        (SECOND_TABLE + 0x20, SEARCH),
        (A, 0),
        (A + 4, 0x80000000),
        (A + 8, 0x7f801203),
        (B, 0xff800000),
        (B + 4, 0x7fc0abcd),
        (B + 8, 1),
        (OUT, 0),
    ] {
        put(&mut heap, address, value);
    }
    // Replace the underlying mesh forwarding slot before the building call.
    put(&mut heap, BEFORE + 0x3c, MESH);
    let output = if mode & 4 != 0 { A + 4 } else { OUT };
    let endpoints = if mode & 2 != 0 && mode & 8 != 0 {
        [0, 0]
    } else if mode & 8 != 0 {
        [A, A]
    } else {
        [A, B]
    };
    let query = SceneChildrenQuery {
        scene: SCENE,
        endpoints,
        radius: 0x80000000,
        output_slot: output,
    };
    (
        heap,
        Host {
            mode,
            output,
            events: vec![],
            packet: [0; 7],
            forwards: 0,
        },
        query,
    )
}

fn run(route: u32, mode: u32) -> Vec<u8> {
    let (mut heap, mut host, mut query) = setup(mode);
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x3f800000);
    stack.fld_m32(0x80000000);
    let initial_stack = stack;
    let result = match route {
        0 => scene_children_552e0(&mut heap, &mut stack, query, &mut host),
        1 => scene_children_17e00(&mut heap, &mut stack, query, &mut host),
        2 => {
            query.scene = BUILDING;
            building_children_33050(&mut heap, &mut stack, query, &mut host)
        }
        _ => unreachable!(),
    }
    .unwrap();
    assert_eq!(host.forwards, u32::from(route == 2));
    assert_eq!(stack, initial_stack);
    assert_eq!(host.events.len(), 2);
    let mut words = vec![result, host.events.len() as u32];
    words.extend(host.events.into_iter().flatten());
    words.extend(host.packet);
    words.extend([get(&heap, A), get(&heap, A + 4), get(&heap, A + 8)]);
    words.extend([get(&heap, B), get(&heap, B + 4), get(&heap, B + 8)]);
    words.extend([
        get(&heap, host.output),
        u32::from(get(&heap, SCENE) == AFTER),
        token(get(&heap, BUILDING + 0x30)),
        u32::from(host.output == A + 4),
        u32::from(stack.status),
        u32::from(stack.tags),
    ]);
    assert_eq!(words.len(), WORDS);
    let mut bytes: Vec<_> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.extend_from_slice(stack.st.as_flattened());
    assert_eq!(bytes.len(), RESPONSE);
    bytes
}

#[test]
fn dispatches_all_routes_and_aliases() {
    for route in 0..3 {
        for mode in 0..16 {
            assert_eq!(run(route, mode).len(), RESPONSE);
        }
    }
    for (mode, receiver, eax) in [(0, 2, 0x8000000d), (1, 1, 0x8000000d), (2, 1, 0xfedcba98)] {
        let bytes = run(0, mode);
        let word = |i: usize| u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap());
        assert_eq!((word(0), word(6)), (eax, receiver));
    }
}

#[test]
fn invalid_reads_follow_query_and_endpoint_order() {
    struct NullHost {
        success: bool,
    }
    impl SceneChildrenHost for NullHost {
        type Error = ();
        fn dispatch(
            &mut self,
            _: &mut Heap,
            _: &mut X87Stack,
            call: SceneChildrenDispatch<'_>,
        ) -> Result<u32, ()> {
            match call {
                SceneChildrenDispatch::Query { output, .. } => {
                    *output = 0;
                    Ok(u32::from(self.success))
                }
                SceneChildrenDispatch::BaseList { .. } => Ok(7),
                _ => panic!("unexpected dispatch"),
            }
        }
    }
    let (mut heap, _, mut query) = setup(0);
    let mut stack = X87Stack::EMPTY;
    query.endpoints = [0, 0];
    assert_eq!(
        scene_children_552e0(
            &mut heap,
            &mut stack,
            query,
            &mut NullHost { success: false }
        ),
        Ok(7)
    );
    assert_eq!(
        scene_children_552e0(
            &mut heap,
            &mut stack,
            query,
            &mut NullHost { success: true }
        ),
        Err(SceneChildrenError::InvalidRead {
            rva: 0x55300,
            address: 0
        })
    );
    query.endpoints = [A, B];
    assert_eq!(
        scene_children_17e00(
            &mut heap,
            &mut stack,
            query,
            &mut NullHost { success: true }
        ),
        Err(SceneChildrenError::InvalidRead {
            rva: 0x17e61,
            address: 0
        })
    );
    query.scene = BUILDING;
    put(&mut heap, BUILDING + 0x30, 0);
    assert_eq!(
        building_children_33050(
            &mut heap,
            &mut stack,
            query,
            &mut NullHost { success: true }
        ),
        Err(SceneChildrenError::InvalidRead {
            rva: 0x33065,
            address: 0
        })
    );
}

#[test]
fn native_dword_reads_allow_unaligned_endpoints() {
    struct Capture;
    impl SceneChildrenHost for Capture {
        type Error = ();
        fn dispatch(
            &mut self,
            _: &mut Heap,
            _: &mut X87Stack,
            call: SceneChildrenDispatch<'_>,
        ) -> Result<u32, ()> {
            match call {
                SceneChildrenDispatch::Query { .. } => Ok(1),
                SceneChildrenDispatch::Search { query, .. } => {
                    assert_eq!(
                        *query,
                        [
                            0x12345678, 0x80000000, 0x7f801203, 0x12345678, 0x80000000, 0x7f801203,
                            0
                        ]
                    );
                    Ok(9)
                }
                _ => panic!("unexpected dispatch"),
            }
        }
    }
    let (mut heap, _, mut query) = setup(0);
    heap.blocks.insert(0x30000, vec![0; 4]);
    for (i, value) in [0x12345678, 0x80000000, 0x7f801203].into_iter().enumerate() {
        put(&mut heap, 0x30001 + i as u32 * 4, value);
    }
    query.endpoints = [0x30001; 2];
    query.radius = 0;
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        scene_children_552e0(&mut heap, &mut stack, query, &mut Capture),
        Ok(9)
    );
}

#[test]
#[ignore = "requires x86 Terrain and AniMesh GOG images and dispatch fixture"]
fn native_dispatch_vectors() {
    use std::{path::PathBuf, process::Command};
    let exe = std::env::var_os("FPARKAN_SCENE_CHILDREN_DISPATCH_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/scene_children_native.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(PathBuf::from(&root).join("Terrain.dll"));
    command.arg(PathBuf::from(root).join("AniMesh.dll"));
    let inputs: Vec<_> = (0..3u32)
        .flat_map(|route| {
            (0..16u32).map(move |mode| {
                let mut packet = (route * 16 + mode).to_le_bytes().to_vec();
                packet.resize(4 + RESPONSE, 0);
                packet
            })
        })
        .collect();
    for (packet, (_, native)) in inputs.iter().zip(crate::oracle::standalone_results(
        command, 4, RESPONSE, &inputs,
    )) {
        let case = u32::from_le_bytes(packet[..4].try_into().unwrap());
        assert_eq!(
            run(case / 16, case % 16),
            native[4..],
            "dispatch case {case}"
        );
    }
}
