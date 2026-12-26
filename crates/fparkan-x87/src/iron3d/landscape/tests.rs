use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::path::{Path, PathBuf};
use std::process::Command;

const REQUEST: usize = 23 * 4;
const RESPONSE: usize = 33 * 4;
const GAME: u32 = 0x10000;
const STATE: u32 = 0x20000;
const AREA: u32 = 0x30000;
const SCENE: u32 = 0x40000;
const SCENE_TABLE: u32 = 0x50000;
const PROVIDER_A: u32 = 0x60000;
const PROVIDER_B: u32 = 0x61000;
const TABLE_A: u32 = 0x70000;
const TABLE_B: u32 = 0x71000;
const QUERY: u32 = 0x90000;
const METHOD_A: u32 = 0x90010;
const METHOD_B: u32 = 0x90020;
const IMAGE: u32 = 0x1000_0000;
const RESOLVED: u32 = 0x1020_3040;
const INITIAL: [u32; 6] = [
    0xaaaa_aaaa,
    0xcccc_cccc,
    0x5a17_cafe,
    0xdddd_dddd,
    0xeeee_eeee,
    0xffff_ffff,
];

fn get(bytes: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(bytes[index * 4..index * 4 + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], index: usize, value: u32) {
    bytes[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
}

fn provider(selector: u32) -> u32 {
    match selector {
        0 => 0,
        1 => PROVIDER_A,
        2 => PROVIDER_B,
        _ => panic!("invalid provider selector {selector}"),
    }
}

fn area_words(heap: &Heap) -> [u32; 7] {
    std::array::from_fn(|index| heap.word(AREA + index as u32 * 4, 0))
}

fn record(response: &mut [u32; 33], start: usize, args: [u32; 4], heap: &Heap) {
    response[start..start + 4].copy_from_slice(&args);
    response[start + 4..start + 11].copy_from_slice(&area_words(heap));
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let request: [u32; 23] = std::array::from_fn(|index| get(bytes, index));
    let mut heap = Heap::default();
    let mut game = vec![0; 8];
    game[7] = STATE;
    heap.blocks.insert(GAME, game);
    let mut state = vec![0; 0xae4 / 4];
    state[0xae0 / 4] = SCENE;
    heap.blocks.insert(STATE, state);
    heap.blocks.insert(
        AREA,
        vec![
            request[5],
            request[6],
            provider(request[0]),
            request[7],
            request[8],
            request[9],
            request[10],
        ],
    );
    heap.blocks.insert(SCENE, vec![SCENE_TABLE]);
    heap.blocks.insert(SCENE_TABLE, vec![QUERY]);
    heap.blocks.insert(PROVIDER_A, vec![TABLE_A]);
    heap.blocks.insert(PROVIDER_B, vec![TABLE_B]);
    heap.blocks.insert(TABLE_A, vec![0, 0, 0, 0, METHOD_A]);
    heap.blocks.insert(TABLE_B, vec![0, 0, 0, 0, METHOD_B]);
    let mut expected_heap = heap.clone();
    let mut response = [0; 33];

    let eax = bind_landscape_81ae0(
        &mut heap,
        &GAME,
        AREA,
        request[4],
        IMAGE,
        &mut response,
        |response, heap, target, scene, id, out| {
            assert_eq!(response[1], 0, "query order");
            record(response, 11, [target, scene, id, out], heap);
            response[1] = 1;
            if request[1] != 0 {
                heap.set_word(out, provider(request[1] - 1), 0);
            }
            for (index, slot) in [1, 3, 4, 5].into_iter().enumerate() {
                if request[11] & (1 << index) != 0 {
                    heap.set_word(AREA + slot * 4, request[12 + index], 0);
                }
            }
            if request[16] != 0 {
                heap.set_word(TABLE_A + 0x10, METHOD_B, 0);
                heap.set_word(TABLE_B + 0x10, METHOD_A, 0);
            }
            request[2]
        },
        |response, heap, target, object, first, second| {
            assert_eq!(response[1], 1, "method order");
            record(response, 22, [target, object, first, second], heap);
            response[1] = 2;
            for (index, slot) in [1, 2, 3, 4, 6].into_iter().enumerate() {
                if request[17] & (1 << index) != 0 {
                    let value = request[18 + index];
                    heap.set_word(
                        AREA + slot * 4,
                        if index == 1 { provider(value) } else { value },
                        0,
                    );
                }
            }
            request[3]
        },
    );
    response[0] = eax;
    response[2..9].copy_from_slice(&area_words(&heap));
    response[9] = heap.word(TABLE_A + 0x10, 0);
    response[10] = heap.word(TABLE_B + 0x10, 0);

    // Only the area and the two explicitly mutable virtual slots may change.
    expected_heap
        .blocks
        .insert(AREA, heap.blocks[&AREA].clone());
    for table in [TABLE_A, TABLE_B] {
        expected_heap.set_word(table + 0x10, heap.word(table + 0x10, 0), 0);
    }
    assert_eq!(heap, expected_heap, "unexpected heap changes");
    for (index, value) in response.into_iter().enumerate() {
        put(&mut bytes[REQUEST..], index, value);
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_IRON3D_LANDSCAPE_ORACLE").unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp/iron3d-landscape.exe")
            .into_os_string()
    });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy").into_os_string());
    let mut command = Command::new(exe);
    command
        .arg(Path::new(&root).join("iron3d.dll"))
        .arg("--stdio");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn packet(prefix: [u32; 4], resolved: u32, initial: [u32; 6]) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (index, value) in prefix
        .into_iter()
        .chain([resolved])
        .chain(initial)
        .enumerate()
    {
        put(&mut bytes, index, value);
    }
    bytes
}

