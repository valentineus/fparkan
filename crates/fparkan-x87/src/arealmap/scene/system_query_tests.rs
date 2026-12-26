use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::path::{Path, PathBuf};
use std::process::Command;

const REQUEST: usize = 708;
const REPLY: usize = 708;
const OWNER: u32 = 0x20000;
const OUTPUT: u32 = 0x30000;
const OWNER_WORDS_WITH_GUARDS: usize = 0x2ac / 4 + 2;
const SECONDARY_TABLE: u32 = 0x1003_97f8;

fn word(bytes: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(bytes[index * 4..index * 4 + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], index: usize, value: u32) {
    bytes[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
}

fn packet(id: u32, mut words: Vec<u32>) -> Vec<u8> {
    assert_eq!(words.len(), 3 + OWNER_WORDS_WITH_GUARDS);
    words[3 + 1 + 2] = SECONDARY_TABLE;
    let mut bytes = vec![0; REQUEST + REPLY];
    put(&mut bytes, 0, id);
    for (index, value) in words.into_iter().enumerate() {
        put(&mut bytes, index + 1, value);
    }
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + REPLY);
    let mut heap = Heap::default();
    heap.blocks
        .insert(OWNER - 4, (4..177).map(|i| word(bytes, i)).collect());
    heap.blocks
        .insert(OUTPUT, (1..4).map(|i| word(bytes, i)).collect());
    assert_eq!(heap.word(OWNER + 8, 0), SECONDARY_TABLE);
    let eax = query_system_20c60(&mut heap, OWNER + 8, word(bytes, 0), OUTPUT + 4);
    let reply = &mut bytes[REQUEST..];
    put(reply, 0, eax);
    for index in 0..3 {
        put(reply, index + 1, heap.word(OUTPUT + index as u32 * 4, 0));
    }
    for index in 0..OWNER_WORDS_WITH_GUARDS {
        put(reply, index + 4, heap.word(OWNER - 4 + index as u32 * 4, 0));
    }
    assert_eq!(heap.blocks.len(), 2);
    assert!(heap.views.is_empty() && heap.modules.is_empty());
    0
}

fn fixed_inputs() -> Vec<Vec<u8>> {
    [0, 0x302, 0x305, 1, 0x301, 0x303, 0x304, 0x306, 0x777]
        .into_iter()
        .map(|id| {
            packet(
                id,
                (0..3 + OWNER_WORDS_WITH_GUARDS)
                    .map(|i| 0xabcd_0000 + i as u32 * 0x101)
                    .collect(),
            )
        })
        .collect()
}

#[test]
fn valid_secondary_and_guarded_output() {
    for mut bytes in fixed_inputs() {
        let id = word(&bytes, 0);
        let input = bytes[..REQUEST].to_vec();
        run(&mut bytes);
        assert_eq!(&bytes[..REQUEST], &input);
        let reply = &bytes[REQUEST..];
        let (eax, out) = match id {
            0 | 0x302 => (1, OWNER),
            0x305 => (1, OWNER + 4),
            _ => (0, 0),
        };
        assert_eq!(word(reply, 0), eax);
        assert_eq!(word(reply, 1), word(&input, 1));
        assert_eq!(word(reply, 2), out);
        assert_eq!(word(reply, 3), word(&input, 3));
        assert_eq!(&reply[16..], &input[16..]);
    }
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_AREALMAP_SYSTEM_QUERY_ORACLE").unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/layer1/render-vtable/s7m34-registration/arealmap-system-query.exe")
            .into_os_string()
    });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy").into_os_string());
    let mut command = Command::new(exe);
    command
        .arg(Path::new(&root).join("ArealMap.dll"))
        .arg("--stdio");
    oracle::standalone_results(command, REQUEST, REPLY, inputs)
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the standalone x86 fixture"]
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
#[ignore = "requires GOG ArealMap.dll and the standalone x86 fixture"]
fn generated_vectors_match_original_full() {
    let id = prop_oneof![
        Just(0),
        Just(0x302),
        Just(0x305),
        Just(0x301),
        Just(0x303),
        Just(0x304),
        Just(0x306),
        1_u32..0x1000,
    ];
    property::compare(
        "ArealMap.dll RVA 0x20c60",
        property::seed(0x20c60),
        1024,
        (
            id,
            prop::collection::vec(any::<u32>(), 3 + OWNER_WORDS_WITH_GUARDS),
        ),
        |(id, words)| packet(id, words),
        original,
        run,
    );
}
