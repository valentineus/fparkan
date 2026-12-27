use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::path::{Path, PathBuf};
use std::process::Command;

const IMAGE: u32 = 0x1000_0000;
const MANAGER: u32 = 0x30000;
const SLOTS: u32 = 0x40000;
const ALTERNATE: u32 = 0x41000;
const CHILD: u32 = 0x50000;
const ALLOCATION: u32 = 0x60000;
const TABLE: u32 = 0x70000;
const ALTERNATE_TABLE: u32 = 0x71000;
const CHILD_METHOD: u32 = 0x73000;
const CUSTOM_METHOD: u32 = 0x74000;
const REQUEST: usize = 8 * 4;
const RESPONSE: usize = (2 + 46 + 9 * (3 + 46)) * 4;

fn child(id: u32) -> u32 {
    if id == 0 {
        0
    } else {
        CHILD + (id - 1) * 0x1000
    }
}

fn word(bytes: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(bytes[index * 4..index * 4 + 4].try_into().unwrap())
}

fn packet(input: [u32; 8]) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (index, value) in input.into_iter().enumerate() {
        bytes[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
    }
    bytes
}

fn snapshot(heap: &Heap) -> [u32; 46] {
    std::array::from_fn(|i| heap.word(MANAGER + i as u32 * 4, 0))
}

struct Host {
    mutation: u32,
    child_calls: u32,
    events: Vec<[u32; 49]>,
}

impl Host {
    fn event(&mut self, heap: &Heap, kind: u32, address: u32, argument: u32) {
        let mut event = [0; 49];
        event[..3].copy_from_slice(&[kind, address, argument]);
        event[3..].copy_from_slice(&snapshot(heap));
        self.events.push(event);
    }
}

impl LifetimeHost for Host {
    fn delete_manager(
        &mut self,
        heap: &mut Heap,
        manager: u32,
        method: u32,
        flags: u32,
        image: u32,
        site: u32,
    ) -> Result<u32, TransformError> {
        assert_eq!((flags, image, site), (1, IMAGE, 0x3d28));
        if method == CUSTOM_METHOD {
            self.event(heap, 3, manager, flags);
            Ok(manager)
        } else if method == IMAGE + 0x3bd0 {
            delete_3bd0(heap, manager, flags, image, self)
        } else {
            Err(TransformError::Call {
                rva: site,
                address: method,
            })
        }
    }

    fn delete_instance(
        &mut self,
        heap: &mut Heap,
        instance: u32,
        method: u32,
        flags: u32,
        site: u32,
    ) -> Result<u32, TransformError> {
        assert_eq!((method, flags, site), (CHILD_METHOD, 1, 0x3c18));
        self.event(heap, 1, instance, flags);
        self.child_calls += 1;
        if self.child_calls == 1 {
            match self.mutation {
                1 => heap.set_word(MANAGER + 0x4c, 0, site),
                2 => heap.set_word(MANAGER + 0x4c, 3, site),
                3 => heap.set_word(MANAGER + 0x48, ALTERNATE, site),
                _ => {}
            }
        }
        Ok(0)
    }

    fn free(&mut self, heap: &mut Heap, address: u32, site: u32) -> Result<(), TransformError> {
        self.event(heap, 2, address, 0);
        if self.mutation == 4 && address == ALLOCATION + 0x3000 {
            heap.set_word(MANAGER + 0x78, 0, site);
        }
        Ok(())
    }
}

