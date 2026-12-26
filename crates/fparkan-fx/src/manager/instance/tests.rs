use super::*;
use crate::{oracle, property};
use fparkan_x87::X87Stack;
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 460;
const RESPONSE: usize = 452;
const BYTES: usize = 348;
const STORAGE: u32 = 0x200000;
const INSTANCE: u32 = STORAGE + 8;
const MANAGER: u32 = 0x300000;
const SCENE: u32 = 0x400000;
const TABLE: u32 = 0x500000;
const METHOD: u32 = 0x600000;
const IMAGE: u32 = 0x10000000;

fn get(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}
fn put(bytes: &mut [u8], at: usize, word: u32) {
    bytes[at..at + 4].copy_from_slice(&word.to_le_bytes());
}

fn heap_for(memory: &[u8; BYTES], kind: u32) -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(
        STORAGE,
        memory
            .chunks_exact(4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
            .collect(),
    );
    let mut manager = vec![0; 0xb8 / 4];
    manager[0x0c / 4] = SCENE;
    let mut scene = vec![0; 0x800 / 4];
    scene[0] = TABLE;
    scene[0x6d8 / 4] = kind;
    let mut table = vec![0; 0x30 / 4];
    table[0x2c / 4] = METHOD;
    heap.blocks.insert(MANAGER, manager);
    heap.blocks.insert(SCENE, scene);
    heap.blocks.insert(TABLE, table);
    heap
}

fn arguments(start_bits: u32, id: u32) -> InstanceConstruct {
    InstanceConstruct {
        instance: INSTANCE,
        start_bits,
        id,
        manager: MANAGER,
        image_base: IMAGE,
    }
}

fn run(p: &mut [u8]) -> u32 {
    assert_eq!(p.len(), REQUEST + RESPONSE);
    let [mode, kind, start, id, cw, sw, tw, mxcsr] = std::array::from_fn(|i| get(p, i * 4));
    let mut stack = X87Stack {
        status: sw as u16,
        tags: tw as u16,
        st: std::array::from_fn(|i| p[32 + 10 * i..42 + 10 * i].try_into().unwrap()),
    };
    let original: [u8; BYTES] = p[112..REQUEST].try_into().unwrap();
    let mut heap = heap_for(&original, kind);
    let (mut mxcsr, mut cell, mut calls) = (mxcsr, 0x1357_2468, 0);
    let result = construct_instance_7470(
        &mut heap,
        arguments(start, id),
        &mut EffectArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            cell: &mut cell,
        },
        |heap, _, scene, method| {
            assert_eq!((scene, method), (SCENE, METHOD));
            if mode != 0 {
                calls += 1;
                let mut before = original;
                put(&mut before, 8 + 8, MANAGER);
                for (i, word) in heap.blocks[&STORAGE].iter().enumerate() {
                    assert_eq!(*word, get(&before, i * 4), "before callback, word {i}");
                }
            }
            read_word(heap, scene.wrapping_add(0x6d8), 0x2fd0)
        },
    )
    .unwrap();
    assert_eq!(result, INSTANCE);
    assert_eq!(cell, 0x1357_2468);
    let out = &mut p[REQUEST..];
    for (i, value) in [
        8,
        calls,
        cw,
        u32::from(stack.status),
        u32::from(stack.tags),
        mxcsr,
    ]
    .into_iter()
    .enumerate()
    {
        put(out, i * 4, value);
    }
    for (dst, reg) in out[24..104].chunks_exact_mut(10).zip(stack.st) {
        dst.copy_from_slice(&reg);
    }
    for (dst, word) in out[104..]
        .chunks_exact_mut(4)
        .zip(heap.blocks.remove(&STORAGE).unwrap())
    {
        dst.copy_from_slice(&word.to_le_bytes());
    }
    0
}

fn next(seed: &mut u64) -> u32 {
    *seed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    (*seed >> 32) as u32
}

