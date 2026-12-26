use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 4120;
const RESPONSE: usize = 4112;
const DATA: usize = 4096;
const HEADER: u32 = 0x200000;
const OLD: u32 = 0x300000;
const NEW: u32 = 0x400000;

fn get(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

#[derive(Default)]
struct Allocator {
    calls: Vec<(u32, u32)>,
    fail_allocation: bool,
    fail_call: bool,
    replace_old: Option<u32>,
    fail_free: bool,
    allocated_words: Option<usize>,
}

impl RowAllocator for Allocator {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> Result<u32, TransformError> {
        self.calls.push((rva, bytes));
        if self.fail_call {
            return Err(TransformError::Call { rva, address: 0 });
        }
        if self.fail_allocation {
            return Ok(0);
        }
        if let Some(old) = self.replace_old {
            write_word(heap, HEADER + 4, old, rva)?;
            write_word(heap, HEADER + 8, 2, rva)?;
        }
        assert!(bytes as usize <= DATA);
        let words = self.allocated_words.unwrap_or((bytes as usize).div_ceil(4));
        assert!(heap.blocks.insert(NEW, vec![0xbaad_f00d; words]).is_none());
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

fn resize(
    mode: u32,
    heap: &mut Heap,
    requested: u32,
    allocator: &mut Allocator,
) -> Result<(), TransformError> {
    if mode == 0 {
        resize_rows_4f60(heap, HEADER, requested, allocator)
    } else {
        resize_slots_5000(heap, HEADER, requested, allocator)
    }
}

fn fixture(header: [u32; 6], mut seed: u64) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, word) in header.into_iter().enumerate() {
        put(&mut bytes, i * 4, word);
    }
    for dst in bytes[24..REQUEST].chunks_exact_mut(4) {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        dst.copy_from_slice(&((seed >> 32) as u32).to_le_bytes());
    }
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let [mode, tag, present, length, capacity, requested] =
        std::array::from_fn(|i| get(bytes, i * 4));
    assert!(mode <= 1 && present <= 1 && length <= capacity && capacity <= 64);
    let mut heap = Heap::default();
    heap.blocks.insert(
        HEADER,
        vec![tag, if present != 0 { OLD } else { 0 }, length, capacity],
    );
    if present != 0 {
        heap.blocks.insert(
            OLD,
            bytes[24..REQUEST]
                .chunks_exact(4)
                .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
                .collect(),
        );
    }
    let mut allocator = Allocator::default();
    resize(mode, &mut heap, requested, &mut allocator).unwrap();
    let header = &heap.blocks[&HEADER];
    let out = &mut bytes[REQUEST..];
    for (i, word) in header.iter().copied().enumerate() {
        put(out, i * 4, word);
    }
    let current = header[1];
    let data = &mut out[16..];
    data.fill(0);
    if current == OLD {
        for (dst, word) in data.chunks_exact_mut(4).zip(&heap.blocks[&OLD]) {
            dst.copy_from_slice(&word.to_le_bytes());
        }
    } else if current == NEW {
        let unit = if mode == 0 { 64 } else { 4 };
        for (i, dst) in data[..length as usize * unit].iter_mut().enumerate() {
            *dst = heap.byte(NEW + i as u32, 0);
        }
        if mode == 0 {
            for row in length..header[3] {
                for offset in [0, 0x20] {
                    let at = row as usize * unit + offset;
                    data[at] = heap.byte(NEW + at as u32, 0);
                }
            }
        }
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_EFFECT_MANAGER_RESOURCES_ORACLE").unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/layer1/render-vtable/contact-support-18800/stage-cascade/effect-manager-resources.exe")
            .into_os_string()
    });
    let dll = std::env::var_os("FPARKAN_ANIMESH_DLL").unwrap_or_else(|| {
        PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy\AniMesh.dll").into_os_string()
    });
    let mut command = Command::new(exe);
    command.arg(dll).arg("--resize");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn grows_copies_initializes_and_reuses_rows() {
    for mode in 0..2 {
        let mut heap = Heap::default();
        heap.blocks.insert(HEADER, vec![0xabcdef12, OLD, 2, 4]);
        let unit = if mode == 0 { 64 } else { 4 };
        heap.blocks
            .insert(OLD, (0..(4 * unit / 4)).map(|i| 0x11220000 + i).collect());
        let old = heap.blocks[&OLD].clone();
        let mut allocator = Allocator::default();
        resize(mode, &mut heap, 4, &mut allocator).unwrap();
        let (new_site, free_site) = if mode == 0 {
            (0x4f83, 0x4fd5)
        } else {
            (0x5025, 0x5051)
        };
        assert_eq!(allocator.calls, [(new_site, 8 * unit), (free_site, OLD)]);
        assert_eq!(heap.blocks[&HEADER], [0xabcdef12, NEW, 4, 8]);
        assert!(!heap.blocks.contains_key(&OLD));
        assert_eq!(
            &heap.blocks[&NEW][..(2 * unit / 4) as usize],
            &old[..(2 * unit / 4) as usize]
        );
        if mode == 0 {
            for row in 2..8 {
                assert_eq!(heap.byte(NEW + row * 64, 0), 0);
                assert_eq!(heap.byte(NEW + row * 64 + 0x20, 0), 0);
                assert_eq!(heap.byte(NEW + row * 64 + 1, 0), 0xf0);
            }
        } else {
            assert_eq!(heap.word(NEW + 8, 0), 0xbaadf00d);
        }
        let storage = heap.blocks[&NEW].clone();
        resize(mode, &mut heap, 1, &mut allocator).unwrap();
        assert_eq!(heap.blocks[&HEADER], [0xabcdef12, NEW, 1, 8]);
        assert_eq!(heap.blocks[&NEW], storage);
        resize(mode, &mut heap, 7, &mut allocator).unwrap();
        assert_eq!(heap.blocks[&HEADER], [0xabcdef12, NEW, 7, 8]);
        assert_eq!(heap.blocks[&NEW], storage);
        assert_eq!(allocator.calls.len(), 2);
    }
}

