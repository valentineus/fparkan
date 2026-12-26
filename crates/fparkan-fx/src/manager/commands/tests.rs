use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 260;
const RESPONSE: usize = 236;
const STORAGE: u32 = 0x200000;
const OBJECT: u32 = STORAGE + 4;
const OLD: u32 = 0x300000;
const NEW: u32 = 0x400000;
const SCALAR: u32 = 0x500000;
const IMAGE: u32 = 0x10000000;

fn get(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

#[derive(Default)]
struct Allocator {
    calls: Vec<(u32, u32)>,
    fail_allocate: bool,
    fail_free: bool,
    change_length: Option<u32>,
}

impl RowAllocator for Allocator {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> Result<u32, TransformError> {
        self.calls.push((rva, bytes));
        if self.fail_allocate {
            return Ok(0);
        }
        if let Some(length) = self.change_length {
            write_word(heap, OBJECT + 8, length, rva)?;
        }
        assert!(bytes <= 64);
        assert!(heap
            .blocks
            .insert(NEW, vec![0xbaadf00d; (bytes as usize).div_ceil(4)])
            .is_none());
        Ok(NEW)
    }

    fn free(&mut self, heap: &mut Heap, block: u32, rva: u32) -> Result<(), TransformError> {
        self.calls.push((rva, block));
        if self.fail_free {
            return Err(TransformError::Call {
                rva,
                address: block,
            });
        }
        assert!(heap.blocks.remove(&block).is_some());
        Ok(())
    }
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let [op, descriptor, source_mode, present, length, capacity, scalar] =
        std::array::from_fn(|i| get(bytes, i * 4));
    assert!(op <= 2 && source_mode <= 3 && present <= 1 && length <= capacity && capacity <= 12);
    let mut heap = Heap::default();
    heap.blocks.insert(
        STORAGE,
        bytes[28..196]
            .chunks_exact(4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
            .collect(),
    );
    heap.blocks.insert(SCALAR, vec![scalar]);
    let result = match op {
        0 => construct_command_91a0(&mut heap, OBJECT, IMAGE),
        1 => construct_sound_command_12c90(&mut heap, OBJECT, descriptor, IMAGE),
        2 => {
            if present != 0 {
                heap.blocks.insert(
                    OLD,
                    bytes[196..REQUEST]
                        .chunks_exact(4)
                        .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
                        .collect(),
                );
            }
            write_word(&mut heap, OBJECT + 4, if present != 0 { OLD } else { 0 }, 0).unwrap();
            write_word(&mut heap, OBJECT + 8, length, 0).unwrap();
            write_word(&mut heap, OBJECT + 12, capacity, 0).unwrap();
            let source = [SCALAR, OBJECT + 8, OBJECT + 12, OBJECT][source_mode as usize];
            append_command_88c0(&mut heap, OBJECT, source, &mut Allocator::default())
        }
        _ => unreachable!(),
    }
    .unwrap();
    let out = &mut bytes[REQUEST..];
    put(out, 0, result);
    for (i, word) in heap.blocks[&STORAGE].iter().copied().enumerate() {
        put(out, 4 + i * 4, word);
    }
    out[172..].fill(0);
    if op == 2 {
        let ptr = read_word(&heap, OBJECT + 4, 0).unwrap();
        let words = &heap.blocks[&ptr];
        let count = if ptr == NEW { length as usize + 1 } else { 16 };
        for (i, word) in words[..count].iter().copied().enumerate() {
            put(out, 172 + i * 4, word);
        }
    }
    0
}

fn fixture(header: [u32; 7], mut seed: u64) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, word) in header.into_iter().enumerate() {
        put(&mut bytes, i * 4, word);
    }
    for dst in bytes[28..REQUEST].chunks_exact_mut(4) {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        dst.copy_from_slice(&((seed >> 32) as u32).to_le_bytes());
    }
    bytes
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_EFFECT_MANAGER_COMMANDS_ORACLE").unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/layer1/render-vtable/contact-support-18800/stage-cascade/effect-manager-commands.exe")
            .into_os_string()
    });
    let dll = std::env::var_os("FPARKAN_ANIMESH_DLL").unwrap_or_else(|| {
        PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy\AniMesh.dll").into_os_string()
    });
    let mut command = Command::new(exe);
    command.arg(dll).arg("--vectors");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn append_reads_aliased_source_after_publishing_length() {
    let mut heap = Heap::default();
    heap.blocks.insert(OBJECT, vec![0xdeadbeef, OLD, 3, 5]);
    heap.blocks
        .insert(OLD, vec![9, 9, 3, 0xaaaaaaaa, 0xbbbbbbbb]);
    let mut allocator = Allocator::default();
    assert_eq!(
        append_command_88c0(&mut heap, OBJECT, OBJECT + 8, &mut allocator),
        Ok(3)
    );
    assert_eq!(heap.blocks[&OBJECT], [0xdeadbeef, OLD, 4, 5]);
    assert_eq!(heap.blocks[&OLD], [9, 9, 3, 4, 0xbbbbbbbb]);
    assert!(allocator.calls.is_empty());
    assert_eq!(
        append_command_88c0(&mut heap, OBJECT, OBJECT + 8, &mut allocator),
        Ok(4)
    );
    assert_eq!(heap.blocks[&OBJECT], [0xdeadbeef, NEW, 5, 6]);
    assert_eq!(heap.blocks[&NEW], [9, 9, 3, 4, 5, 0xbaadf00d]);
    assert_eq!(allocator.calls, [(0x88eb, 24), (0x8919, OLD)]);
}