fn fixture(mode: u32, kind: u32, start: u32, id: u32, controls: u32, mut seed: u64) -> Vec<u8> {
    let cw = if controls & 1 == 0 { 0x007f } else { 0x037f };
    let top = (controls >> 1) & 7;
    let depth = (controls >> 4) & 7;
    let sw = (top << 11) | ((controls >> 8) & 0x473f);
    let mut tw = 0xffffu32;
    for i in 0..depth {
        tw &= !(3 << (((top + i) & 7) * 2));
    }
    let mxcsr = 0x1f80 | ((controls >> 16) & 0x3f);
    let mut p = vec![0; REQUEST + RESPONSE];
    for (i, value) in [mode, kind, start, id, cw, sw, tw, mxcsr]
        .into_iter()
        .enumerate()
    {
        put(&mut p, i * 4, value);
    }
    for reg in p[32..112].chunks_exact_mut(10) {
        let significand =
            ((u64::from(next(&mut seed)) << 32) | u64::from(next(&mut seed))) | 1 << 63;
        reg[..8].copy_from_slice(&significand.to_le_bytes());
        reg[8..].copy_from_slice(&0x3fffu16.to_le_bytes());
    }
    for dst in p[112..REQUEST].chunks_exact_mut(4) {
        dst.copy_from_slice(&next(&mut seed).to_le_bytes());
    }
    p
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_EFFECT_INSTANCE_CONSTRUCT_ORACLE").unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/layer1/render-vtable/contact-support-18800/stage-cascade/effect_instance_construct.exe")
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
fn fixed_native_constructor_preserves_clock_and_adjacent_bytes() {
    for mode in 0..2 {
        for start in [0x8000_0000, 0x7f81_2345] {
            let kind = 0xfedc_ba98;
            let id = 0x8123_4567;
            let mut p = fixture(mode, kind, start, id, 0, 0);
            p[32..112].fill(0);
            p[112..REQUEST].fill(0xa5);
            let mut expected = [0xa5; BYTES];
            let instance = 8;
            for (offset, value) in [
                (0x00, IMAGE + 0x1e6f8),
                (0x08, MANAGER),
                (0x0c, kind),
                (0x10, id),
                (0x20, start),
                (0x24, start),
                (0x90, IMAGE + 0x1e6fc),
                (0xa0, 0x40),
                (0x144, 0x0001_0000),
                (0x148, 0xa5a5_a500),
            ] {
                put(&mut expected, instance + offset, value);
            }
            for (begin, end) in [
                (0x18, 0x20),
                (0x28, 0x38),
                (0x44, 0x50),
                (0x94, 0xa0),
                (0x124, 0x144),
            ] {
                expected[instance + begin..instance + end].fill(0);
            }
            for offset in [0x38, 0x3c, 0x40] {
                put(&mut expected, instance + offset, 0x3f80_0000);
            }
            for begin in [0x50, 0xa4, 0xe4] {
                for (i, word) in IDENTITY.into_iter().enumerate() {
                    put(&mut expected, instance + begin + i * 4, word);
                }
            }
            run(&mut p);
            let out = &p[REQUEST..];
            assert_eq!(
                std::array::from_fn::<_, 6, _>(|i| get(out, i * 4)),
                [8, mode, 0x7f, 0, 0xffff, 0x1f80]
            );
            let mut regs = [[0u8; 10]; 8];
            regs[7] = [0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f];
            for (actual, expected) in out[24..104].chunks_exact(10).zip(regs) {
                assert_eq!(actual, expected);
            }
            if let Some(at) = out[104..].iter().zip(expected).position(|(a, b)| *a != b) {
                panic!(
                    "mode {mode}, start {start:#x}, byte {at:#x}: {:02x} != {:02x}",
                    out[104 + at],
                    expected[at]
                );
            }
        }
    }
}

#[test]
fn callback_failure_keeps_only_the_owner_and_callback_effects() {
    let initial = [0xa5; BYTES];
    let mut heap = heap_for(&initial, 0x1234_5678);
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 7;
    let error = TransformError::Call {
        rva: 0x7481,
        address: METHOD,
    };
    let result = construct_instance_7470(
        &mut heap,
        arguments(0x7f81_2345, 9),
        &mut EffectArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            cell: &mut cell,
        },
        |heap, arithmetic, scene, method| {
            assert_eq!((scene, method), (SCENE, METHOD));
            assert_eq!(read_word(heap, INSTANCE + 8, 0x7479), Ok(MANAGER));
            write_word(heap, INSTANCE + 0x14, 0x1020_3040, 0x7481)?;
            *arithmetic.cell = 99;
            Err(error)
        },
    );
    assert_eq!(result, Err(error));
    assert_eq!(read_word(&heap, INSTANCE + 0x14, 0), Ok(0x1020_3040));
    assert_eq!(read_word(&heap, INSTANCE + 0x10, 0), Ok(0xa5a5_a5a5));
    assert_eq!((stack, mxcsr, cell), (X87Stack::EMPTY, 0x1f80, 99));
}

#[test]
fn byte_fault_leaves_later_flags_and_guard_bytes_untouched() {
    let mut heap = heap_for(&[0xa5; BYTES], 4);
    heap.blocks
        .get_mut(&STORAGE)
        .unwrap()
        .truncate(2 + 0x148 / 4);
    let mut stack = X87Stack::EMPTY;
    let mut mxcsr = 0x1f80;
    let mut cell = 0;
    let result = construct_instance_7470(
        &mut heap,
        arguments(0, 0),
        &mut EffectArithmetic {
            stack: &mut stack,
            mxcsr: &mut mxcsr,
            cell: &mut cell,
        },
        |_, _, _, _| Ok(4),
    );
    assert_eq!(
        result,
        Err(TransformError::Write {
            rva: 0x7550,
            address: INSTANCE + 0x148
        })
    );
    assert_eq!(read_word(&heap, INSTANCE + 0x144, 0), Ok(0x00a5_0000));
    assert_eq!(read_word(&heap, INSTANCE, 0), Ok(0xa5a5_a5a5));
    assert_eq!(stack, X87Stack::EMPTY);
}

#[test]
#[ignore = "requires the SHA-checked GOG images and x86 Effect constructor oracle"]
fn generated_matches_original() {
    let start = prop_oneof![4 => proptest::sample::select(vec![0, 0x80000000, 1, 0x7f800000, 0xff800000, 0x7fc12345, 0x7f812345]), 1 => any::<u32>()];
    property::compare(
        "Effect.dll RVA 0x7470",
        property::seed(0x7470),
        1024,
        (
            0u32..2,
            any::<u32>(),
            start,
            any::<u32>(),
            any::<u32>(),
            any::<u64>(),
        ),
        |(mode, kind, start, id, controls, seed)| fixture(mode, kind, start, id, controls, seed),
        original,
        run,
    );
}
