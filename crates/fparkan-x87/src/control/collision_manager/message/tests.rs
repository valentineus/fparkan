use super::*;
use crate::control::collision_manager::query_1cdb0;
use crate::{oracle, property};
use proptest::prelude::*;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::Command;

const REQUEST: usize = 17 * 4;
const RESPONSE: usize = 54 * 4;
const OBJECT: u32 = 0x30000;
const A: u32 = 0x40000;
const B: u32 = 0x50000;
const OUT: u32 = 0x70000;
const IMAGE: u32 = 0x1000_0000;
const TABLE: u32 = IMAGE + 0x3c178;
const ALT: u32 = IMAGE + 0x3c200;
const SECONDARY: u32 = IMAGE + 0x3c170;

fn get(bytes: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
}
fn put(bytes: &mut [u8], i: usize, value: u32) {
    bytes[i * 4..i * 4 + 4].copy_from_slice(&value.to_le_bytes());
}
fn state(heap: &Heap) -> [u32; 7] {
    std::array::from_fn(|i| heap.word(OBJECT + i as u32 * 4, 0))
}
fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let input: [u32; 17] = std::array::from_fn(|i| get(bytes, i));
    let [op, msg, arg, id, outer, mutate, writes, succeeds, external] =
        input[..9].try_into().unwrap();
    assert!(op < 2 && outer < 3);
    let mut heap = Heap::default();
    heap.blocks.insert(
        OBJECT,
        vec![
            TABLE,
            SECONDARY,
            [0, A, B][outer as usize],
            input[9],
            input[10],
            input[11],
            input[12],
        ],
    );
    heap.blocks.insert(A, vec![0x60000]);
    heap.blocks.insert(B, vec![0x60000]);
    heap.blocks.insert(OUT, vec![external]);
    for (address, method) in [(TABLE, 0x2fd80), (ALT, 0x2fd80), (SECONDARY, 0x1cdb0)] {
        heap.map_module(
            address,
            std::sync::Arc::from((IMAGE + method).to_le_bytes()),
        );
    }
    let events = RefCell::new(Vec::<[u32; 11]>::new());
    let mut dispatch =
        |heap: &mut Heap, receiver: u32, table: u32, id: u32, out: u32, site: u32| {
            assert_eq!(heap.word(table, site), IMAGE + 0x2fd80);
            query_2fd80(
                heap,
                receiver,
                id,
                out,
                |heap, target, table, id, out, site| {
                    if target == OBJECT + 4 {
                        assert_eq!(heap.word(table, site), IMAGE + 0x1cdb0);
                        return query_1cdb0(heap, target, id, out);
                    }
                    assert!(target == A || target == B);
                    let index = if (OBJECT..OBJECT + 28).contains(&out) {
                        (out - OBJECT) / 4
                    } else {
                        0xff
                    };
                    let mut event = [0; 11];
                    event[..4].copy_from_slice(&[1, target, id, index]);
                    event[4..].copy_from_slice(&state(heap));
                    events.borrow_mut().push(event);
                    let which = match id {
                        0x17 => 1,
                        0x11 => 2,
                        _ => 0,
                    };
                    if events.borrow().len() == 1 {
                        if mutate & 1 != 0 {
                            heap.set_word(OBJECT, ALT, 0);
                        }
                        if mutate & 2 != 0 {
                            heap.set_word(OBJECT + 8, B, 0);
                        }
                    }
                    if writes & (1 << which) != 0 {
                        heap.set_word(out, input[13 + which], site);
                    }
                    (succeeds >> which) & 1
                },
            )
        };
    let eax = if op == 0 {
        message_1ce00(&mut heap, OBJECT, TABLE, msg, arg, &mut dispatch, |heap| {
            let mut event = [0; 11];
            event[0] = 2;
            event[4..].copy_from_slice(&state(heap));
            events.borrow_mut().push(event);
            input[16]
        })
    } else {
        query_2fd80(
            &mut heap,
            OBJECT,
            id,
            OUT,
            |heap, target, table, id, out, site| {
                if target == OBJECT + 4 {
                    assert_eq!(heap.word(table, site), IMAGE + 0x1cdb0);
                    query_1cdb0(heap, target, id, out)
                } else {
                    assert!(target == A || target == B);
                    let mut event = [0; 11];
                    event[..4].copy_from_slice(&[1, target, id, 0xff]);
                    event[4..].copy_from_slice(&state(heap));
                    events.borrow_mut().push(event);
                    if mutate & 1 != 0 {
                        heap.set_word(OBJECT, ALT, 0);
                    }
                    if mutate & 2 != 0 {
                        heap.set_word(OBJECT + 8, B, 0);
                    }
                    let which = match id {
                        0x17 => 1,
                        0x11 => 2,
                        _ => 0,
                    };
                    if writes & (1 << which) != 0 {
                        heap.set_word(out, input[13 + which], site);
                    }
                    (succeeds >> which) & 1
                }
            },
        )
    };
    let mut response = [0; 54];
    response[0] = eax;
    response[1] = events.borrow().len() as u32;
    response[2..9].copy_from_slice(&state(&heap));
    response[9] = heap.word(OUT, 0);
    for (i, event) in events.into_inner().iter().enumerate() {
        response[10 + i * 11..21 + i * 11].copy_from_slice(event);
    }
    for (i, value) in response.into_iter().enumerate() {
        put(&mut bytes[REQUEST..], i, value);
    }
    0
}
fn packet(words: [u32; 17]) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, word) in words.into_iter().enumerate() {
        put(&mut bytes, i, word);
    }
    bytes
}
fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_COLLISION_MESSAGE_ORACLE").unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/control-collision-message.exe")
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
fn message_paths_and_query_order() {
    for (msg, arg, expected) in [(0, 0, TABLE), (4, 123, 123)] {
        let mut words = [0; 17];
        words[..5].copy_from_slice(&[0, msg, arg, 0, 1]);
        let mut bytes = packet(words);
        assert_eq!(run(&mut bytes), 0);
        assert_eq!(get(&bytes[REQUEST..], 0), expected);
        assert_eq!(get(&bytes[REQUEST..], 1), 0);
    }
    let mut words = [0; 17];
    words[..9].copy_from_slice(&[0, 4, 0, 0, 1, 3, 7, 0, 0]);
    words[13..16].copy_from_slice(&[11, 22, 33]);
    words[16] = 44;
    let mut bytes = packet(words);
    run(&mut bytes);
    let result = &bytes[REQUEST..];
    assert_eq!(get(result, 0), 44);
    assert_eq!(get(result, 1), 4);
    for (i, id) in [6, 0x17, 0x11].into_iter().enumerate() {
        assert_eq!(get(result, 12 + i * 11), id);
    }
    assert_eq!(
        [
            get(result, 5),
            get(result, 6),
            get(result, 7),
            get(result, 8)
        ],
        [11, 22, 33, 44]
    );
    assert_eq!(get(result, 2), ALT);
    assert_eq!(get(result, 4), B);
}

