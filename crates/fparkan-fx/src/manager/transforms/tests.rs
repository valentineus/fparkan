use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 1200;
const RESPONSE: usize = 1188;
const BASE: u32 = 0x10000;
const INST: [u32; 2] = [0x100, 0x250];
const DOC: [u32; 2] = [0x3a0, 0x3e0];
const SCALES: [u32; 11] = [
    0x138, 0x144, 0x150, 0x1e4, 0x288, 0x294, 0x2a0, 0x334, 0x3d0, 0x410, 0x420,
];
const REFS: [usize; 5] = [0x48, 0xe0, 0xe4, 0x104, 0x254];

fn get(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}
fn put(bytes: &mut [u8], at: usize, word: u32) {
    bytes[at..at + 4].copy_from_slice(&word.to_le_bytes());
}
fn packet(header: [u32; 8], regs: [RealBytes; 8], memory: &[u8; 0x440]) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, word) in header.into_iter().enumerate() {
        put(&mut bytes, i * 4, word);
    }
    for (dst, reg) in bytes[32..112].chunks_exact_mut(10).zip(regs) {
        dst.copy_from_slice(&reg);
    }
    bytes[112..REQUEST].copy_from_slice(memory);
    bytes
}
type RealBytes = [u8; 10];

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let [op, count, id, scale, order, sw, tw, mxcsr] = std::array::from_fn(|i| get(bytes, 4 * i));
    let mut stack = X87Stack {
        status: sw as u16,
        tags: tw as u16,
        st: std::array::from_fn(|i| bytes[32 + i * 10..42 + i * 10].try_into().unwrap()),
    };
    let original: [u8; 0x440] = bytes[112..REQUEST].try_into().unwrap();
    let mut memory = original;
    for (at, target) in REFS.into_iter().zip([
        0xe0,
        INST[(order & 1) as usize],
        INST[((order >> 1) & 1) as usize],
        DOC[0],
        DOC[1],
    ]) {
        put(&mut memory, at, BASE + target);
    }
    put(&mut memory, 0x4c, count);
    let mut heap = Heap::default();
    heap.blocks.insert(
        BASE,
        memory
            .chunks_exact(4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
            .collect(),
    );
    let result = match op {
        0 => find_instance_6390(&heap, BASE, id),
        1 => set_instance_scale_47d0(
            &mut heap,
            &mut stack,
            BASE,
            id,
            if scale == 0 { 0 } else { BASE + scale },
        ),
        2 => rebuild_instance_transform_7c90(&mut heap, &mut stack, BASE + INST[(id & 1) as usize]),
        _ => panic!("invalid operation {op}"),
    }
    .unwrap();
    let words = heap.blocks.remove(&BASE).unwrap();
    for (dst, word) in memory.chunks_exact_mut(4).zip(words) {
        dst.copy_from_slice(&word.to_le_bytes());
    }
    for at in REFS {
        put(&mut memory, at, get(&original, at));
    }
    let out = &mut bytes[REQUEST..];
    for (i, word) in [
        if result == 0 { 0 } else { result - BASE },
        0x7f,
        u32::from(stack.status),
        u32::from(stack.tags),
        mxcsr,
    ]
    .into_iter()
    .enumerate()
    {
        put(out, i * 4, word);
    }
    for (dst, reg) in out[20..100].chunks_exact_mut(10).zip(stack.st) {
        dst.copy_from_slice(&reg);
    }
    out[100..].copy_from_slice(&memory);
    0
}

fn fixed_memory() -> [u8; 0x440] {
    let mut m = [0; 0x440];
    for i in 0..0x440 / 4 {
        put(
            &mut m,
            4 * i,
            0x1111_0000 ^ (i as u32).wrapping_mul(0x0101_0101),
        );
    }
    for (inst, doc) in INST.into_iter().zip(DOC) {
        let at = inst as usize;
        put(&mut m, at + 0x10, 0x42);
        for (i, v) in [
            0x3f80_0000,
            0xc000_0000,
            0x3f00_0000,
            0x4080_0000,
            0xc0a0_0000,
            0x40c0_0000,
        ]
        .into_iter()
        .enumerate()
        {
            put(&mut m, at + 0x38 + 4 * i, v);
        }
        for i in 0..16 {
            put(
                &mut m,
                at + 0x50 + 4 * i,
                if matches!(i, 0 | 5 | 10 | 15) {
                    0x3f80_0000
                } else {
                    0
                },
            );
        }
        for (i, v) in [0x4000_0000, 0x4040_0000, 0x4080_0000]
            .into_iter()
            .enumerate()
        {
            put(&mut m, doc as usize + 0x30 + 4 * i, v);
        }
    }
    m
}

