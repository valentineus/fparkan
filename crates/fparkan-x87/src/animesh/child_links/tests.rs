use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const BASE: u32 = 0x20000;
const OUT: u32 = 0x30000;
const ARENA: usize = 640;
const EVENTS: usize = 12;
const REQUEST: usize = 18 * 4;
const RESPONSE: usize = (3 + EVENTS * 4 + ARENA) * 4;
const SCENES: u32 = 192;
const PROVIDERS: u32 = 212;
const ALT_SCENES: u32 = 232;
const ALT_PROVIDERS: u32 = 252;
const OBJECTS: u32 = 320;
const TABLE: u32 = 352;
const METHOD: u32 = 0xdec0de01;
const ALLOCATIONS: u32 = 448;

fn ptr(index: u32) -> u32 {
    BASE + 4 * index
}

struct Host {
    input: [u32; 18],
    events: Vec<[u32; 4]>,
    allocations: u32,
    queried: bool,
}

impl Host {
    fn event(&mut self, event: [u32; 4]) {
        assert!(self.events.len() < EVENTS);
        self.events.push(event);
    }

    fn store(heap: &mut Heap, address: u32, value: u32) {
        heap.set_word(address, value, 0);
    }
}

impl MeshChildrenHost for Host {
    type Error = ();

    fn register_cleanup(&mut self, _: &mut Heap, _: &mut X87Stack, _: u32) -> Result<u32, ()> {
        panic!("unexpected registration")
    }

    fn allocate(&mut self, heap: &mut Heap, _: &mut X87Stack, bytes: u32) -> Result<u32, ()> {
        let ordinal = self.allocations;
        self.allocations += 1;
        self.event([1, bytes, ordinal, 0]);
        if self.queried && self.input[15] != 0 {
            Self::store(heap, OUT, self.input[15]);
        }
        if (self.input[11] >> ordinal) & 1 != 0 {
            return Ok(0);
        }
        Ok(match self.input[12] {
            1 => ptr(SCENES + 1),
            2 => ptr(PROVIDERS + 1),
            _ => ptr(ALLOCATIONS + 32 * ordinal),
        })
    }

    fn release(&mut self, heap: &mut Heap, _: &mut X87Stack, address: u32) -> Result<(), ()> {
        self.event([2, address, 0, 0]);
        if self.input[13] == 1 && self.queried {
            Self::store(heap, OUT, self.input[15]);
        }
        if self.input[13] == 2 {
            Self::store(heap, BASE + 0x2d4, ptr(ALT_PROVIDERS));
            Self::store(heap, BASE + 0x2d8, 1);
        }
        Ok(())
    }

    fn sphere(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: &mut [u32; 4],
    ) -> Result<u32, ()> {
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
    ) -> Result<u32, ()> {
        assert_eq!((method, output, site), (METHOD, OUT, 0xb662));
        self.queried = true;
        self.event([3, scene, id, read(heap, output, site)]);
        if self.input[9] != 0 {
            Self::store(heap, output, self.input[10]);
        }
        match self.input[14] {
            1 => Self::store(heap, BASE + 0x2d8, 2),
            2 => {
                Self::store(heap, BASE + 0x2d4, ptr(ALT_PROVIDERS));
                Self::store(heap, BASE + 0x2d8, 1);
            }
            3 => {
                Self::store(heap, BASE + 0x2c8, 1);
                Self::store(heap, BASE + 0x2d8, 0);
            }
            _ => {}
        }
        Ok(self.input[8])
    }
}

fn execute(input: [u32; 18]) -> Vec<u32> {
    assert!(input[1] <= 2 && input[2] <= 5 && input[3] <= 5);
    assert!(input[4] <= 8 && input[5] <= 8 && input[6] <= 1 && input[7] <= 1);
    assert!(input[9] <= 1 && input[12] <= 2 && input[13] <= 2 && input[14] <= 3);
    assert!(input[16] <= 2);
    let mut arena: Vec<u32> = (0..ARENA as u32).map(|i| 0xabc00000 + i).collect();
    arena[0x2c4 / 4] = ptr(if input[6] != 0 { ALT_SCENES } else { SCENES });
    arena[0x2c8 / 4] = input[2];
    arena[0x2cc / 4] = input[4];
    arena[0x2d4 / 4] = ptr(if input[7] != 0 {
        ALT_PROVIDERS
    } else {
        PROVIDERS
    });
    arena[0x2d8 / 4] = input[3];
    arena[0x2dc / 4] = input[5];
    for i in 0..12 {
        let scene = (i + input[16]) % 3;
        arena[(SCENES + i) as usize] = ptr(OBJECTS + 8 * scene);
        arena[(ALT_SCENES + i) as usize] = ptr(OBJECTS + 8 * ((scene + 1) % 3));
        arena[(PROVIDERS + i) as usize] = 0x90000000 + i;
        arena[(ALT_PROVIDERS + i) as usize] = 0x91000000 + i;
    }
    for i in 0..3 {
        arena[(OBJECTS + 8 * i) as usize] = ptr(TABLE);
    }
    arena[TABLE as usize] = METHOD;
    let mut heap = Heap::default();
    heap.blocks.insert(BASE, arena);
    heap.blocks.insert(OUT, vec![input[17]]);
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x3f800000);
    let before = stack;
    let mut host = Host {
        input,
        events: Vec::new(),
        allocations: 0,
        queried: false,
    };
    let result = set_child_0b620(
        &mut heap,
        &mut stack,
        BASE,
        ptr(OBJECTS + 8 * input[1]),
        input[0],
        OUT,
        &mut host,
    )
    .unwrap();
    assert_eq!(stack, before);
    let mut output = vec![result, host.events.len() as u32, heap.blocks[&OUT][0]];
    for i in 0..EVENTS {
        output.extend_from_slice(host.events.get(i).unwrap_or(&[0; 4]));
    }
    output.extend_from_slice(&heap.blocks[&BASE]);
    output
}

