use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::path::{Path, PathBuf};
use std::process::Command;

const REQUEST: usize = 58 * 4;
const RESPONSE: usize = 104 * 4;
const STORAGE: u32 = 0x2fff8;
const OBJECT: u32 = STORAGE + 8;
const IMAGE: u32 = 0x1000_0000;
const SCENE: u32 = 0x7654_3210;

fn get(bytes: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(bytes[index * 4..index * 4 + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], index: usize, value: u32) {
    bytes[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
}

fn storage(heap: &Heap) -> [u32; 50] {
    std::array::from_fn(|index| heap.word(STORAGE + index as u32 * 4, 0))
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let input: [u32; 58] = std::array::from_fn(|index| get(bytes, index));
    let mut heap = Heap::default();
    heap.blocks.insert(STORAGE, input[8..].to_vec());
    let mut response = [0; 104];
    let scene = SCENE + input[3] * 0x1000;
    let eax = match input[0] {
        0 => construct_3ae0(&mut heap, OBJECT, scene, IMAGE),
        1 => create_fx_manager_140c0(
            &mut heap,
            input[1],
            input[2],
            scene,
            IMAGE,
            |heap, size, site| {
                assert_eq!(response[1], 0, "operator new call order");
                response[1] = 1;
                response[2] = site;
                response[3] = size;
                response[4..54].copy_from_slice(&storage(heap));
                if input[7] != 0 {
                    heap.set_word(STORAGE + 4, heap.word(STORAGE + 4, 0) ^ 0x1234_5678, 0);
                    heap.set_word(
                        STORAGE + 48 * 4,
                        heap.word(STORAGE + 48 * 4, 0) ^ 0x8765_4321,
                        0,
                    );
                }
                if input[6] != 0 {
                    0
                } else {
                    OBJECT
                }
            },
        ),
        2 => query_3ca0(&mut heap, OBJECT + 4, input[5], OBJECT + input[4] * 4),
        _ => panic!("invalid operation {}", input[0]),
    };
    response[0] = eax;
    response[54..].copy_from_slice(&storage(&heap));
    assert_eq!(heap.blocks.len(), 1, "unexpected allocation");
    assert!(heap.views.is_empty() && heap.modules.is_empty());
    for (index, value) in response.into_iter().enumerate() {
        put(&mut bytes[REQUEST..], index, value);
    }
    0
}

fn packet(header: [u32; 8], words: [u32; 50]) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (index, value) in header.into_iter().chain(words).enumerate() {
        put(&mut bytes, index, value);
    }
    bytes
}

fn fixed_inputs() -> Vec<Vec<u8>> {
    let words = std::array::from_fn(|index| 0xabcd_0000 + index as u32 * 0x101);
    [
        [0, 0, 0, 0, 0, 0, 0, 0],
        [1, 0x1111_1111, 0x2222_2222, 0, 0, 0, 0, 1],
        [1, 0x1111_1111, 0x2222_2222, 0, 0, 0, 1, 1],
        [2, 0, 0, 0, 0, 0, 0, 0],
        [2, 0, 0, 0, 2, 0x13, 0, 0],
        [2, 0, 0, 0, 45, 0x13, 0, 0],
        [2, 0, 0, 0, 2, 0x302, 0, 0],
    ]
    .into_iter()
    .map(|header| packet(header, words))
    .collect()
}

// Complete 46-DWORD native constructor snapshot for SCENE.
const CONSTRUCTED: [u32; 46] = [
    0x1001_e478,
    0x1001_e470,
    0x7654_3210,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0,
    0x1001_e4d4,
    0,
    0,
    0,
    0x1001_e4e0,
    0,
    0,
    0,
    0x1001_e4e0,
    0,
    0,
    0,
    0x1001_e4d0,
    0,
    0,
    0,
    0x1001_e4cc,
    0,
    0,
    0,
    0,
    0xffff_fffe,
    0,
    0,
    0,
    8,
    0,
    0,
    0,
];

#[test]
fn fixed_native_snapshots() {
    let headers = [
        [OBJECT, 0, 0, 0],
        [OBJECT + 4, 1, 0x140c5, 0xb8],
        [0, 1, 0x140c5, 0xb8],
        [1, 0, 0, 0],
        [1, 0, 0, 0],
        [1, 0, 0, 0],
        [0, 0, 0, 0],
    ];
    for (index, (mut bytes, header)) in fixed_inputs().into_iter().zip(headers).enumerate() {
        let initial: [u32; 50] = std::array::from_fn(|i| get(&bytes, 8 + i));
        let mut expected = [0; 104];
        expected[..4].copy_from_slice(&header);
        if header[1] != 0 {
            expected[4..54].copy_from_slice(&initial);
        }
        let final_words = &mut expected[54..];
        final_words.copy_from_slice(&initial);
        match index {
            0 => final_words[2..48].copy_from_slice(&CONSTRUCTED),
            1 | 2 => {
                final_words[1] = 0xb9f9_5779;
                final_words[48] = 0x2ca8_7311;
                if index == 1 {
                    final_words[2..48].copy_from_slice(&CONSTRUCTED);
                }
            }
            3 => final_words[2] = OBJECT,
            4 => final_words[4] = OBJECT,
            5 => final_words[47] = OBJECT,
            6 => {}
            _ => unreachable!(),
        }
        assert_eq!(run(&mut bytes), 0);
        let actual: [u32; 104] = std::array::from_fn(|i| get(&bytes[REQUEST..], i));
        assert_eq!(actual, expected, "native vector {index}");
    }
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_EFFECT_MANAGER_ORACLE").unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/effect_manager.exe")
            .into_os_string()
    });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy").into_os_string());
    let mut command = Command::new(exe);
    command
        .arg(Path::new(&root).join("Effect.dll"))
        .arg("--stdio");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn compare_original(inputs: Vec<Vec<u8>>) {
    let results = original(&inputs);
    assert_eq!(results.len(), inputs.len());
    for (index, (mut bytes, (eax, expected))) in inputs.into_iter().zip(results).enumerate() {
        assert_eq!(run(&mut bytes), eax, "case {index} return");
        for (offset, (&actual, &want)) in bytes.iter().zip(&expected).enumerate() {
            assert_eq!(actual, want, "case {index} byte {offset:#x}");
        }
    }
}

