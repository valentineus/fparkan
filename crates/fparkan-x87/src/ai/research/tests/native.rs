use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::path::{Path, PathBuf};
use std::process::Command;

const IMAGE: u32 = 0x1000_0000;
const OWNER: u32 = 0x0510_0000;
const PARENT: u32 = 0x0511_0000;
const REFRESH_ROWS: u32 = 0x0512_0000;
const CANDIDATES: u32 = 0x0513_0000;
const TRF: u32 = 0x0514_0000;
const OWNER_WORDS: usize = 15;
const REQUEST: usize = 76;
const REPLY: usize = 264;

fn packet(flags: u8, candidates: bool, eax: u32, parent: bool, words: Vec<u32>) -> Vec<u8> {
    assert_eq!(words.len(), OWNER_WORDS);
    let mut packet: Vec<_> = [
        u32::from(flags),
        u32::from(candidates),
        eax,
        u32::from(parent),
    ]
    .into_iter()
    .chain(words)
    .flat_map(u32::to_le_bytes)
    .collect();
    packet.resize(REQUEST + REPLY, 0);
    packet
}

fn snapshot(heap: &Heap, out: &mut [u8], index: usize) {
    let offset = (6 + index * OWNER_WORDS) * 4;
    let words = heap.blocks.get(&(OWNER - 8)).unwrap();
    for (dst, value) in out[offset..offset + OWNER_WORDS * 4]
        .chunks_exact_mut(4)
        .zip(words)
    {
        dst.copy_from_slice(&value.to_le_bytes());
    }
}

fn delete(heap: &mut Heap, address: u32, _rva: u32) -> u32 {
    assert!(heap.blocks.remove(&address).is_some());
    1
}

fn run(packet: &mut [u8]) -> u32 {
    let (input, out) = packet.split_at_mut(REQUEST);
    let words: Vec<_> = input
        .chunks_exact(4)
        .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
        .collect();
    let [flags, candidates, incoming, has_parent] = words[..4].try_into().unwrap();
    let mut heap = Heap::default();
    heap.blocks.insert(OWNER - 8, words[4..].to_vec());
    let constructed = construct_research_10480(&mut heap, OWNER, IMAGE);
    snapshot(&heap, out, 0);
    let parent = if has_parent != 0 { PARENT } else { 0 };
    let parent_set = set_research_parent_10e30(&mut heap, OWNER, parent);
    snapshot(&heap, out, 1);

    let refresh_rows = if flags != 0 {
        heap.blocks.insert(REFRESH_ROWS, vec![0; 0x1800 / 4]);
        REFRESH_ROWS
    } else {
        0
    };
    let candidate_rows = if candidates != 0 {
        heap.blocks.insert(CANDIDATES, vec![0; 0x2000 / 4]);
        CANDIDATES
    } else {
        0
    };
    heap.set_word(OWNER + 8, refresh_rows, 0);
    heap.set_word(OWNER + 0x1c, candidate_rows, 0);
    heap.set_word(OWNER + 0x20, TRF, 0);
    heap.set_byte(OWNER + 0x24, flags as u8, 0);
    let trf = get_research_01f90(&heap, OWNER - 0x40c);
    let destroyed = destroy_research_104b0(&mut heap, OWNER, IMAGE, incoming, delete);
    snapshot(&heap, out, 2);
    let cleared_trf = get_research_01f90(&heap, OWNER - 0x40c);

    if refresh_rows != 0 {
        heap.blocks.insert(REFRESH_ROWS, vec![0; 0x1800 / 4]);
    }
    heap.set_word(OWNER + 8, refresh_rows, 0);
    let rows_released = release_research_buffer_10c10(&mut heap, OWNER, incoming, delete);
    snapshot(&heap, out, 3);
    assert_eq!(heap.blocks.len(), 1);
    for (dst, eax) in out[..24].chunks_exact_mut(4).zip([
        constructed,
        parent_set,
        destroyed,
        rows_released,
        trf,
        cleared_trf,
    ]) {
        dst.copy_from_slice(&eax.to_le_bytes());
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_AI_RESEARCH_OWNER_ORACLE").unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(
                "../../target/oracle/layer1/render-vtable/s7m34-registration/ai-research-owner.exe",
            )
            .into_os_string()
    });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut command = Command::new(exe);
    command.arg(root.join("AI.dll")).arg("--stdio");
    oracle::standalone_results(command, REQUEST, REPLY, inputs)
}

#[test]
#[ignore = "requires the original GOG AI.dll and the standalone x86 fixture"]
fn fixed_matches_original_ai_research_owner() {
    let mut inputs = Vec::new();
    for flags in [0, 1, 0x80, 0xff] {
        for candidates in [false, true] {
            for parent in [false, true] {
                let words = (0..OWNER_WORDS as u32)
                    .map(|i| 0x1234_5600 + i * 0x0101_0101)
                    .collect();
                inputs.push(packet(flags, candidates, 0xa1b2_c3d4, parent, words));
            }
        }
    }
    for (i, (mut input, (eax, expected))) in
        inputs.iter().cloned().zip(original(&inputs)).enumerate()
    {
        assert_eq!(run(&mut input), eax, "case {i} program return");
        assert_eq!(input, expected, "case {i} register and guard bytes");
    }
}

#[test]
#[ignore = "requires the original GOG AI.dll and the standalone x86 fixture"]
fn generated_matches_original_ai_research_owner() {
    property::compare(
        "AI.dll 0x10480/0x10e30/0x104b0/0x10c10/0x1f90",
        property::seed(0x10480),
        1024,
        (
            prop_oneof![3 => Just(0u8), 2 => Just(1u8), 1 => Just(0xffu8), 2 => any::<u8>()],
            any::<bool>(),
            any::<u32>(),
            any::<bool>(),
            prop::collection::vec(any::<u32>(), OWNER_WORDS),
        ),
        |(flags, candidates, eax, parent, words)| packet(flags, candidates, eax, parent, words),
        original,
        run,
    );
}
