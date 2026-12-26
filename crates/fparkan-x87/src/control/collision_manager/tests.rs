use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::path::{Path, PathBuf};
use std::process::Command;

const REQUEST: usize = 27 * 4;
const RESPONSE: usize = 47 * 4;
const STORAGE: u32 = 0x2fff8;
const OBJECT: u32 = STORAGE + 8;
const OUT: u32 = 0x40000;
const IMAGE: u32 = 0x1000_0000;
const SCENE: u32 = 0x0afd_65b4;

fn get(bytes: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(bytes[index * 4..index * 4 + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], index: usize, value: u32) {
    bytes[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
}

fn storage(heap: &Heap) -> [u32; 21] {
    std::array::from_fn(|index| heap.word(STORAGE + index as u32 * 4, 0))
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let input: [u32; 27] = std::array::from_fn(|index| get(bytes, index));
    assert!(input[1] < 4 && input[3] < 2 && input[4] < 2);
    let mut heap = Heap::default();
    heap.blocks.insert(STORAGE, input[6..].to_vec());
    heap.blocks.insert(OUT, vec![input[5]]);
    let scene = SCENE + input[1] * 0x1000;
    let mut response = [0; 47];
    response[4] = input[5];
    let eax = match input[0] {
        0 => construct_1cd50(&mut heap, OBJECT, scene, IMAGE),
        1 => create_coll_manager_325d0(&mut heap, scene, IMAGE, |heap, size, site| {
            assert_eq!(response[1], 0, "operator new call order");
            response[1] = 1;
            response[2] = site;
            response[3] = size;
            response[5..26].copy_from_slice(&storage(heap));
            if input[4] != 0 {
                heap.set_word(STORAGE + 4, heap.word(STORAGE + 4, 0) ^ 0x1234_5678, 0);
                heap.set_word(
                    STORAGE + 19 * 4,
                    heap.word(STORAGE + 19 * 4, 0) ^ 0x8765_4321,
                    0,
                );
            }
            if input[3] != 0 {
                0
            } else {
                OBJECT
            }
        }),
        2 => {
            assert_eq!(construct_1cd50(&mut heap, OBJECT, scene, IMAGE), OBJECT);
            query_1cdb0(&mut heap, OBJECT + 4, input[2], OUT)
        }
        _ => panic!("invalid operation {}", input[0]),
    };
    response[0] = eax;
    response[4] = heap.word(OUT, 0);
    response[26..].copy_from_slice(&storage(&heap));
    assert_eq!(heap.blocks.len(), 2);
    assert!(heap.views.is_empty() && heap.modules.is_empty());
    for (index, value) in response.into_iter().enumerate() {
        put(&mut bytes[REQUEST..], index, value);
    }
    0
}

fn packet(header: [u32; 6], words: [u32; 21]) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (index, value) in header.into_iter().chain(words).enumerate() {
        put(&mut bytes, index, value);
    }
    bytes
}

fn fixed_inputs() -> Vec<Vec<u8>> {
    let words = std::array::from_fn(|index| 0xabcd_0000 + index as u32 * 0x101);
    [
        [0, 0, 0, 0, 0, 0x1122_3344],
        [1, 1, 0, 0, 1, 0x1122_3344],
        [1, 2, 0, 1, 1, 0x1122_3344],
        [2, 3, 0, 0, 0, 0x1122_3344],
        [2, 3, 0x203, 0, 0, 0x1122_3344],
        [2, 3, 1, 0, 0, 0x1122_3344],
        [2, 3, 0x202, 0, 0, 0x1122_3344],
        [2, 3, 0x204, 0, 0, 0x1122_3344],
        [2, 3, u32::MAX, 0, 0, 0x1122_3344],
    ]
    .into_iter()
    .map(|header| packet(header, words))
    .collect()
}

// Complete native 17-DWORD constructed object, with mapped image/scene addresses.
fn constructed(scene: u32) -> [u32; 17] {
    [
        0x1003_c178,
        0x1003_c170,
        scene,
        0,
        0,
        0,
        0,
        0x1003_c1a0,
        0,
        0,
        0,
        0x1003_c19c,
        0,
        0,
        0,
        0,
        0,
    ]
}

#[test]
fn query_writes_one_dword_even_when_it_straddles_storage_blocks() {
    for offset in 0..4 {
        for split in [false, true] {
            let mut heap = Heap::default();
            if split {
                heap.blocks.insert(OUT, vec![0xaaaa_aaaa]);
                heap.blocks.insert(OUT + 4, vec![0xaaaa_aaaa]);
            } else {
                heap.blocks.insert(OUT, vec![0xaaaa_aaaa; 2]);
            }
            assert_eq!(query_1cdb0(&mut heap, OBJECT + 4, 0x203, OUT + offset), 1);
            let mut expected = [0xaa; 8];
            expected[offset as usize..][..4].copy_from_slice(&OBJECT.to_le_bytes());
            assert_eq!(
                std::array::from_fn(|i| heap.byte(OUT + i as u32, 0)),
                expected
            );
        }
    }
}

#[test]
fn incomplete_destinations_are_unchanged_and_failed_queries_skip_the_store() {
    let mut heap = Heap::default();
    heap.blocks.insert(OUT, vec![0x1234_5678]);
    heap.map_view(OUT + 0x10000, vec![0x55; 4].into());
    heap.blocks.insert(u32::MAX - 3, vec![0xaaaa_aaaa]);
    let original = heap.blocks.clone();
    assert_eq!(heap.try_store_u32(OUT + 2, OBJECT), Err(OUT + 4));
    assert_eq!(
        heap.try_store_u32(OUT + 0x10000, OBJECT),
        Err(OUT + 0x10000)
    );
    assert_eq!(heap.try_store_u32(u32::MAX - 2, OBJECT), Err(0));
    assert_eq!(heap.try_store_u32(0, OBJECT), Err(0));
    assert_eq!(query_1cdb0(&mut heap, OBJECT + 4, 0x204, 0), 0);
    assert_eq!(heap.blocks, original);
}

#[test]
fn fixed_native_snapshots() {
    for (index, mut bytes) in fixed_inputs().into_iter().enumerate() {
        let initial: [u32; 21] = std::array::from_fn(|i| get(&bytes, i + 6));
        let scene = SCENE + get(&bytes, 1) * 0x1000;
        let mut expected = [0; 47];
        expected[4] = 0x1122_3344;
        expected[26..].copy_from_slice(&initial);
        if index == 1 || index == 2 {
            expected[1..4].copy_from_slice(&[1, 0x325d2, 0x44]);
            expected[5..26].copy_from_slice(&initial);
            expected[27] ^= 0x1234_5678;
            expected[45] ^= 0x8765_4321;
        }
        if index != 2 {
            expected[28..45].copy_from_slice(&constructed(scene));
        }
        match index {
            0 => expected[0] = OBJECT,
            1 => expected[0] = OBJECT + 4,
            2 => {}
            3 | 4 => {
                expected[0] = 1;
                expected[4] = OBJECT;
            }
            _ => {}
        }
        assert_eq!(run(&mut bytes), 0);
        let actual: [u32; 47] = std::array::from_fn(|i| get(&bytes[REQUEST..], i));
        assert_eq!(actual, expected, "native vector {index}");
    }
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_COLLISION_MANAGER_ORACLE").unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/layer1/render-vtable/s7m34-registration/control-collision-manager.exe")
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
#[ignore = "requires GOG Control.dll and the standalone x86 fixture"]
fn fixed_vectors_match_original_full() {
    let inputs = fixed_inputs();
    for (index, (mut input, (eax, expected))) in
        inputs.iter().cloned().zip(original(&inputs)).enumerate()
    {
        assert_eq!(run(&mut input), eax, "case {index} return");
        assert_eq!(input, expected, "case {index} memory");
    }
}

#[test]
#[ignore = "requires GOG Control.dll and the standalone x86 fixture"]
fn generated_vectors_match_original_full() {
    let id = prop_oneof![
        Just(0),
        Just(0x203),
        Just(1),
        Just(0x202),
        Just(0x204),
        any::<u32>()
    ];
    let strategy = (
        0_u32..3,
        0_u32..4,
        id,
        any::<bool>(),
        any::<bool>(),
        any::<u32>(),
        prop::collection::vec(any::<u32>(), 21),
    );
    property::compare(
        "Control.dll RVA 0x1cd50/0x1cdb0/0x325d0",
        property::seed(0x325d0),
        1024,
        strategy,
        |(op, scene, id, fail, touch, out, words)| {
            packet(
                [op, scene, id, u32::from(fail), u32::from(touch), out],
                words.try_into().unwrap(),
            )
        },
        original,
        run,
    );
}
