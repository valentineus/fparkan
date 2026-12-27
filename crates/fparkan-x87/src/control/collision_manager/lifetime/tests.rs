use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::path::{Path, PathBuf};
use std::process::Command;

const REQUEST: usize = 25 * 4;
const RESPONSE: usize = 80 * 4;
const STORAGE: u32 = 0x2fff8;
const OBJECT: u32 = STORAGE + 8;
const A: u32 = 0x40000;
const B: u32 = 0x50000;
const IMAGE: u32 = 0x1000_0000;

fn get(bytes: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(bytes[index * 4..index * 4 + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], index: usize, value: u32) {
    bytes[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
}

fn selected(index: u32) -> u32 {
    [0, A, B][index as usize]
}

fn snapshot(heap: &Heap) -> [u32; 17] {
    std::array::from_fn(|i| heap.word(OBJECT + i as u32 * 4, 0))
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let [op, flags, first, second] = std::array::from_fn(|i| get(bytes, i));
    assert!(op < 3 && first < 3 && second < 3);
    let mut heap = Heap::default();
    heap.blocks
        .insert(STORAGE, (0..21).map(|i| get(bytes, i + 4)).collect());
    heap.set_word(OBJECT + 0x20, selected(first), 0);
    heap.set_word(OBJECT + 0x30, selected(second), 0);
    if op != 0 {
        heap.set_word(OBJECT, IMAGE + 0x3c178, 0);
    }
    let mut response = [0; 80];
    let mut n = 0;
    let mut delete = |heap: &mut Heap, ptr: u32, site: u32| {
        let start = 2 + n * 19;
        response[start..start + 2].copy_from_slice(&[ptr, site]);
        response[start + 2..start + 19].copy_from_slice(&snapshot(heap));
        n += 1;
    };
    let eax = match op {
        0 => destroy_1d5d0(&mut heap, OBJECT, flags, IMAGE, &mut delete),
        1 | 2 => release_1cdf0(
            &mut heap,
            if op == 1 { OBJECT } else { 0 },
            |heap, this, table, flags, site| {
                assert_eq!((table, flags, site), (IMAGE + 0x3c178, 1, 0x1cdf8));
                destroy_1d5d0(heap, this, flags, IMAGE, &mut delete);
            },
        ),
        _ => unreachable!(),
    };
    response[0] = eax;
    response[1] = n as u32;
    for i in 0..21 {
        response[59 + i] = heap.word(STORAGE + i as u32 * 4, 0);
    }
    for (i, value) in response.into_iter().enumerate() {
        put(&mut bytes[REQUEST..], i, value);
    }
    0
}

fn packet(header: [u32; 4], words: [u32; 21]) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, value) in header.into_iter().chain(words).enumerate() {
        put(&mut bytes, i, value);
    }
    bytes
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_COLLISION_LIFETIME_ORACLE").unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/control-collision-lifetime.exe")
            .into_os_string()
    });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy").into_os_string());
    let mut command = Command::new(exe);
    command
        .arg(Path::new(&root).join("Control.dll"))
        .arg("--stdio");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn release_and_destroy_order() {
    let words = std::array::from_fn(|i| 0xabcd_0000 + i as u32);
    for op in 0..3 {
        for flags in [0, 1, 2, 3, 0xffff_fffe, u32::MAX] {
            for first in 0..3 {
                for second in 0..3 {
                    let mut bytes = packet([op, flags, first, second], words);
                    assert_eq!(run(&mut bytes), 0);
                    let result = &bytes[REQUEST..];
                    let released = op == 1;
                    let expected_count = if op == 2 {
                        0
                    } else {
                        u32::from(second != 0)
                            + u32::from(first != 0)
                            + u32::from(released || flags & 1 != 0)
                    };
                    assert_eq!(get(result, 1), expected_count);
                    assert_eq!(get(result, 0), if op == 0 { OBJECT } else { 0 });
                    if op != 2 {
                        let mut i = 0;
                        for (ptr, site) in [
                            (selected(second), 0x1d5ef),
                            (selected(first), 0x1d606),
                            (
                                if released || flags & 1 != 0 {
                                    OBJECT
                                } else {
                                    0
                                },
                                0x1d616,
                            ),
                        ] {
                            if ptr != 0 {
                                assert_eq!(
                                    (get(result, 2 + i * 19), get(result, 3 + i * 19)),
                                    (ptr, site)
                                );
                                i += 1;
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
#[ignore = "requires GOG Control.dll and the standalone x86 fixture"]
fn fixed_vectors_match_original_full() {
    let words = std::array::from_fn(|i| 0x1234_0000 + i as u32 * 0x101);
    let mut inputs = Vec::new();
    for op in 0..3 {
        for flags in [0, 1, 2, 3, u32::MAX] {
            for first in 0..3 {
                for second in 0..3 {
                    inputs.push(packet([op, flags, first, second], words));
                }
            }
        }
    }
    for (index, (mut input, (eax, expected))) in
        inputs.iter().cloned().zip(original(&inputs)).enumerate()
    {
        assert_eq!(run(&mut input), eax, "case {index} return");
        assert_eq!(input, expected, "case {index} memory and delete calls");
    }
}

#[test]
#[ignore = "requires GOG Control.dll and the standalone x86 fixture"]
fn generated_vectors_match_original_full() {
    let strategy = (
        0_u32..3,
        any::<u32>(),
        0_u32..3,
        0_u32..3,
        prop::collection::vec(any::<u32>(), 21),
    );
    property::compare(
        "Control.dll RVA 0x1cdf0/0x1d5d0",
        property::seed(0x1d5d0),
        1024,
        strategy,
        |(op, flags, first, second, words)| {
            packet([op, flags, first, second], words.try_into().unwrap())
        },
        original,
        run,
    );
}
