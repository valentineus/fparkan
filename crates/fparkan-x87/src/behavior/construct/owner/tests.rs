use super::super::vector::VectorDispatch;
use super::*;
use crate::behavior::log::LogError;

const IMAGE: u32 = 0x1000_0000;
const OBJECT: u32 = 0x5000;
const BLOCK: u32 = 0x7000;
const TEMP: u32 = 0x200000;
const REQUEST: usize = 32;
const RESPONSE: usize = 10040;

struct Memory {
    fail: u32,
    allocations: u32,
    events: Vec<[u32; 3]>,
    mutate: bool,
    stop: bool,
}

impl VectorDispatch for Memory {
    fn call(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        method: u32,
        _: u32,
        site: u32,
    ) -> Result<u32, LogError> {
        if self.stop {
            heap.try_store_u32(OBJECT + 0xe8 + 12, 0x1111).unwrap();
            return Err(LogError::Unported {
                rva: site,
                value: method,
            });
        }
        panic!("unexpected vector method");
    }
}

impl VectorMemory for Memory {
    fn allocate(&mut self, heap: &mut Heap, _: &mut X87Stack, bytes: u32, site: u32) -> u32 {
        assert!(bytes <= 2304 && self.allocations < 4);
        self.events.push([1, bytes, site]);
        let index = self.allocations;
        self.allocations += 1;
        if self.mutate {
            self.mutate = false;
            for (offset, value) in [(0xe8, 0x1111), (0xfc, 0x2222), (0x110, 0x3333)] {
                heap.try_store_u32(OBJECT + offset + 12, value).unwrap();
            }
        }
        if self.fail == index + 1 {
            0
        } else {
            BLOCK + index * 0x1000
        }
    }

    fn free(&mut self, _: &mut Heap, _: &mut X87Stack, address: u32, site: u32) {
        self.events.push([2, address, site]);
    }

    fn resize(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
    ) -> Result<u32, LogError> {
        panic!("unexpected vector resize");
    }
}

fn fixture(seed: u32, constants: &[u32], messages: &[u32]) -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(
        OBJECT,
        (0_u32..0x180 / 4)
            .map(|i| seed ^ i.wrapping_mul(0x9e37_79b9))
            .collect(),
    );
    heap.blocks.insert(TEMP, vec![0xa5a5_a5a5; 66]);
    heap.blocks.insert(IMAGE + 0x66f2c, constants.to_vec());
    heap.blocks.insert(IMAGE + 0x5d2d4, messages.to_vec());
    heap.blocks.insert(
        IMAGE + 0x5968c,
        vec![IMAGE + 0x4ccea, IMAGE + 0xe620, IMAGE + 0xe5b0],
    );
    heap.blocks.insert(
        IMAGE + 0x59674,
        vec![IMAGE + 0xe5d0, IMAGE + 0x20230, IMAGE + 0xe7a0],
    );
    heap.blocks.insert(
        IMAGE + 0x59618,
        vec![IMAGE + 0xdf10, IMAGE + 0x20230, IMAGE + 0x101e0],
    );
    for i in 0_u32..4 {
        let bytes: Vec<_> = (0_u32..2304)
            .map(|j| seed.wrapping_add(i * 31).wrapping_add(j * 17) as u8)
            .collect();
        let words = bytes
            .chunks_exact(4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
            .collect();
        heap.blocks.insert(BLOCK + i * 0x1000, words);
    }
    heap
}

fn memory(fail: u32) -> Memory {
    Memory {
        fail,
        allocations: 0,
        events: Vec::new(),
        mutate: false,
        stop: false,
    }
}

fn call() -> VectorCall {
    VectorCall {
        image: IMAGE,
        temporary: TEMP,
    }
}