fn fixed_inputs() -> Vec<Vec<u8>> {
    [
        [0, 2, 1, 0],
        [1, 1, 1, 0x1133_5577],
        [1, 0, 0, 0x8765_4321],
        [0, 0, 0x89ab_cdef, 0x1133_5577],
        [0, 2, 0, 0x5a34_c212],
    ]
    .into_iter()
    .map(|prefix| packet(prefix, RESOLVED, INITIAL))
    .collect()
}

#[test]
fn five_fixed_native_vectors() {
    // Captured from iron3d.dll with the standalone x86 fixture.
    let cases = [
        (0, 2, 0, PROVIDER_A, 0, true),
        (1, 1, 1, 0, INITIAL[2], false),
        (0x8765_4321, 2, 1, PROVIDER_A, 0x8765_4321, true),
        (0x89ab_cdef, 1, 0, 0, INITIAL[2], false),
        (0x5a34_c212, 2, 0, PROVIDER_A, 0x5a34_c212, true),
    ];
    for (index, (mut bytes, &(eax, calls, initial_provider, final_provider, route, has_method))) in
        fixed_inputs().into_iter().zip(&cases).enumerate()
    {
        assert_eq!(run(&mut bytes), 0);
        let response = &bytes[REQUEST..];
        let area = |provider, route| {
            [
                INITIAL[0], RESOLVED, provider, route, INITIAL[3], INITIAL[4], INITIAL[5],
            ]
        };
        let mut expected = [0; 33];
        expected[0] = eax;
        expected[1] = calls;
        expected[2..9].copy_from_slice(&area(final_provider, route));
        expected[9..11].copy_from_slice(&[METHOD_A, METHOD_B]);
        expected[11..15].copy_from_slice(&[QUERY, SCENE, 0x13, AREA + 8]);
        expected[15..22].copy_from_slice(&area(provider(initial_provider), INITIAL[2]));
        if has_method {
            expected[22..26].copy_from_slice(&[
                METHOD_A,
                PROVIDER_A,
                IMAGE + 0x104208,
                IMAGE + 0x104214,
            ]);
            expected[26..33].copy_from_slice(&area(PROVIDER_A, INITIAL[2]));
        }
        let actual: [u32; 33] = std::array::from_fn(|word| get(response, word));
        assert_eq!(actual, expected, "native vector {index}");
    }
}

fn mutation_inputs() -> Vec<Vec<u8>> {
    [
        [1, 3, 0xdead_1234, 0x7654_3210, 1, 0],
        [2, 1, 0x89ab_cdef, 0x7654_3210, 0, 1],
    ]
    .into_iter()
    .map(
        |[initial, write, query_eax, method_eax, swap, method_provider]| {
            let mut bytes = packet([initial, write, query_eax, method_eax], RESOLVED, INITIAL);
            for (index, value) in [
                15,
                0x1111_1111,
                0x2222_2222,
                0x3333_3333,
                0x4444_4444,
                swap,
                31,
                0x5555_5555,
                method_provider,
                0x6666_6666,
                0x7777_7777,
                0x8888_8888,
            ]
            .into_iter()
            .enumerate()
            {
                put(&mut bytes, 11 + index, value);
            }
            bytes
        },
    )
    .collect()
}