fn run(bytes: &mut [u8]) -> u32 {
    assert_eq!(bytes.len(), REQUEST + RESPONSE);
    let input: [u32; 8] = std::array::from_fn(|i| word(bytes, i));
    let [op, flags, count, a, b, c, mask, mutation] = input;
    assert!(op <= 3 && count <= 3 && mask <= 31 && mutation <= 6);
    assert!(count == 0 || mask & 1 != 0);
    let mut heap = Heap::default();
    let mut manager = std::array::from_fn::<_, 46, _>(|i| 0xabcd_0000 + i as u32 * 0x101);
    manager[0] = IMAGE + 0x1e478;
    if op == 2 && mutation == 6 {
        manager[0] = ALTERNATE_TABLE;
    }
    manager[1] = IMAGE + 0x1e470;
    manager[0x48 / 4] = if mask & 1 != 0 { SLOTS } else { 0 };
    manager[0x4c / 4] = count;
    for i in 0..4 {
        manager[(0x58 + i * 0x10) / 4] = if mask & (2 << i) != 0 {
            ALLOCATION + i as u32 * 0x1000
        } else {
            0
        };
    }
    heap.blocks.insert(MANAGER, manager.to_vec());
    heap.blocks
        .insert(SLOTS, vec![child(a), child(b), child(c)]);
    heap.blocks
        .insert(ALTERNATE, vec![child(3), child(2), child(1)]);
    heap.blocks.insert(TABLE, vec![CHILD_METHOD]);
    if op == 2 && mutation != 5 && mutation != 6 {
        heap.blocks.insert(IMAGE + 0x1e4c8, vec![IMAGE + 0x3bd0]);
    }
    if op == 2 && (mutation == 5 || mutation == 6) {
        let table = if mutation == 5 {
            IMAGE + 0x1e478
        } else {
            ALTERNATE_TABLE
        };
        let method = if mutation == 5 {
            CUSTOM_METHOD
        } else {
            IMAGE + 0x3bd0
        };
        let mut slots = vec![0; 21];
        slots[20] = method;
        heap.blocks.insert(table, slots);
    }
    for id in 1..=3 {
        heap.blocks.insert(child(id), vec![TABLE]);
    }
    let mut host = Host {
        mutation,
        child_calls: 0,
        events: Vec::new(),
    };
    let eax = match op {
        0 => {
            destroy_3bf0(&mut heap, MANAGER, IMAGE, &mut host).unwrap();
            0
        }
        1 => delete_3bd0(&mut heap, MANAGER, flags, IMAGE, &mut host).unwrap(),
        2 => release_3d20(&mut heap, MANAGER, IMAGE, &mut host).unwrap(),
        3 => release_3d20(&mut heap, 0, IMAGE, &mut host).unwrap(),
        _ => unreachable!(),
    };
    let mut result = vec![eax, host.events.len() as u32];
    result.extend(snapshot(&heap));
    for event in host.events {
        result.extend(event);
    }
    result.resize(RESPONSE / 4, 0);
    for (chunk, value) in bytes[REQUEST..].chunks_exact_mut(4).zip(result) {
        chunk.copy_from_slice(&value.to_le_bytes());
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_EFFECT_LIFETIME_ORACLE").unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/oracle/effect_lifetime.exe")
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

#[test]
fn destructor_reloads_slots_and_counts_after_virtual_calls() {
    let mut bytes = packet([2, 0, 3, 1, 0, 2, 31, 3]);
    run(&mut bytes);
    let response = &bytes[REQUEST..];
    assert_eq!((word(response, 0), word(response, 1)), (0, 9));
    let event = |i: usize| 2 + 46 + i * 49;
    assert_eq!(
        (word(response, event(0)), word(response, event(0) + 1)),
        (1, CHILD)
    );
    assert_eq!(
        (word(response, event(1)), word(response, event(1) + 1)),
        (1, CHILD + 0x1000)
    );
    assert_eq!(word(response, event(1) + 3 + 0x48 / 4), ALTERNATE);
    assert_eq!(
        (word(response, event(8)), word(response, event(8) + 1)),
        (2, MANAGER)
    );
    assert_eq!(word(response, 2 + 0x84 / 4), IMAGE + 0x1e4cc);
}

#[test]
#[ignore = "requires GOG Effect.dll and the standalone x86 fixture"]
fn fixed_vectors_match_original_full() {
    let inputs = [
        [0, 0, 0, 0, 0, 0, 0, 0],
        [1, 0x100, 1, 1, 0, 0, 1, 1],
        [1, 0x101, 1, 1, 2, 3, 31, 2],
        [2, 0, 3, 1, 0, 2, 31, 3],
        [2, 0, 3, 3, 3, 3, 31, 4],
        [2, 0, 0, 0, 0, 0, 0, 5],
        [2, 0, 0, 0, 0, 0, 0, 6],
        [3, 0, 3, 1, 2, 3, 31, 0],
    ]
    .map(packet);
    let results = original(&inputs);
    for (index, (mut input, (eax, expected))) in inputs.into_iter().zip(results).enumerate() {
        assert_eq!(run(&mut input), eax, "case {index} return");
        assert_eq!(input, expected, "case {index} memory");
    }
}

#[test]
#[ignore = "requires GOG Effect.dll and the standalone x86 fixture"]
fn generated_vectors_match_original_full() {
    let strategy = (
        0u32..4,
        prop_oneof![Just(0), Just(1), Just(0x100), Just(u32::MAX), any::<u32>()],
        0u32..4,
        prop::collection::vec(0u32..4, 3),
        0u32..32,
        0u32..7,
    );
    property::compare(
        "Effect.dll RVA 0x3bf0/0x3bd0/0x3d20",
        property::seed(0x3bd0),
        1024,
        strategy,
        |(op, flags, count, slots, mask, mutation)| {
            packet([
                op,
                flags,
                count,
                slots[0],
                slots[1],
                slots[2],
                if count != 0 { mask | 1 } else { mask },
                mutation,
            ])
        },
        original,
        run,
    );
}
