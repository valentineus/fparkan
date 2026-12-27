use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const BASE: u32 = 0x20000;
const REQUEST: usize = 7 * 4;
const RESPONSE: usize = (5 + 32) * 4;
const SOURCES: [u32; 5] = [8, 9, 0, 1, 0];
const DESTINATIONS: [u32; 6] = [0, 16, 9, 7, 0, 1];

struct Host {
    input: [u32; 7],
    allocations: u32,
    bytes: u32,
    releases: u32,
    released: u32,
}

impl MeshChildrenHost for Host {
    type Error = ();

    fn register_cleanup(&mut self, _: &mut Heap, _: &mut X87Stack, _: u32) -> Result<u32, ()> {
        panic!("unexpected registration")
    }

    fn allocate(&mut self, heap: &mut Heap, _: &mut X87Stack, bytes: u32) -> Result<u32, ()> {
        self.allocations += 1;
        self.bytes = bytes;
        if self.input[5] == 1 {
            heap.set_word(BASE + 4, BASE + 8 * 4, 0);
            heap.set_word(BASE + 8, 2, 0);
            heap.set_word(BASE + 12, 0x22222222, 0);
        } else if self.input[5] == 2 {
            heap.set_word(BASE + 4, 0, 0);
            heap.set_word(BASE + 8, 0, 0);
        }
        Ok(if self.input[4] == 0 {
            0
        } else {
            BASE + DESTINATIONS[self.input[4] as usize] * 4
        })
    }

    fn release(&mut self, heap: &mut Heap, _: &mut X87Stack, address: u32) -> Result<(), ()> {
        self.releases += 1;
        self.released = address;
        if self.input[6] != 0 {
            heap.set_word(BASE + 4, BASE + 12 * 4, 0);
            heap.set_word(BASE + 8, 0x55555555, 0);
            heap.set_word(BASE + 12, 0x66666666, 0);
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

fn execute(input: [u32; 7]) -> Vec<u32> {
    assert!(input[3] < 5 && input[4] < 6 && input[5] < 3 && input[6] < 2);
    assert!(input[2] <= 5 && (input[3] != 4 || input[2] == 0));
    let mut arena: Vec<u32> = (0..32).map(|i| 0xabc00000 + i).collect();
    arena[1] = if input[3] == 4 {
        0
    } else {
        BASE + SOURCES[input[3] as usize] * 4
    };
    arena[2] = input[2];
    arena[3] = input[1];
    let mut heap = Heap::default();
    heap.blocks.insert(BASE, arena);
    let mut host = Host {
        input,
        allocations: 0,
        bytes: 0,
        releases: 0,
        released: 0,
    };
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x3f800000);
    let before = stack;
    let result = resize_children_0bf20(&mut heap, &mut stack, BASE, input[0], &mut host).unwrap();
    assert_eq!(stack, before);
    let mut output = vec![
        result,
        host.allocations,
        host.bytes,
        host.releases,
        host.released,
    ];
    output.extend_from_slice(&heap.blocks[&BASE]);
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
    let exe = std::env::var_os("FPARKAN_ANIMESH_CHILDREN_ARRAY_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/animesh_children_array.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut command = Command::new(exe);
    command.arg(root.join("AniMesh.dll")).current_dir(root);
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn forward_overlap_and_failure_preserve_native_stores() {
    let output = execute([1, 0, 3, 0, 2, 0, 0]);
    assert_eq!(&output[..5], &[BASE + 9 * 4, 1, 16, 1, BASE + 8 * 4]);
    assert_eq!(&output[5 + 9..5 + 12], &[0xabc00008; 3]);
    assert_eq!(&output[5 + 1..5 + 4], &[BASE + 9 * 4, 1, 4]);
    let output = execute([1, 0, 3, 0, 0, 0, 0]);
    assert_eq!(&output[..5], &[0, 1, 16, 0, 0]);
    assert_eq!(&output[5 + 1..5 + 4], &[BASE + 8 * 4, 1, 0]);
    let output = execute([1, 8, 3, 0, 1, 0, 0]);
    assert_eq!(&output[..5], &[8, 0, 0, 0, 0]);
    let output = execute([1, BASE, 0, 4, 0, 0, 0]);
    assert_eq!(output[0], BASE);
    assert_eq!(output[5 + 3], BASE);
    // The destination overlaps the descriptor's old pointer field.
    let output = execute([1, 0, 2, 0, 5, 0, 0]);
    assert_eq!(&output[..5], &[BASE + 4, 1, 16, 1, 0xabc00008]);
    assert_eq!(&output[5 + 1..5 + 4], &[BASE + 4, 1, 4]);
    let output = execute([1, 0, 0, 0, 1, 0, 1]);
    assert_eq!(&output[..5], &[BASE + 16 * 4, 1, 16, 1, BASE + 8 * 4]);
    assert_eq!(&output[5 + 1..5 + 4], &[BASE + 16 * 4, 1, 4]);
}

#[test]
#[ignore = "requires the GOG AniMesh.dll and the x86 children array oracle"]
fn fixed_and_generated_match_native() {
    let mut cases = vec![];
    for count in [0, 1, 2, 3, 4, 7, 8, 15, 0xfffffffc, 0xffffffff] {
        for capacity in [0, 3, 4, 8, u32::MAX] {
            for old_count in [0, 1, 3, 5] {
                for source in 0..5 {
                    if source == 4 && old_count != 0 {
                        continue;
                    }
                    for destination in 0..6 {
                        for mutation in 0..3 {
                            for release in 0..2 {
                                cases.push(packet([
                                    count,
                                    capacity,
                                    old_count,
                                    source,
                                    destination,
                                    mutation,
                                    release,
                                ]));
                            }
                        }
                    }
                }
            }
        }
    }
    // Raw capacities and counts can equal addresses in the fixture arena.
    for input in [
        [1, BASE, 0, 4, 0, 0, 0],
        [1, BASE + 4, 5, 0, 1, 0, 0],
        [BASE + 4, BASE, 1, 1, 1, 0, 0],
    ] {
        cases.push(packet(input));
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
    let bits = prop_oneof![3 => proptest::sample::select(vec![0, 1, 3, 4, 7, 8, u32::MAX - 3, u32::MAX]), 2 => any::<u32>()];
    property::compare(
        "AniMesh.dll RVA 0x0bf20",
        property::seed(0xbf20),
        1024,
        (
            bits.clone(),
            bits,
            0u32..=5,
            0u32..=4,
            0u32..=5,
            0u32..=2,
            0u32..=1,
        ),
        |(a, b, c, d, e, f, g)| packet([a, b, if d == 4 { 0 } else { c }, d, e, f, g]),
        original,
        run,
    );
}