#[test]
fn callbacks_mutate_memory_and_virtual_slots_in_order() {
    // Full responses captured from iron3d.dll, with normalized pointers.
    let expected = [
        [
            0x7654_3210,
            2,
            0xaaaa_aaaa,
            0x5555_5555,
            0,
            0x7654_3210,
            0x7777_7777,
            0x4444_4444,
            0x8888_8888,
            METHOD_B,
            METHOD_A,
            QUERY,
            SCENE,
            0x13,
            AREA + 8,
            0xaaaa_aaaa,
            RESOLVED,
            PROVIDER_A,
            INITIAL[2],
            INITIAL[3],
            INITIAL[4],
            INITIAL[5],
            METHOD_A,
            PROVIDER_B,
            IMAGE + 0x104208,
            IMAGE + 0x104214,
            0xaaaa_aaaa,
            0x1111_1111,
            PROVIDER_B,
            0x2222_2222,
            0x3333_3333,
            0x4444_4444,
            INITIAL[5],
        ],
        [
            0x89ab_cdef,
            1,
            0xaaaa_aaaa,
            0x1111_1111,
            0,
            0x2222_2222,
            0x3333_3333,
            0x4444_4444,
            INITIAL[5],
            METHOD_A,
            METHOD_B,
            QUERY,
            SCENE,
            0x13,
            AREA + 8,
            0xaaaa_aaaa,
            RESOLVED,
            PROVIDER_B,
            INITIAL[2],
            INITIAL[3],
            INITIAL[4],
            INITIAL[5],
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
        ],
    ];
    for (index, (mut bytes, expected)) in mutation_inputs().into_iter().zip(expected).enumerate() {
        assert_eq!(run(&mut bytes), 0);
        let actual: [u32; 33] = std::array::from_fn(|word| get(&bytes[REQUEST..], word));
        assert_eq!(actual, expected, "native mutation vector {index}");
    }
}

// AutoDemo, first landscape notification. Only pointer identities are
// normalized. The effect manager registers resource index zero.
fn first_landscape() -> Vec<u8> {
    packet(
        [0, 2, 1, 0],
        RESOLVED,
        [IMAGE + 0xe65b0, 0, u32::MAX, 1, 0, STATE + 0xef08],
    )
}

#[test]
fn first_landscape_registration_preserves_neighbors() {
    let mut bytes = first_landscape();
    run(&mut bytes);
    let output = &bytes[REQUEST..];
    assert_eq!(
        std::array::from_fn(|i| get(output, i)),
        [
            0,
            2,
            IMAGE + 0xe65b0,
            RESOLVED,
            PROVIDER_A,
            0,
            1,
            0,
            STATE + 0xef08,
        ]
    );
}

#[test]
#[ignore = "requires GOG iron3d.dll and the standalone x86 fixture"]
fn fixed_vectors_match_original_full() {
    let mut inputs = fixed_inputs();
    inputs.extend(mutation_inputs());
    inputs.push(first_landscape());
    let results = original(&inputs);
    for (index, (mut bytes, (eax, expected))) in inputs.into_iter().zip(results).enumerate() {
        assert_eq!(run(&mut bytes), eax, "native vector {index} return");
        assert_eq!(bytes, expected, "native vector {index} memory");
    }
}

fn interesting_word() -> impl Strategy<Value = u32> {
    prop_oneof![
        4 => any::<u32>(),
        3 => proptest::sample::select(vec![0, 1, u32::MAX, 0x8000_0000, 0x7fff_ffff]),
    ]
}

#[test]
#[ignore = "requires GOG iron3d.dll and the standalone x86 fixture"]
fn generated_matches_original_full() {
    property::compare(
        "iron3d.dll RVA 0x81ae0",
        property::seed(0x81ae0),
        1024,
        (
            0_u32..3,
            0_u32..4,
            interesting_word(),
            interesting_word(),
            interesting_word(),
            proptest::array::uniform6(interesting_word()),
            0_u32..16,
            proptest::array::uniform4(interesting_word()),
            any::<bool>(),
            0_u32..32,
            proptest::array::uniform4(interesting_word()),
            0_u32..3,
        ),
        |(
            initial,
            write,
            query_eax,
            method_eax,
            resolved,
            area,
            query_mask,
            query_values,
            swap,
            method_mask,
            method_values,
            method_provider,
        )| {
            let mut bytes = packet([initial, write, query_eax, method_eax], resolved, area);
            put(&mut bytes, 11, query_mask);
            for (index, value) in query_values.into_iter().enumerate() {
                put(&mut bytes, 12 + index, value);
            }
            put(&mut bytes, 16, u32::from(swap));
            put(&mut bytes, 17, method_mask);
            put(&mut bytes, 18, method_values[0]);
            put(&mut bytes, 19, method_provider);
            for (index, value) in method_values[1..].iter().copied().enumerate() {
                put(&mut bytes, 20 + index, value);
            }
            bytes
        },
        original,
        run,
    );
}
