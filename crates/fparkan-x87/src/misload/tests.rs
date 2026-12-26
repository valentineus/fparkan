use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::path::{Path, PathBuf};
use std::process::Command;

const REQUEST: usize = 532;
const REPLY: usize = 1980;
const SCENE: u32 = 0x20000;
const TRF: u32 = 0x30000;
const OUTPUT: u32 = 0x40000;
const IMAGE: u32 = 0x1000_0000;
const SCENE_WORDS: usize = 0x138 / 4 + 4;
const TRF_WORDS: usize = 0x80 / 4 + 4;
const STATE_WORDS: usize = SCENE_WORDS + TRF_WORDS;
const STATE_START: usize = 3;
const OUTPUT_START: usize = STATE_START + STATE_WORDS;
const REPLY_STATES: usize = 11;
const REPLY_OUTPUTS: usize = REPLY_STATES + 4 * STATE_WORDS;

fn word(bytes: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(bytes[index * 4..index * 4 + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], index: usize, value: u32) {
    bytes[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
}

fn packet(index: u32, id: u32, unknown: u32, mut words: Vec<u32>) -> Vec<u8> {
    assert!(index < 2 && (id == 0x1b00_0001 || id == 0x1b00_0002));
    assert!(!matches!(unknown, 0 | 6 | 0x502));
    assert_eq!(words.len(), STATE_WORDS + 12);
    words[2] = IMAGE + 0xe130;
    let mut bytes = vec![0; REQUEST + REPLY];
    for (i, value) in [index, id, unknown].into_iter().chain(words).enumerate() {
        put(&mut bytes, i, value);
    }
    bytes
}

fn snapshot(heap: &Heap, bytes: &mut [u8], start: usize) {
    for i in 0..SCENE_WORDS {
        put(bytes, start + i, heap.word(SCENE - 8 + i as u32 * 4, 0));
    }
    for i in 0..TRF_WORDS {
        put(
            bytes,
            start + SCENE_WORDS + i,
            heap.word(TRF - 8 + i as u32 * 4, 0),
        );
    }
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + REPLY);
    let index = word(bytes, 0);
    let id = word(bytes, 1);
    let unknown = word(bytes, 2);
    let mut heap = Heap::default();
    for (base, start, len) in [
        (SCENE - 8, STATE_START, SCENE_WORDS),
        (TRF - 8, STATE_START + SCENE_WORDS, TRF_WORDS),
    ] {
        heap.blocks
            .insert(base, (start..start + len).map(|i| word(bytes, i)).collect());
    }
    for i in 0..4 {
        let start = OUTPUT_START + i * 3;
        heap.blocks.insert(
            OUTPUT + i as u32 * 0x100,
            (start..start + 3).map(|j| word(bytes, j)).collect(),
        );
    }

    let reply = &mut bytes[REQUEST..];
    let eax = construct_trf_028d0(&mut heap, TRF, SCENE, IMAGE);
    put(reply, 0, eax);
    snapshot(&heap, reply, REPLY_STATES);
    // LoadResearch publishes the constructed owner in the scene.
    heap.set_word(SCENE + 0x130, TRF, 0);
    put(reply, 1, get_trf_index_01430(&heap, TRF));
    let eax = set_trf_index_02a30(&mut heap, TRF, index);
    put(reply, 2, eax);
    put(reply, 3, get_trf_index_01430(&heap, TRF));
    snapshot(&heap, reply, REPLY_STATES + STATE_WORDS);
    put(reply, 4, get_scene_id_027e0(&heap, SCENE));
    let eax = set_scene_id_027f0(&mut heap, SCENE, id);
    put(reply, 5, eax);
    put(reply, 6, get_scene_id_027e0(&heap, SCENE));
    snapshot(&heap, reply, REPLY_STATES + 2 * STATE_WORDS);
    for (i, query) in [0, 6, 0x502, unknown].into_iter().enumerate() {
        let eax = query_scene_027a0(&mut heap, SCENE, query, OUTPUT + i as u32 * 0x100 + 4);
        put(reply, 7 + i, eax);
    }
    snapshot(&heap, reply, REPLY_STATES + 3 * STATE_WORDS);
    for i in 0..4 {
        for j in 0..3 {
            put(
                reply,
                REPLY_OUTPUTS + i * 3 + j,
                heap.word(OUTPUT + i as u32 * 0x100 + j as u32 * 4, 0),
            );
        }
    }
    assert_eq!(heap.blocks.len(), 6);
    assert!(heap.views.is_empty() && heap.modules.is_empty());
    0
}

fn fixed_inputs() -> Vec<Vec<u8>> {
    let mut inputs = Vec::new();
    for index in 0..2 {
        for id in [0x1b00_0001, 0x1b00_0002] {
            for unknown in [1, 0x503] {
                let words = (0..STATE_WORDS + 12)
                    .map(|i| 0xabcd_0000 + i as u32 * 0x101)
                    .collect();
                inputs.push(packet(index, id, unknown, words));
            }
        }
    }
    inputs
}

#[test]
fn constructed_owner_and_published_slots_preserve_guards() {
    for mut bytes in fixed_inputs() {
        let index = word(&bytes, 0);
        let id = word(&bytes, 1);
        let initial: Vec<_> = (STATE_START..OUTPUT_START)
            .map(|i| word(&bytes, i))
            .collect();
        let initial_id = initial[2 + 0x134 / 4];
        let mut expected = initial.clone();
        let trf = SCENE_WORDS + 2;
        expected[trf] = IMAGE + 0xe18c;
        expected[trf + 1] = SCENE;
        expected[trf + 2] = u32::MAX;
        expected[trf + 3..=trf + 0x6c / 4].fill(0);
        expected[trf + 0x7c / 4] &= 0xffff_ff00;
        run(&mut bytes);
        let reply = &bytes[REQUEST..];
        let eax = [TRF, u32::MAX, TRF, index, initial_id, SCENE, id, 1, 1, 1, 0];
        for (i, value) in eax.into_iter().enumerate() {
            assert_eq!(word(reply, i), value, "EAX {i}");
        }
        for stage in 0..4 {
            if stage == 1 {
                expected[2 + 0x130 / 4] = TRF;
                expected[trf + 2] = index;
            } else if stage == 2 {
                expected[2 + 0x134 / 4] = id;
            }
            for (i, &value) in expected.iter().enumerate() {
                assert_eq!(
                    word(reply, REPLY_STATES + stage * STATE_WORDS + i),
                    value,
                    "stage {stage}, word {i}"
                );
            }
        }
        for i in 0..4 {
            let start = REPLY_OUTPUTS + i * 3;
            let input = OUTPUT_START + i * 3;
            assert_eq!(word(reply, start), word(&bytes, input));
            assert_eq!(word(reply, start + 2), word(&bytes, input + 2));
            assert_eq!(
                word(reply, start + 1),
                [SCENE, SCENE, TRF, word(&bytes, input + 1)][i]
            );
        }
    }
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_MISLOAD_RESEARCH_OWNER_ORACLE").unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/layer1/render-vtable/s7m34-registration/misload-research-owner.exe")
            .into_os_string()
    });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy").into_os_string());
    let mut command = Command::new(exe);
    command
        .arg(Path::new(&root).join("MisLoad.dll"))
        .arg("--stdio");
    oracle::standalone_results(command, REQUEST, REPLY, inputs)
}