#[test]
#[ignore = "requires GOG Control.dll and the standalone x86 fixture"]
fn fixed_vectors_match_original_full() {
    let mut inputs = Vec::new();
    for op in 0..2 {
        for (msg, arg) in [(0, 0), (4, 0), (4, 1), (4, u32::MAX)] {
            for id in [0, 6, 0x11, 0x17, 0x203, u32::MAX] {
                for outer in 0..3 {
                    for mutate in 0..4 {
                        for (writes, succeeds) in [(0, 0), (7, 7), (5, 2)] {
                            inputs.push(packet([
                                op, msg, arg, id, outer, mutate, writes, succeeds, 0x1122, 0x33,
                                0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa,
                            ]));
                        }
                    }
                }
            }
        }
    }
    for (index, (mut input, (eax, expected))) in
        inputs.iter().cloned().zip(original(&inputs)).enumerate()
    {
        assert_eq!(run(&mut input), eax, "case {index} return");
        assert_eq!(input, expected, "case {index} state and calls");
    }
}

#[test]
#[ignore = "requires GOG Control.dll and the standalone x86 fixture"]
fn generated_vectors_match_original_full() {
    let strategy = (
        0_u32..2,
        prop_oneof![Just(4), any::<u32>()],
        any::<u32>(),
        prop_oneof![Just(0), Just(0x203), any::<u32>()],
        0_u32..3,
        0_u32..4,
        0_u32..8,
        0_u32..8,
        prop::collection::vec(any::<u32>(), 9),
    );
    property::compare(
        "Control.dll RVA 0x1ce00/0x2fd80",
        property::seed(0x1ce00),
        1024,
        strategy,
        |(op, msg, arg, id, outer, mutate, writes, succeeds, tail)| {
            let mut words = [0; 17];
            words[..8].copy_from_slice(&[op, msg, arg, id, outer, mutate, writes, succeeds]);
            words[8..].copy_from_slice(&tail);
            packet(words)
        },
        original,
        run,
    );
}