#[test]
#[ignore = "requires GOG Effect.dll and the standalone x86 fixture"]
fn fixed_vectors_match_original_full() {
    compare_original(fixed_inputs());
}

#[test]
#[ignore = "requires GOG Effect.dll and the standalone x86 fixture"]
fn generated_vectors_match_original_full() {
    let id = prop_oneof![
        Just(0),
        Just(0x13),
        Just(0x12),
        Just(0x14),
        Just(0x302),
        Just(u32::MAX),
        any::<u32>()
    ];
    let destination = prop_oneof![Just(0), Just(45), 0u32..46];
    let strategy = (
        0u32..3,
        any::<u32>(),
        any::<u32>(),
        0u32..4,
        destination,
        id,
        any::<bool>(),
        any::<bool>(),
        prop::collection::vec(any::<u32>(), 50),
    );
    property::compare(
        "Effect.dll RVA 0x3ae0/0x140c0/0x3ca0",
        property::seed(0x140c0),
        1024,
        strategy,
        |(op, p0, p1, scene, out, id, fail, touch, words)| {
            packet(
                [
                    op,
                    p0,
                    p1,
                    scene,
                    out,
                    id,
                    u32::from(fail),
                    u32::from(touch),
                ],
                words.try_into().unwrap(),
            )
        },
        original,
        run,
    );
}

#[test]
fn interface_subtraction_wraps_without_reading_the_receiver() {
    // The original reads ECX as a word only. Exercise the arithmetic limits
    // here. All native query packets use a constructed secondary interface.
    let mut heap = Heap::default();
    heap.blocks.insert(STORAGE, vec![0]);
    for (outer, id, expected) in [
        (0, 0, 0xffff_fffc),
        (4, 0x13, 0),
        (u32::MAX, 0x13, 0xffff_fffb),
    ] {
        assert_eq!(query_3ca0(&mut heap, outer, id, STORAGE), 1);
        assert_eq!(heap.word(STORAGE, 0), expected);
    }
}