#[test]
#[ignore = "requires GOG MisLoad.dll and the standalone x86 fixture"]
fn fixed_vectors_match_original_full() {
    let inputs = fixed_inputs();
    for (i, (mut input, (eax, expected))) in
        inputs.iter().cloned().zip(original(&inputs)).enumerate()
    {
        assert_eq!(run(&mut input), eax, "case {i} return");
        assert_eq!(input, expected, "case {i} memory");
    }
}

#[test]
#[ignore = "requires GOG MisLoad.dll and the standalone x86 fixture"]
fn generated_vectors_match_original_full() {
    let unknown = prop_oneof![
        Just(1),
        Just(5),
        Just(0x501),
        Just(0x503),
        0x504_u32..0x10000
    ];
    property::compare(
        "MisLoad.dll RVA 0x28d0/0x27a0/0x27e0/0x27f0/0x2a30/0x1430",
        property::seed(0x28d0),
        1024,
        (
            0_u32..2,
            1_u32..=2,
            unknown,
            prop::collection::vec(any::<u32>(), STATE_WORDS + 12),
        ),
        |(index, id, unknown, words)| packet(index, 0x1b00_0000 + id, unknown, words),
        original,
        run,
    );
}

mod scene {
    use super::*;
    use crate::X87Stack;

    const REQUEST: usize = 508;
    const REPLY: usize = 896;
    const SCENE: u32 = 0x20000;
    const ALLOCATION: u32 = 0x40000;
    const OWNER: u32 = 0x50000;
    const IMAGE: u32 = 0x1000_0000;
    const SCENE_START: usize = 25;
    const SCENE_WORDS: usize = 0x138 / 4 + 4;
    const OWNER_START: usize = SCENE_START + SCENE_WORDS;
    const OWNER_WORDS: usize = 0x40 / 4 + 4;
    const NEW_SCENE: usize = 28;
    const FINAL_SCENE: usize = NEW_SCENE + SCENE_WORDS;
    const FINAL_OWNER: usize = FINAL_SCENE + SCENE_WORDS;
    const FINAL_ALLOCATION: usize = FINAL_OWNER + OWNER_WORDS;

