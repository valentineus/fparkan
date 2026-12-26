use super::*;
use crate::terrain::world::{get_world_166a0, release_world_167d0};
use crate::{oracle, property};
use proptest::prelude::*;
use std::path::{Path, PathBuf};
use std::process::Command;

const NATIVE_AI: u32 = 0x1000_0000;
const TERRAIN: u32 = 0x026e_0000;
const WORLD: u32 = 0x0520_0000;
const STORAGE: u32 = 0x0521_0000;
const REQUEST: usize = 4;
const STATE: usize = 288;
const REPLY: usize = 20 + 5 * STATE;

fn packet(incoming: u32) -> Vec<u8> {
    let mut packet = vec![0; REQUEST + REPLY];
    packet[..4].copy_from_slice(&incoming.to_le_bytes());
    packet
}

fn terrain_world(heap: &mut Heap) -> u32 {
    get_world_166a0(
        heap,
        TERRAIN,
        |heap, size, rva| {
            let block = match (size, rva) {
                (0x94, 0x166b5) => WORLD,
                (0xc8, 0x166f9) => STORAGE,
                _ => panic!("Terrain GetWorld allocation {size:#x} at {rva:#x}"),
            };
            assert!(heap
                .blocks
                .insert(block, vec![0xbaad_f00d; size as usize / 4])
                .is_none());
            block
        },
        |_| 0,
    )
}

fn snapshot(heap: &Heap, out: &mut [u8], index: usize, eax: u32) {
    out[index * 4..index * 4 + 4].copy_from_slice(&eax.to_le_bytes());
    let start = 20 + index * STATE;
    let fields = [
        heap.word(NATIVE_AI + 0x55560, 0),
        heap.word(NATIVE_AI + 0x55380, 0),
        u32::from(heap.byte(NATIVE_AI + 0x555e0, 0)),
    ];
    let players = (0..64).map(|index| heap.word(NATIVE_AI + 0x55398 + index * 4, 0));
    for (dst, value) in out[start..start + 268]
        .chunks_exact_mut(4)
        .zip(fields.into_iter().chain(players))
    {
        dst.copy_from_slice(&value.to_le_bytes());
    }
    for (index, dst) in out[start + 268..start + STATE].iter_mut().enumerate() {
        *dst = heap.byte(NATIVE_AI + 0x55234 + index as u32 * 0x10, 0);
    }
}

fn run(packet: &mut [u8]) -> u32 {
    let (input, out) = packet.split_at_mut(REQUEST);
    let incoming = u32::from_le_bytes(input.try_into().unwrap());
    let mut heap = Heap::default();
    heap.blocks.insert(NATIVE_AI + 0x55234, vec![0; 0x3b0 / 4]);
    heap.blocks.insert(TERRAIN + 0x71a80, vec![0; 2]);

    let eax = init_world_f980(&mut heap, NATIVE_AI, incoming, terrain_world);
    snapshot(&heap, out, 0, eax);
    let eax = init_world_f980(&mut heap, NATIVE_AI, incoming, |_| {
        panic!("AI cache must avoid another GetWorld call")
    });
    snapshot(&heap, out, 1, eax);
    for index in 2..=3 {
        let eax = release_world_fa60(&mut heap, NATIVE_AI);
        snapshot(&heap, out, index, eax);
        assert_eq!(heap.word(TERRAIN + 0x71a80, 0), WORLD);
        assert_eq!(heap.word(TERRAIN + 0x71a84, 0), 1);
        assert!(heap.mapped(WORLD) && heap.mapped(STORAGE));
    }
    let eax = init_world_f980(&mut heap, NATIVE_AI, incoming, terrain_world);
    snapshot(&heap, out, 4, eax);
    assert_eq!(release_world_fa60(&mut heap, NATIVE_AI), 0);
    assert_eq!(
        release_world_167d0(&mut heap, WORLD, TERRAIN, 0, |heap, block, _| {
            assert!(heap.blocks.remove(&block).is_some());
            0
        }),
        0
    );
    assert_eq!(heap.blocks.len(), 2);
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
    command.arg(root.join("AI.dll")).arg("--world-start-stdio");
    oracle::standalone_results(command, REQUEST, REPLY, inputs)
}

#[test]
#[ignore = "requires GOG AI.dll, Terrain.dll and the standalone x86 fixture"]
fn fixed_matches_native_ai_world_cache() {
    let inputs = [0, 1, 0xff, 0x100, 0x1234_5678, 0x8000_0000, u32::MAX]
        .into_iter()
        .map(packet)
        .collect::<Vec<_>>();
    let results = original(&inputs);
    for (case, (mut input, (eax, expected))) in inputs.into_iter().zip(results).enumerate() {
        assert_eq!(run(&mut input), eax, "case {case} program status");
        assert_eq!(input, expected, "case {case} EAX and global words");
    }
}

#[test]
#[ignore = "requires GOG AI.dll, Terrain.dll and the standalone x86 fixture"]
fn generated_matches_native_ai_world_cache() {
    property::compare(
        "AI.dll 0xf980/0xfa60",
        property::seed(0xf980),
        1024,
        any::<u32>(),
        packet,
        original,
        run,
    );
}