#[test]
fn fixed_native_snapshots() {
    for case in 0..4 {
        let mut m = fixed_memory();
        let (op, count, id, scale, order) = match case {
            0 => (0, 2, 0x42, 0, 1),
            1 => (1, 2, 0x42, 0x138, 0),
            2 => {
                for (at, v) in [
                    (0x138, 0xffc5_6789),
                    (0x3d0, 0x7fc1_2345),
                    (0x13c, 0x8000_0000),
                    (0x3d4, 0x3f80_0000),
                    (0x3d8, 0x7f81_2345),
                ] {
                    put(&mut m, at, v);
                }
                (1, 1, 0x42, 0x138, 0)
            }
            _ => {
                for (at, v) in [
                    (0x288, 0x7fc4_5678),
                    (0x28c, 0x8000_0000),
                    (0x290, 0x7f81_2345),
                    (0x2a4, 0xffc1_2345),
                ] {
                    put(&mut m, at, v);
                }
                (2, 0, 1, 0, 0)
            }
        };
        let mut expected = m;
        put(&mut expected, 0x4c, count);
        let matrix: Option<(usize, [u32; 16])> = match case {
            0 => None,
            1 => {
                for (i, v) in [0x4000_0000, 0xc0c0_0000, 0x4000_0000]
                    .into_iter()
                    .enumerate()
                {
                    put(&mut expected, 0x138 + 4 * i, v);
                }
                Some((
                    0x1e4,
                    [
                        0x40000000, 0x80000000, 0, 0x40800000, 0, 0xc0c00000, 0, 0xc0a00000, 0,
                        0x80000000, 0x40000000, 0x40c00000, 0, 0, 0, 0x3f800000,
                    ],
                ))
            }
            2 => {
                put(&mut expected, 0x140, 0x7fc1_2345);
                Some((
                    0x1e4,
                    [
                        0xffc56789, 0x80000000, 0x7fc12345, 0x40800000, 0xffc56789, 0x80000000,
                        0x7fc12345, 0xc0a00000, 0xffc56789, 0x80000000, 0x7fc12345, 0x40c00000, 0,
                        0, 0, 0x3f800000,
                    ],
                ))
            }
            _ => Some((
                0x334,
                [
                    0x7fc45678, 0xffc12345, 0x7fc12345, 0x40800000, 0x7fc45678, 0x80000000,
                    0x7fc12345, 0xc0a00000, 0x7fc45678, 0x80000000, 0x7fc12345, 0x40c00000, 0, 0,
                    0, 0x3f800000,
                ],
            )),
        };
        if let Some((at, values)) = matrix {
            for (i, v) in values.into_iter().enumerate() {
                put(&mut expected, at + 4 * i, v);
            }
        }
        let mut p = packet(
            [op, count, id, scale, order, 0, 0xffff, 0x1f80],
            [[0; 10]; 8],
            &m,
        );
        run(&mut p);
        let out = &p[REQUEST..];
        let result = [0x250, 0x1e4, 0x1e4, 0x334][case];
        assert_eq!(
            [
                get(out, 0),
                get(out, 4),
                get(out, 8),
                get(out, 12),
                get(out, 16)
            ],
            [result, 0x7f, if case >= 2 { 1 } else { 0 }, 0xffff, 0x1f80],
            "case {case}"
        );
        let mut regs = [[0; 10]; 8];
        if case == 1 {
            regs[7] = [0, 0, 0, 0, 0, 0, 0, 0x80, 0, 0x40];
        }
        if case >= 2 {
            regs[7] = [0, 0, 0, 0, 0, 0x45, 0x23, 0xc1, 0xff, 0x7f];
        }
        for (a, b) in out[20..100].chunks_exact(10).zip(regs) {
            assert_eq!(a, b, "case {case} x87");
        }
        assert_eq!(out[100..], expected, "case {case} memory");
    }
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_EFFECT_TRANSFORM_ORACLE")
        .unwrap_or_else(|| PathBuf::from("target/oracle/effect_transform.exe").into_os_string());
    let dll = std::env::var_os("FPARKAN_EFFECT_DLL").unwrap_or_else(|| {
        PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy\Effect.dll").into_os_string()
    });
    let mut command = Command::new(exe);
    command.arg(dll).arg("--vectors");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
#[ignore = "requires the SHA-checked Effect.dll and x86 transform oracle"]
fn generated_matches_original() {
    let word = prop_oneof![1 => any::<u32>(), 4 => proptest::sample::select(vec![0,0x80000000,1,0x007fffff,0x3f800000,0x7f800000,0x7f812345,0xffc56789])];
    property::compare(
        "Effect.dll RVA 0x6390/0x47d0/0x7c90",
        property::seed(0x47d0),
        1024,
        (
            0u32..3,
            0u32..3,
            0u32..4,
            0u32..4,
            0u32..11,
            any::<u32>(),
            any::<u64>(),
            prop::collection::vec(word, 272),
        ),
        |(op, count, order, mode, scale_index, random, seed, words)| {
            let mut m = [0; 0x440];
            for (i, v) in words.into_iter().enumerate() {
                put(&mut m, i * 4, v);
            }
            let ids = [random & 7, (random >> 3) & 7];
            for i in 0..2 {
                put(&mut m, INST[i] as usize + 0x10, ids[i]);
            }
            let id = match mode {
                0 => ids[0],
                1 => ids[1],
                2 => 0xffff_ffff,
                _ => random,
            };
            let hit = (0..count).any(|i| ids[((order >> i) & 1) as usize] == id);
            let scale = if scale_index == 10 && (op != 1 || !hit) {
                0
            } else {
                SCALES[(scale_index % 10) as usize]
            };
            let regs = std::array::from_fn(|i| {
                let mut r = [0; 10];
                r[..8].copy_from_slice(&(seed.rotate_left(i as u32 * 7) | 1 << 63).to_le_bytes());
                r[8..].copy_from_slice(&0x3fffu16.to_le_bytes());
                r
            });
            let top = (mode * 2) & 7;
            let sw = (top << 11) | if mode == 1 { 0x20 } else { 0 };
            let mut tw = 0xffffu32;
            for i in 0..mode {
                let shift = ((top + i) & 7) * 2;
                tw &= !(3 << shift);
            }
            packet(
                [
                    op,
                    count,
                    id,
                    scale,
                    order,
                    sw,
                    tw,
                    if mode & 1 == 0 { 0x1f80 } else { 0x1fa0 },
                ],
                regs,
                &m,
            )
        },
        original,
        run,
    );
}

#[test]
fn invalid_operands_preserve_prior_effects() {
    let mut heap = Heap::default();
    heap.blocks.insert(BASE + 0x4c, vec![0]);
    assert_eq!(find_instance_6390(&heap, BASE, 1), Ok(0));
    heap.blocks.insert(BASE + 0x4c, vec![1]);
    assert_eq!(
        find_instance_6390(&heap, BASE, 1),
        Err(TransformError::Read {
            rva: 0x639c,
            address: BASE + 0x48
        })
    );
    let mut heap = Heap::default();
    heap.blocks
        .insert(BASE, (0..0x90 / 4).map(|i| i as u32).collect());
    heap.blocks.insert(BASE + 0xe4, vec![0xaaaa_aaaa]);
    let mut stack = X87Stack::EMPTY;
    assert_eq!(
        rebuild_instance_transform_7c90(&mut heap, &mut stack, BASE),
        Err(TransformError::Write {
            rva: 0x7ca4,
            address: BASE + 0xe8
        })
    );
    assert_eq!(heap.word(BASE + 0xe4, 0), 0x50 / 4);
    assert_eq!(stack, X87Stack::EMPTY);
    let mut heap = Heap::default();
    heap.blocks.insert(0x1001, vec![0x44332211]);
    heap.blocks.insert(0x1005, vec![0x88776655]);
    assert_eq!(read_word(&heap, 0x1003, 7), Ok(0x66554433));
    assert_eq!(write_word(&mut heap, 0x1003, 0xaabbccdd, 8), Ok(()));
    assert_eq!(read_word(&heap, 0x1003, 7), Ok(0xaabbccdd));
    assert_eq!(
        write_word(&mut heap, 0x1007, 0, 8),
        Err(TransformError::Write {
            rva: 8,
            address: 0x1009
        })
    );
}