    fn stack(seed: u32, top: u16, depth: u16) -> X87Stack {
        assert!(top < 8 && depth < 8);
        let mut result = X87Stack {
            status: (top << 11) | (seed as u16 & 0x473f),
            tags: 0xffff,
            st: [[0; 10]; 8],
        };
        for i in 0..depth {
            result.tags &= !(3 << (((top + i) & 7) * 2));
        }
        for (i, reg) in result.st.iter_mut().enumerate() {
            let mantissa =
                0x8000_0000_0000_0000u64 | u64::from(seed.wrapping_add(i as u32 * 0x10101));
            reg[..8].copy_from_slice(&mantissa.to_le_bytes());
            reg[8..].copy_from_slice(&(0x3fff_u16 + i as u16).to_le_bytes());
        }
        result
    }

    fn packet(has_owner: bool, word2: u32, state: X87Stack, words: Vec<u32>) -> Vec<u8> {
        assert_eq!(words.len(), SCENE_WORDS + OWNER_WORDS);
        let mut bytes = vec![0; REQUEST + REPLY];
        for (i, value) in [
            u32::from(has_owner),
            word2,
            0x007f,
            u32::from(state.status),
            u32::from(state.tags),
        ]
        .into_iter()
        .enumerate()
        {
            put(&mut bytes, i, value);
        }
        for (i, reg) in state.st.iter().enumerate() {
            bytes[20 + i * 10..30 + i * 10].copy_from_slice(reg);
        }
        for (i, value) in words.into_iter().enumerate() {
            put(&mut bytes, SCENE_START + i, value);
        }
        bytes
    }

    fn copy_block(heap: &Heap, reply: &mut [u8], start: usize, address: u32, words: usize) {
        reply[start * 4..(start + words) * 4]
            .copy_from_slice(heap.bytes(address, 0)[..words * 4].as_ref());
    }

    fn run(bytes: &mut [u8]) -> u32 {
        assert_eq!(bytes.len(), REQUEST + REPLY);
        let has_owner = word(bytes, 0);
        assert!(has_owner < 2);
        assert_eq!(word(bytes, 2), 0x007f);
        let word2 = word(bytes, 1);
        let mut state = X87Stack {
            status: word(bytes, 3) as u16,
            tags: word(bytes, 4) as u16,
            st: std::array::from_fn(|i| bytes[20 + i * 10..30 + i * 10].try_into().unwrap()),
        };
        let mut heap = Heap::default();
        for (base, start, count) in [
            (SCENE - 8, SCENE_START, SCENE_WORDS),
            (OWNER - 8, OWNER_START, OWNER_WORDS),
        ] {
            heap.blocks.insert(
                base,
                (start..start + count).map(|i| word(bytes, i)).collect(),
            );
        }
        let reply = &mut bytes[REQUEST..];
        let eax = construct_scene_04be0(
            &mut heap,
            &mut state,
            SCENE,
            if has_owner != 0 { OWNER } else { 0 },
            word2,
            IMAGE,
            |heap, size, site| {
                assert_eq!(size, 0x28);
                assert_eq!(site, 0x4bec);
                assert_eq!(heap.word(SCENE, 0), IMAGE + 0xe364);
                put(reply, 1, 1);
                put(reply, 2, site);
                put(reply, 3, size);
                put(reply, 4, 0x30);
                copy_block(heap, reply, NEW_SCENE, SCENE - 8, SCENE_WORDS);
                assert!(heap
                    .blocks
                    .insert(ALLOCATION, vec![0xa5a5_a5a5; 12])
                    .is_none());
                ALLOCATION
            },
        );
        put(reply, 0, eax);
        put(reply, 5, 0x007f);
        put(reply, 6, u32::from(state.status));
        put(reply, 7, u32::from(state.tags));
        for (i, reg) in state.st.iter().enumerate() {
            reply[32 + i * 10..42 + i * 10].copy_from_slice(reg);
        }
        copy_block(&heap, reply, FINAL_SCENE, SCENE - 8, SCENE_WORDS);
        copy_block(&heap, reply, FINAL_OWNER, OWNER - 8, OWNER_WORDS);
        copy_block(&heap, reply, FINAL_ALLOCATION, ALLOCATION, 12);
        assert_eq!(heap.blocks.len(), 3);
        assert!(heap.views.is_empty() && heap.modules.is_empty());
        0
    }