#[test]
fn faults_during_initialization_or_copy_leave_prior_writes() {
    for (mode, rva, address, first) in [
        (0, 0x4fa0, NEW + 0x20, 0xbaad_f000),
        (1, 0x5042, NEW + 4, 0x1234_5678),
    ] {
        let mut heap = Heap::default();
        heap.blocks.insert(HEADER, vec![7, OLD, 2, 4]);
        heap.blocks.insert(OLD, vec![0x1234_5678; 64]);
        let mut allocator = Allocator {
            allocated_words: Some(1),
            ..Default::default()
        };
        assert_eq!(
            resize(mode, &mut heap, 4, &mut allocator),
            Err(TransformError::Write { rva, address })
        );
        assert_eq!(heap.blocks[&HEADER], [7, OLD, 2, 4]);
        assert_eq!(heap.word(NEW, 0), first);
        assert_eq!(allocator.calls.len(), 1);
    }
}

#[test]
fn capacity_and_allocation_size_wrap_at_word_width() {
    for mode in 0..2 {
        let mut heap = Heap::default();
        heap.blocks.insert(HEADER, vec![7, 0, 0, 0]);
        let mut allocator = Allocator {
            fail_allocation: true,
            ..Default::default()
        };
        resize(mode, &mut heap, 0x7fff_fffc, &mut allocator).unwrap();
        assert_eq!(
            allocator.calls,
            [(if mode == 0 { 0x4f83 } else { 0x5025 }, 0)]
        );
        assert_eq!(heap.blocks[&HEADER], [7, 0, 0x7fff_fffc, 0]);
        resize(mode, &mut heap, u32::MAX, &mut allocator).unwrap();
        assert_eq!(allocator.calls.len(), 1);
        assert_eq!(heap.blocks[&HEADER], [7, 0, u32::MAX, 0]);
    }
}