fn packet(input: [u32; 18]) -> Vec<u8> {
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
    let exe = std::env::var_os("FPARKAN_ANIMESH_CHILD_LINKS_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/animesh_child_links.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut command = Command::new(exe);
    command.arg(root.join("AniMesh.dll")).current_dir(root);
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn base() -> [u32; 18] {
    [
        1, 0, 0, 0, 0, 0, 0, 0, 1, 1, 0x12345678, 0, 0, 0, 0, 0, 0, 0x87654321,
    ]
}

#[test]
fn append_and_remove_preserve_independent_counts_and_callback_order() {
    let mut input = base();
    input[2] = 2;
    input[3] = 1;
    input[4] = 4;
    input[5] = 0;
    input[15] = 0xabcdef01;
    let out = execute(input);
    assert_eq!(&out[..3], &[0xabcdef01, 3, 0xabcdef01]);
    assert_eq!(
        &out[3..11],
        &[3, ptr(OBJECTS), 0x18, input[17], 1, 16, 0, 0]
    );
    let arena = &out[3 + EVENTS * 4..];
    assert_eq!(arena[0x2d8 / 4], 2);
    assert_eq!(arena[(ALLOCATIONS + 0) as usize], 0x90000000);
    assert_eq!(arena[(ALLOCATIONS + 1) as usize], 0xabcdef01);

    input = base();
    input[0] = 0x100;
    input[1] = 1;
    input[2] = 5;
    input[3] = 2;
    input[4] = 8;
    input[5] = 8;
    let out = execute(input);
    let arena = &out[3 + EVENTS * 4..];
    assert_eq!(out[0], 8);
    assert_eq!(out[1], 0);
    assert_eq!(arena[0x2c8 / 4], 4);
    assert_eq!(arena[0x2d8 / 4], 1);
    assert_eq!(arena[SCENES as usize + 1], ptr(OBJECTS + 16));
    assert_eq!(arena[PROVIDERS as usize + 1], 0x90000001);

    // QI failure uses the provider count, even when the scene count differs.
    input = base();
    input[2] = 3;
    input[3] = 1;
    input[4] = 8;
    input[5] = 8;
    input[8] = 0;
    let out = execute(input);
    let arena = &out[3 + EVENTS * 4..];
    assert_eq!(&out[..3], &[ptr(PROVIDERS), 1, input[10]]);
    assert_eq!(&out[3..7], &[3, ptr(OBJECTS), 0x18, input[17]]);
    assert_eq!(arena[0x2d8 / 4], 2);
    assert_eq!(arena[PROVIDERS as usize + 1], 0);
    assert_eq!(arena[PROVIDERS as usize + 3], 0x90000003);
}

#[test]
#[ignore = "requires the GOG AniMesh.dll and the x86 child-links oracle"]
fn fixed_and_generated_match_native() {
    let mut cases = Vec::new();
    for flag in [0, 1, 0x100, 0x101] {
        for scene in 0..3 {
            for scenes in 0..=5 {
                for providers in 0..=5 {
                    for pattern in 0..3 {
                        for query in [0, 1] {
                            let mut input = base();
                            input[0] = flag;
                            input[1] = scene;
                            input[2] = scenes;
                            input[3] = providers;
                            input[4] = (scenes + pattern) % 9;
                            input[5] = (providers + pattern) % 9;
                            input[6] = pattern % 2;
                            input[7] = (pattern + 1) % 2;
                            input[8] = query;
                            input[16] = pattern;
                            cases.push(packet(input));
                        }
                    }
                }
            }
        }
    }
    for fail in 0..8 {
        for alias in 0..3 {
            for release in 0..3 {
                for query_mutation in 0..4 {
                    for flag in [0, 1] {
                        for query in [0, 0x80000000] {
                            let mut input = base();
                            input[0] = flag;
                            input[1] = 1;
                            input[2] = 4;
                            input[3] = 4;
                            input[8] = query;
                            input[9] = fail % 2;
                            input[11] = fail;
                            input[12] = alias;
                            input[13] = release;
                            input[14] = query_mutation;
                            input[15] = 0xabcdef01;
                            cases.push(packet(input));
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
    property::compare(
        "AniMesh.dll RVA 0x0b620",
        property::seed(0xb620),
        1024,
        (
            any::<u32>(),
            any::<u32>(),
            any::<u32>(),
            any::<u32>(),
            any::<u32>(),
        ),
        |(a, b, c, d, e)| {
            let mut input = base();
            input[0] = a;
            input[1] = b % 3;
            input[2] = (b >> 4) % 6;
            input[3] = (b >> 8) % 6;
            input[4] = (b >> 12) % 9;
            input[5] = (b >> 16) % 9;
            input[6] = (b >> 20) & 1;
            input[7] = (b >> 21) & 1;
            input[8] = c;
            input[9] = (b >> 22) & 1;
            input[10] = d;
            input[11] = e & 7;
            input[12] = (e >> 3) % 3;
            input[13] = (e >> 8) % 3;
            input[14] = (e >> 12) % 4;
            input[15] = e;
            input[16] = (b >> 24) % 3;
            input[17] = !d;
            packet(input)
        },
        original,
        run,
    );
}