    fn fixed_inputs() -> Vec<Vec<u8>> {
        let mut inputs = Vec::new();
        for has_owner in [false, true] {
            for (top, depth) in [(0, 0), (3, 1), (6, 4), (7, 7)] {
                let seed = 0x4be0 + u32::from(top) * 17 + u32::from(depth);
                let words = (0..SCENE_WORDS + OWNER_WORDS)
                    .map(|i| 0xabcd_0000 + i as u32 * 0x101)
                    .collect();
                inputs.push(packet(has_owner, seed, stack(seed, top, depth), words));
            }
        }
        inputs
    }

    #[test]
    fn scene_constructor_preserves_guards_and_initializes_matrices() {
        for mut input in fixed_inputs() {
            let owner = if word(&input, 0) != 0 { OWNER } else { 0 };
            let initial: Vec<_> = (0..SCENE_WORDS + OWNER_WORDS)
                .map(|i| word(&input, SCENE_START + i))
                .collect();
            let mut expected = initial.clone();
            expected[2] = IMAGE + 0xe364;
            run(&mut input);
            let reply = &input[REQUEST..];
            assert_eq!(
                (0..6).map(|i| word(reply, i)).collect::<Vec<_>>(),
                [SCENE, 1, 0x4bec, 0x28, 0x30, 0x007f]
            );
            for (i, &value) in expected[..SCENE_WORDS].iter().enumerate() {
                assert_eq!(word(reply, NEW_SCENE + i), value, "at new word {i}");
            }
            expected[2] = IMAGE + 0xe308;
            for (offset, value) in [
                (4, owner),
                (8, 0),
                (0xc, u32::MAX),
                (0x10, ALLOCATION),
                (0x14, 0),
                (0x18, 10),
                (0x11c, 0),
                (0x128, 0),
            ] {
                expected[2 + offset / 4] = value;
            }
            for matrix in [0x1c, 0x5c, 0x9c, 0xdc] {
                for row in 0..4 {
                    for col in 0..4 {
                        expected[2 + matrix / 4 + row * 4 + col] =
                            if row == col { 0x3f80_0000 } else { 0 };
                    }
                }
            }
            for (i, &value) in expected[..SCENE_WORDS].iter().enumerate() {
                assert_eq!(word(reply, FINAL_SCENE + i), value, "scene word {i}");
            }
            for (i, &value) in initial[SCENE_WORDS..].iter().enumerate() {
                assert_eq!(word(reply, FINAL_OWNER + i), value, "owner word {i}");
            }
            for i in 0..12 {
                assert_eq!(word(reply, FINAL_ALLOCATION + i), 0xa5a5_a5a5);
            }
        }
    }

    fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
        let exe = std::env::var_os("FPARKAN_MISLOAD_RESEARCH_OWNER_ORACLE").unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/layer1/render-vtable/s7m34-registration/misload-research-owner.exe")
                .into_os_string()
        });
        let root = std::env::var_os("FPARKAN_GOG_ROOT").unwrap_or_else(|| {
            PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy").into_os_string()
        });
        let mut command = Command::new(exe);
        command
            .arg(Path::new(&root).join("MisLoad.dll"))
            .arg("--scene-stdio");
        oracle::standalone_results(command, REQUEST, REPLY, inputs)
    }

    #[test]
    #[ignore = "requires GOG MisLoad.dll and the standalone x86 fixture"]
    fn fixed_vectors_match_original_full() {
        let inputs = fixed_inputs();
        for (i, (mut input, (eax, expected))) in
            inputs.iter().cloned().zip(original(&inputs)).enumerate()
        {
            assert_eq!(run(&mut input), eax, "case {i} return");
            assert_eq!(input, expected, "case {i} memory");
        }
    }

    #[test]
    #[ignore = "requires GOG MisLoad.dll and the standalone x86 fixture"]
    fn generated_vectors_match_original_full() {
        property::compare(
            "MisLoad.dll RVA 0x4be0",
            property::seed(0x4be0),
            1024,
            (
                any::<bool>(),
                any::<u32>(),
                any::<u32>(),
                0_u16..8,
                0_u16..8,
                prop::collection::vec(any::<u32>(), SCENE_WORDS + OWNER_WORDS),
            ),
            |(has_owner, word2, seed, top, depth, words)| {
                packet(has_owner, word2, stack(seed, top, depth), words)
            },
            original,
            run,
        );
    }
}