#[test]
fn allocation_failure_and_reentry_preserve_native_order() {
    for mode in 0..2 {
        let mut heap = Heap::default();
        heap.blocks.insert(HEADER, vec![7, OLD, 1, 4]);
        heap.blocks.insert(OLD, vec![0x11111111; 64]);
        heap.blocks.insert(OLD + 0x1000, vec![0x22222222; 64]);
        let mut allocator = Allocator {
            fail_allocation: true,
            ..Default::default()
        };
        resize(mode, &mut heap, 4, &mut allocator).unwrap();
        assert_eq!(heap.blocks[&HEADER], [7, OLD, 4, 4]);
        assert_eq!(allocator.calls.len(), 1);
        write_word(&mut heap, HEADER + 8, 1, 0).unwrap();
        let mut allocator = Allocator {
            replace_old: Some(OLD + 0x1000),
            ..Default::default()
        };
        resize(mode, &mut heap, 4, &mut allocator).unwrap();
        assert_eq!(heap.blocks[&HEADER], [7, NEW, 4, 8]);
        assert!(heap.blocks.contains_key(&OLD));
        assert!(!heap.blocks.contains_key(&(OLD + 0x1000)));
        let unit = if mode == 0 { 64 } else { 4 };
        for i in 0..2 * unit / 4 {
            assert_eq!(heap.word(NEW + i * 4, 0), 0x22222222);
        }
        assert_eq!(allocator.calls[1].1, OLD + 0x1000);
    }
}

#[test]
fn callback_errors_leave_unpublished_header_and_prior_writes() {
    for mode in 0..2 {
        for fail_free in [false, true] {
            let mut heap = Heap::default();
            heap.blocks.insert(HEADER, vec![7, OLD, 1, 4]);
            heap.blocks.insert(OLD, vec![0x12345678; 64]);
            let mut allocator = Allocator {
                fail_call: !fail_free,
                fail_free,
                ..Default::default()
            };
            let (new_site, free_site) = if mode == 0 {
                (0x4f83, 0x4fd5)
            } else {
                (0x5025, 0x5051)
            };
            assert_eq!(
                resize(mode, &mut heap, 4, &mut allocator),
                Err(TransformError::Call {
                    rva: if fail_free { free_site } else { new_site },
                    address: if fail_free { OLD } else { 0 },
                })
            );
            assert_eq!(heap.blocks[&HEADER], [7, OLD, 1, 4]);
            assert_eq!(heap.blocks.contains_key(&NEW), fail_free);
            if fail_free {
                assert_eq!(heap.word(NEW, 0), 0x12345678);
            }
        }
    }
}

fn compare(inputs: Vec<Vec<u8>>) {
    let outputs = original(&inputs);
    for (i, (mut input, (eax, expected))) in inputs.into_iter().zip(outputs).enumerate() {
        assert_eq!(run(&mut input), eax, "case {i}");
        for (at, (&actual, &want)) in input.iter().zip(&expected).enumerate() {
            assert_eq!(actual, want, "case {i} byte {at:#x}");
        }
    }
}

#[test]
#[ignore = "requires SHA-checked GOG images and the x86 Effect oracle"]
fn fixed_resizes_match_original() {
    let mut inputs = Vec::new();
    for mode in 0..2 {
        for (present, length, capacity, requested) in [
            (0, 0, 0, 0),
            (1, 0, 0, 0),
            (1, 1, 4, 4),
            (1, 3, 4, 2),
            (1, 4, 4, 5),
            (1, 60, 64, 60),
            (1, 2, 4, u32::MAX),
            (1, 0, 4, 60),
        ] {
            inputs.push(fixture(
                [mode, 0x12345678, present, length, capacity, requested],
                18,
            ));
        }
    }
    compare(inputs);
}

#[test]
#[ignore = "requires SHA-checked GOG images and the x86 Effect oracle"]
fn generated_resizes_match_original() {
    let state = (0u32..=64).prop_flat_map(|capacity| (Just(capacity), 0u32..=capacity));
    let requested = prop_oneof![Just(u32::MAX), Just(0), 0u32..=60];
    property::compare(
        "Effect.dll RVA 0x4f60/0x5000",
        property::seed(0x4f60),
        1024,
        (
            0u32..2,
            any::<bool>(),
            state,
            requested,
            any::<u32>(),
            any::<u64>(),
        ),
        |(mode, present, (capacity, length), requested, tag, seed)| {
            fixture(
                [
                    mode,
                    tag,
                    u32::from(present),
                    if present { length } else { 0 },
                    capacity,
                    requested,
                ],
                seed,
            )
        },
        original,
        run,
    );
}