fn packet(fail: u32, seed: u32, owner: u32, constants: [u32; 5]) -> Vec<u8> {
    let mut words = [0; 8];
    words[..3].copy_from_slice(&[fail, seed, owner]);
    words[3..].copy_from_slice(&constants);
    let mut bytes: Vec<_> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn append(out: &mut Vec<u8>, words: &[u32]) {
    out.extend(words.iter().copied().flat_map(u32::to_le_bytes));
}

fn run(data: &mut [u8], messages: &[u32]) -> u32 {
    let words: Vec<_> = data[..REQUEST]
        .chunks_exact(4)
        .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
        .collect();
    let fail = words[0];
    assert!(fail <= 4);
    let mut heap = fixture(words[1], &words[3..], messages);
    let mut memory = memory(fail);
    let mut stack = X87Stack::EMPTY;
    let (result, record) =
        match construct_owner_36290(&mut heap, &mut stack, OBJECT, words[2], call(), &mut memory) {
            Ok(value) => (value, [0; 6]),
            Err(VectorError::Exception(record)) => (u32::MAX, record),
            Err(VectorError::Dispatch(error)) => panic!("unexpected dispatch error {error:?}"),
        };
    let mut output = Vec::with_capacity(RESPONSE);
    append(&mut output, &[result]);
    append(&mut output, &heap.blocks[&OBJECT]);
    append(&mut output, &[memory.events.len() as u32]);
    for i in 0..12 {
        append(&mut output, memory.events.get(i).unwrap_or(&[0; 3]));
    }
    for i in 0..4 {
        append(&mut output, &heap.blocks[&(BLOCK + i * 0x1000)]);
    }
    append(&mut output, &record);
    if record == [0; 6] {
        append(&mut output, &[0; 66]);
    } else {
        append(&mut output, &heap.blocks[&TEMP]);
    }
    assert_eq!(output.len(), RESPONSE);
    data[REQUEST..].copy_from_slice(&output);
    0
}

#[test]
fn constructor_unwinds_descriptors_after_the_inner_owner() {
    let mut heap = fixture(0x1234, &[1, 2, 3, 4, 5], &[0; 8]);
    let mut memory = memory(1);
    memory.mutate = true;
    let mut stack = X87Stack::EMPTY;
    let result = construct_owner_36290(&mut heap, &mut stack, OBJECT, 0x8765, call(), &mut memory);
    assert!(matches!(result, Err(VectorError::Exception(_))));
    assert_eq!(
        memory.events,
        [
            [1, 2304, 0x118b1],
            [2, 0x3333, 0xdbf1],
            [2, 0x2222, 0xdbc1],
            [2, 0x1111, 0xdbc1],
        ]
    );
    for offset in [0xe8, 0xfc, 0x110] {
        for field in [4, 8, 12] {
            assert_eq!(heap.word(OBJECT + offset + field, 0), 0);
        }
    }
}

#[test]
fn stopped_dispatch_preserves_outer_descriptors() {
    let mut heap = fixture(0, &[1, 2, 3, 4, 5], &[0; 8]);
    heap.try_store_u32(IMAGE + 0x59694, 0x1234).unwrap();
    let mut memory = memory(0);
    memory.stop = true;
    let mut stack = X87Stack::EMPTY;
    let result = construct_owner_36290(&mut heap, &mut stack, OBJECT, 0, call(), &mut memory);
    assert_eq!(
        result,
        Err(VectorError::Dispatch(LogError::Unported {
            rva: 0x206c9,
            value: 0x1234
        }))
    );
    assert_eq!(heap.word(OBJECT + 0xe8 + 12, 0), 0x1111);
    assert!(memory.events.is_empty());
}

fn image_messages(path: &std::path::Path) -> Vec<u32> {
    let bytes = std::fs::read(path).unwrap();
    let u16_at = |o: usize| u16::from_le_bytes(bytes[o..o + 2].try_into().unwrap()) as usize;
    let u32_at = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap()) as usize;
    let pe = u32_at(0x3c);
    let sections = pe + 24 + u16_at(pe + 20);
    for i in 0..u16_at(pe + 6) {
        let section = sections + i * 40;
        let rva = u32_at(section + 12);
        let size = u32_at(section + 16);
        if rva <= 0x5d2d4 && 0x5d2d4 + 128 <= rva + size {
            let start = u32_at(section + 20) + 0x5d2d4 - rva;
            return bytes[start..start + 128]
                .chunks_exact(4)
                .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
                .collect();
        }
    }
    panic!("Behavior.dll message section not found");
}

#[test]
#[ignore = "requires x86 GOG Behavior.dll and the standalone oracle"]
fn generated_owner_matches_original() {
    use crate::{oracle, property};
    use proptest::prelude::*;
    use std::{path::PathBuf, process::Command};

    let exe =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/oracle/behavior_owner.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let dll = root.join("Behavior.dll");
    let messages = image_messages(&dll);
    property::compare(
        "Behavior.dll RVA 0x36290",
        property::seed(0x36290),
        256,
        (0_u32..=4, any::<u32>(), any::<u32>(), any::<[u32; 5]>()),
        |(fail, seed, owner, constants)| packet(fail, seed, owner, constants),
        |inputs| {
            let mut command = Command::new(&exe);
            command.arg(&dll);
            oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
        },
        |data| run(data, &messages),
    );
}
