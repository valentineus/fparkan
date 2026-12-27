use super::*;
use crate::{control::collision_object::query::query_collision_1f4e0, oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command, sync::OnceLock};

const IMAGE: u32 = 0x1000_0000;
const BANK: u32 = 0x2100_0000;
const BANK_WORDS: usize = 0x68 / 4;
const BANK_COUNT: usize = 5;
const MAX_CALLS: usize = 4;
const REQUEST: usize = 13 * 4;
const EVENT_WORDS: usize = 3 + BANK_WORDS * BANK_COUNT;
const RESPONSE: usize = (8 + MAX_CALLS * EVENT_WORDS + BANK_WORDS * BANK_COUNT) * 4;

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn command() -> Command {
    let exe = std::env::var_os("FPARKAN_CONTROL_COLLISION_CREATION_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-collision-creation.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("AniMesh.dll"));
    command
}

fn globals() -> [u32; 8] {
    static GLOBALS: OnceLock<[u32; 8]> = OnceLock::new();
    *GLOBALS.get_or_init(|| {
        let output = command()
            .arg("--globals")
            .output()
            .expect("run globals probe");
        assert!(
            output.status.success(),
            "globals probe: {:?}",
            output.status
        );
        assert_eq!(output.stdout.len(), 32);
        std::array::from_fn(|i| word(&output.stdout, i * 4))
    })
}

fn packet(mode: u32, kind: u32, fail: u32, scene: u32, seed: u32, globals: [u32; 8]) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, value) in [mode, kind, fail, scene, seed]
        .into_iter()
        .chain(globals)
        .enumerate()
    {
        put(&mut bytes, i * 4, value);
    }
    bytes
}

fn bank_address(n: usize) -> u32 {
    BANK + n as u32 * 0x1000
}

fn snapshot(bytes: &mut [u8], offset: usize, heap: &Heap) {
    for b in 0..BANK_COUNT {
        for (w, value) in heap.blocks[&bank_address(b)].iter().enumerate() {
            put(bytes, offset + (b * BANK_WORDS + w) * 4, *value);
        }
    }
}

fn run(bytes: &mut [u8]) -> u32 {
    let (mode, kind, fail, scene, seed) = (
        word(bytes, 0),
        word(bytes, 4),
        word(bytes, 8),
        word(bytes, 12),
        word(bytes, 16),
    );
    let mut heap = Heap::default();
    for b in 0..BANK_COUNT {
        let words = (0..BANK_WORDS)
            .map(|w| seed.wrapping_add(((b * BANK_WORDS + w) as u32).wrapping_mul(0x9e37_79b9)))
            .collect();
        heap.blocks.insert(bank_address(b), words);
    }
    for (rva, first, count) in [(0x46c18, 0, 5), (0x46d08, 5, 3)] {
        let data: Vec<_> = (first..first + count)
            .flat_map(|i| word(bytes, (5 + i) * 4).to_le_bytes())
            .collect();
        heap.map_module(IMAGE + rva, data.into());
    }
    let mut calls = 0;
    let mut allocate = |heap: &mut Heap, size: u32, site: u32| {
        assert!(calls < MAX_CALLS);
        let result = if fail & (1 << calls) != 0 {
            0
        } else {
            bank_address(calls + 1)
        };
        let offset = REQUEST + (8 + calls * EVENT_WORDS) * 4;
        put(bytes, offset, site);
        put(bytes, offset + 4, size);
        put(bytes, offset + 8, result);
        snapshot(bytes, offset + 12, heap);
        calls += 1;
        result
    };
    let result = if mode == 0 {
        construct_collision_1f290(&mut heap, BANK, scene, kind, IMAGE, &mut allocate)
    } else {
        create_coll_object_32600(&mut heap, scene, kind, IMAGE, &mut allocate)
    };
    let (result, fault) = match result {
        Ok(pointer) => (pointer, None),
        Err(fault) => (0, Some(fault)),
    };
    put(bytes, REQUEST, result);
    if result != 0 {
        let secondary = result.wrapping_add(if mode == 0 { 4 } else { 0 });
        let query = query_collision_1f4e0(secondary, 0x28, |out| {
            put(bytes, REQUEST + 8, out);
            Ok::<_, ()>(())
        })
        .unwrap();
        put(bytes, REQUEST + 4, query);
    }
    if let Some(fault) = fault {
        put(bytes, REQUEST + 12, fault.rva);
        put(bytes, REQUEST + 16, fault.address);
        put(bytes, REQUEST + 20, u32::from(fault.write));
    }
    put(bytes, REQUEST + 24, calls as u32);
    put(bytes, REQUEST + 28, 1);
    snapshot(bytes, REQUEST + (8 + MAX_CALLS * EVENT_WORDS) * 4, &heap);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    oracle::standalone_results(command(), REQUEST, RESPONSE, inputs)
}

#[test]
fn allocation_failure_preserves_prior_writes_and_fault_site() {
    // The second allocation is the holder. A null holder faults only after
    // the child allocation and its initialization, at the original store.
    for (kind, rva, address, calls) in [(4, 0x1f388, 4, 3), (9, 0x1f411, 8, 2)] {
        let mut input = packet(
            0,
            kind,
            if kind == 4 { 2 } else { 1 },
            0x1234,
            0xa5a5_a5a5,
            [0; 8],
        );
        run(&mut input);
        assert_eq!(word(&input, REQUEST), 0);
        assert_eq!(word(&input, REQUEST + 12), rva);
        assert_eq!(word(&input, REQUEST + 16), address);
        assert_eq!(word(&input, REQUEST + 20), 1);
        assert_eq!(word(&input, REQUEST + 24), calls);
    }
}

#[test]
#[ignore = "requires SHA-checked x86 Control.dll oracle"]
fn creation_fixed_matches_original() {
    let globals = globals();
    let inputs: Vec<_> = (0..=1)
        .flat_map(|mode| {
            [0, 1, 2, 3, 4, 5, 8, 9, 10, u32::MAX]
                .into_iter()
                .flat_map(move |kind| {
                    (0..16).map(move |fail| {
                        packet(mode, kind, fail, 0x1234_5678, 0xa5a5_a5a5, globals)
                    })
                })
        })
        .collect();
    for batch in inputs.chunks(64) {
        for (input, (_, expected)) in batch.iter().zip(original(batch)) {
            let mut actual = input.clone();
            run(&mut actual);
            assert_eq!(actual, expected, "input {}", oracle::hex(&input[..REQUEST]));
        }
    }
}

#[test]
#[ignore = "requires SHA-checked x86 Control.dll oracle"]
fn creation_property_matches_original() {
    let globals = globals();
    property::compare(
        "Control.dll +32600 / +1f290 / QI28",
        property::seed(0x32600),
        1024,
        (
            0u32..=1,
            prop_oneof![
                Just(0),
                Just(3),
                Just(4),
                Just(9),
                Just(u32::MAX),
                any::<u32>()
            ],
            0u32..16,
            any::<u32>(),
            any::<u32>(),
        ),
        |(mode, kind, fail, scene, seed)| packet(mode, kind, fail, scene, seed, globals),
        original,
        run,
    );
}