#[test]
fn allocation_and_free_failures_preserve_native_write_order() {
    for fail_free in [false, true] {
        let mut heap = Heap::default();
        heap.blocks.insert(OBJECT, vec![7, OLD, 3, 4]);
        heap.blocks.insert(OLD, vec![1, 2, 3, 0]);
        let mut allocator = Allocator {
            fail_allocate: !fail_free,
            fail_free,
            ..Default::default()
        };
        let result = append_command_88c0(&mut heap, OBJECT, OBJECT + 8, &mut allocator);
        if fail_free {
            assert_eq!(
                result,
                Err(TransformError::Call {
                    rva: 0x8919,
                    address: OLD
                })
            );
            assert_eq!(heap.blocks[&OBJECT], [7, OLD, 3, 4]);
            assert_eq!(&heap.blocks[&NEW][..3], &[1, 2, 3]);
        } else {
            assert_eq!(result, Ok(3));
            assert_eq!(heap.blocks[&OBJECT], [7, OLD, 4, 4]);
            assert_eq!(heap.blocks[&OLD], [1, 2, 3, 4]);
        }
    }
    let mut heap = Heap::default();
    heap.blocks.insert(OBJECT, vec![7, 0, 0, 0]);
    let mut allocator = Allocator {
        fail_allocate: true,
        ..Default::default()
    };
    assert_eq!(
        append_command_88c0(&mut heap, OBJECT, OBJECT + 8, &mut allocator),
        Err(TransformError::Write {
            rva: 0x8937,
            address: 0
        })
    );
    assert_eq!(heap.blocks[&OBJECT], [7, 0, 1, 0]);
}

#[test]
fn allocation_reentry_rereads_copy_length_but_keeps_ordinal_and_capacity() {
    let mut heap = Heap::default();
    heap.blocks.insert(OBJECT, vec![7, OLD, 2, 3]);
    heap.blocks.insert(OLD, vec![10, 20, 30, 40]);
    let mut allocator = Allocator {
        change_length: Some(4),
        ..Default::default()
    };
    assert_eq!(
        append_command_88c0(&mut heap, OBJECT, OBJECT + 8, &mut allocator),
        Ok(2)
    );
    assert_eq!(heap.blocks[&OBJECT], [7, NEW, 3, 4]);
    assert_eq!(heap.blocks[&NEW], [10, 20, 3, 40]);
    assert_eq!(allocator.calls, [(0x88eb, 16), (0x8919, OLD)]);
}

#[test]
fn constructor_faults_keep_only_preceding_stores() {
    let mut heap = Heap::default();
    heap.blocks.insert(OBJECT, vec![0xa5a5a5a5; 6]);
    assert_eq!(
        construct_sound_command_12c90(&mut heap, OBJECT, 0x1234, IMAGE),
        Err(TransformError::Write {
            rva: 0x12ca7,
            address: OBJECT + 0x24
        })
    );
    assert_eq!(heap.blocks[&OBJECT], [0xa5a5a5a5, 0xa5a5a500, 0, 0, 0, 0]);
}

fn compare(inputs: Vec<Vec<u8>>) {
    let outputs = original(&inputs);
    for (case, (mut input, (eax, expected))) in inputs.into_iter().zip(outputs).enumerate() {
        assert_eq!(run(&mut input), eax, "case {case}");
        for (at, (&actual, &want)) in input.iter().zip(&expected).enumerate() {
            assert_eq!(actual, want, "case {case} byte {at:#x}");
        }
    }
}

#[test]
#[ignore = "requires SHA-checked GOG images and the x86 Effect oracle"]
fn fixed_commands_match_original() {
    let mut inputs = vec![
        fixture([0, 0, 0, 0, 0, 0, 0], 17),
        fixture([1, 0xdeadbeef, 0, 0, 0, 0, 0], 17),
    ];
    for (present, length, capacity) in [(0, 0, 0), (1, 0, 1), (1, 3, 5), (1, 3, 4), (1, 12, 12)] {
        for mode in 0..4 {
            inputs.push(fixture(
                [2, 0, mode, present, length, capacity, 0x12345678],
                17,
            ));
        }
    }
    compare(inputs);
}

#[test]
#[ignore = "requires SHA-checked GOG images and the x86 Effect oracle"]
fn generated_commands_match_original() {
    let state = (0u32..=12).prop_flat_map(|cap| (Just(cap), 0u32..=cap));
    property::compare(
        "Effect.dll RVA 0x88c0/0x91a0/0x12c90",
        property::seed(0x88c0),
        1024,
        (
            0u32..3,
            0u32..4,
            any::<bool>(),
            state,
            any::<u32>(),
            any::<u64>(),
        ),
        |(op, source, present, (cap, len), scalar, seed)| {
            let present = present || cap > 1;
            fixture(
                [
                    op,
                    scalar,
                    source,
                    u32::from(present),
                    if present { len } else { 0 },
                    cap,
                    scalar,
                ],
                seed,
            )
        },
        original,
        run,
    );
}
