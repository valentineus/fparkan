use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::path::{Path, PathBuf};
use std::process::Command;

const NATIVE_IMAGE: u32 = 0x1000_0000;
const NATIVE_OWNER: u32 = 0x0510_0000;
const WORDS: usize = 0x8b0 / 4 + 4;
const REQUEST: usize = 4 * WORDS;
const REPLY: usize = 12 + 3 * REQUEST;

fn packet(words: Vec<u32>) -> Vec<u8> {
    assert_eq!(words.len(), WORDS);
    let mut result: Vec<_> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    result.resize(REQUEST + REPLY, 0);
    result
}

fn run(packet: &mut [u8]) -> u32 {
    let (input, out) = packet.split_at_mut(REQUEST);
    let words: Vec<_> = input
        .chunks_exact(4)
        .map(|word| u32::from_le_bytes(word.try_into().unwrap()))
        .collect();
    let mut heap = Heap::default();
    heap.blocks.insert(NATIVE_OWNER - 8, words);
    let stages: [(u32, fn(&mut Heap, u32, u32) -> u32); 3] = [
        (0, construct_02800),
        (8, construct_11920),
        (0x7c, construct_057f0),
    ];
    for (stage, (offset, constructor)) in stages.into_iter().enumerate() {
        let eax = constructor(&mut heap, NATIVE_OWNER + offset, NATIVE_IMAGE);
        out[stage * 4..stage * 4 + 4].copy_from_slice(&eax.to_le_bytes());
        let start = 12 + stage * REQUEST;
        for (dst, value) in out[start..start + REQUEST]
            .chunks_exact_mut(4)
            .zip(&heap.blocks[&(NATIVE_OWNER - 8)])
        {
            dst.copy_from_slice(&value.to_le_bytes());
        }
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
    command.arg(root.join("AI.dll")).arg("--ctor-stdio");
    oracle::standalone_results(command, REQUEST, REPLY, inputs)
}

#[test]
#[ignore = "requires the original GOG AI.dll and the standalone x86 fixture"]
fn fixed_matches_original_super_ai_constructors() {
    let inputs = [0x0000_0000, 0xbaad_f00d, 0xffff_ffff]
        .into_iter()
        .flat_map(|word: u32| {
            [
                packet(vec![word; WORDS]),
                packet((0..WORDS as u32).map(|i| word.wrapping_add(i)).collect()),
            ]
        })
        .collect::<Vec<_>>();
    let results = original(&inputs);
    for (i, (mut input, (eax, expected))) in inputs.into_iter().zip(results).enumerate() {
        assert_eq!(run(&mut input), eax, "case {i} program return");
        assert_eq!(input, expected, "case {i} EAX and complete guarded owner");
    }
}

#[test]
#[ignore = "requires the original GOG AI.dll and the standalone x86 fixture"]
fn generated_matches_original_super_ai_constructors() {
    property::compare(
        "AI.dll 0x02800/0x11920/0x057f0",
        property::seed(0x57f0),
        1024,
        prop::collection::vec(any::<u32>(), WORDS),
        packet,
        original,
        run,
    );
}
