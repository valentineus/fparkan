use super::*;
use crate::behavior::construct::vector::VectorDispatch;

const IMAGE: u32 = 0x1000_0000;
const OBJECT: u32 = 0x5000;
const TEMP: u32 = 0x200000;
const BLOCK: u32 = 0x7000;
const REQUEST: usize = 8;
const RESPONSE: usize = 9704;

struct Memory {
    fail: u32,
    allocations: u32,
    events: Vec<[u32; 3]>,
    mutate: Option<(u32, u32)>,
    stop_at_dispatch: bool,
}

impl VectorDispatch for Memory {
    fn call(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        receiver: u32,
        method: u32,
        _: u32,
        site: u32,
    ) -> Result<u32, LogError> {
        if self.stop_at_dispatch {
            self.events.push([3, method, site]);
            heap.try_store_u32(receiver + 0x10, BLOCK).unwrap();
            heap.try_store_u32(receiver + 0x24, BLOCK + 0x1000).unwrap();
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
        if let Some((address, value)) = self.mutate.take() {
            heap.try_store_u32(address, value).unwrap();
        }
        if self.fail == index + 1 {
            0
        } else {
            BLOCK + index * 0x1000
        }
    }

    fn free(&mut self, _: &mut Heap, _: &mut X87Stack, address: u32, site: u32) {
        assert!((0..4).any(|i| address == BLOCK + i * 0x1000));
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

fn fixture(seed: u32, messages: &[u32]) -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(
        OBJECT,
        (0_u32..12)
            .map(|i| seed ^ i.wrapping_mul(0x9e37_79b9))
            .collect(),
    );
    heap.blocks.insert(TEMP, vec![0xa5a5_a5a5; 66]);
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
    heap.blocks.insert(IMAGE + 0x5d2d4, messages.to_vec());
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
        mutate: None,
        stop_at_dispatch: false,
    }
}

fn call() -> VectorCall {
    VectorCall {
        image: IMAGE,
        temporary: TEMP,
    }
}

fn packet(fail: u32, seed: u32) -> Vec<u8> {
    let mut packet: Vec<_> = [fail, seed]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    packet.resize(REQUEST + RESPONSE, 0);
    packet
}

fn append_words(out: &mut Vec<u8>, words: &[u32]) {
    out.extend(words.iter().copied().flat_map(u32::to_le_bytes));
}

fn run(data: &mut [u8], messages: &[u32]) -> u32 {
    let fail = u32::from_le_bytes(data[0..4].try_into().unwrap());
    let seed = u32::from_le_bytes(data[4..8].try_into().unwrap());
    assert!(fail <= 4);
    let mut heap = fixture(seed, messages);
    let mut memory = memory(fail);
    let mut stack = X87Stack::EMPTY;
    let result = construct_vectors_20660(&mut heap, &mut stack, OBJECT, call(), &mut memory);
    let (result, record) = match result {
        Ok(value) => (value, [0; 6]),
        Err(VectorError::Exception(record)) => (u32::MAX, record),
        Err(VectorError::Dispatch(error)) => panic!("unexpected dispatch error {error:?}"),
    };
    let mut output = Vec::with_capacity(RESPONSE);
    append_words(&mut output, &[result]);
    append_words(&mut output, &heap.blocks[&OBJECT]);
    append_words(&mut output, &[memory.events.len() as u32]);
    for i in 0..12 {
        append_words(&mut output, memory.events.get(i).unwrap_or(&[0; 3]));
    }
    for i in 0..4 {
        append_words(&mut output, &heap.blocks[&(BLOCK + i * 0x1000)]);
    }
    append_words(&mut output, &record);
    if record == [0; 6] {
        append_words(&mut output, &[0; 66]);
    } else {
        append_words(&mut output, &heap.blocks[&TEMP]);
    }
    assert_eq!(output.len(), RESPONSE);
    data[REQUEST..].copy_from_slice(&output);
    0
}

#[test]
fn every_allocation_failure_unwinds_completed_vectors_in_reverse() {
    for fail in 0..=4 {
        let mut heap = fixture(0x1234, &[0x6c69_6166, 0, 0, 0, 0, 0, 0x646e_6f63, 0]);
        let mut memory = memory(fail);
        let mut stack = X87Stack::EMPTY;
        let result = construct_vectors_20660(&mut heap, &mut stack, OBJECT, call(), &mut memory);
        assert_eq!(stack, X87Stack::EMPTY);
        if fail == 0 {
            assert_eq!(result, Ok(OBJECT));
            assert_eq!(memory.events.len(), 6);
            assert_eq!(heap.word(OBJECT + 0x0c, 0), 1);
            assert_eq!(heap.word(OBJECT + 0x20, 0), 1);
        } else {
            assert!(matches!(
                result,
                Err(VectorError::Exception([
                    0xe06d_7363,
                    1,
                    3,
                    0x1993_0520,
                    TEMP,
                    _
                ]))
            ));
            assert_eq!(heap.word(OBJECT + 0x0c, 0), 0);
            assert_eq!(heap.word(OBJECT + 0x20, 0), 0);
            assert_eq!(heap.word(TEMP + 4, 0), 8);
            assert_eq!(heap.byte(TEMP + 0x107, 0), 0xa5);
            if fail >= 3 {
                assert_eq!(memory.events.last().unwrap()[2], 0xe591);
            }
        }
    }
}

#[test]
fn unknown_pair_dispatch_stops_without_unwinding_live_buffers() {
    let mut heap = fixture(0, &[0; 8]);
    heap.try_store_u32(IMAGE + 0x59694, 0x1234).unwrap();
    let mut memory = memory(0);
    memory.stop_at_dispatch = true;
    let mut stack = X87Stack::EMPTY;
    let result = construct_vectors_20660(&mut heap, &mut stack, OBJECT, call(), &mut memory);
    assert_eq!(
        result,
        Err(VectorError::Dispatch(LogError::Unported {
            rva: 0x206c9,
            value: 0x1234
        }))
    );
    assert_eq!(memory.events, [[3, 0x1234, 0x206c9]]);
    assert_eq!(heap.word(OBJECT + 0x14, 0), BLOCK);
    assert_eq!(heap.word(OBJECT + 0x28, 0), BLOCK + 0x1000);
    assert_eq!(heap.word(OBJECT + 4, 0), IMAGE + 0x5968c);
}

#[test]
fn exception_word_store_checks_both_bytes_before_writing() {
    use std::panic::{catch_unwind, AssertUnwindSafe};
    let mut heap = Heap::default();
    heap.blocks.insert(TEMP, vec![0x1234_5678]);
    let fault = catch_unwind(AssertUnwindSafe(|| {
        word_write(&mut heap, TEMP + 3, 0, 0x45798)
    }));
    assert!(fault.is_err());
    assert_eq!(heap.blocks[&TEMP], [0x1234_5678]);
}

#[test]
fn resize_reloads_the_step_after_the_allocator() {
    let mut heap = fixture(0, &[0; 8]);
    heap.blocks.insert(0x300000, vec![0, 0, 0, 0, 16]);
    let mut memory = memory(0);
    memory.mutate = Some((0x300010, 32));
    let mut stack = X87Stack::EMPTY;
    let result = resize_records_e7a0(&mut heap, &mut stack, 0x300000, 1, call(), &mut memory);
    assert_eq!(result, Ok(33));
    assert_eq!(heap.word(0x300008, 0), 33);
    assert_eq!(memory.events, [[1, 272, 0x118b1]]);
}

// Translate an RVA through the PE section table, keeping the image out of
// checked-in fixtures. Only the native test needs the original message bytes.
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
fn generated_constructor_matches_original() {
    use crate::{oracle, property};
    use proptest::prelude::*;
    use std::{path::PathBuf, process::Command};

    let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/behavior_vector_ctor.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let dll = root.join("Behavior.dll");
    let messages = image_messages(&dll);
    property::compare(
        "Behavior.dll RVA 0x20660/0xe7a0/0x101e0/0x11870",
        property::seed(0x20660),
        256,
        (0_u32..=4, any::<u32>()),
        |(fail, seed)| packet(fail, seed),
        |inputs| {
            let mut command = Command::new(&exe);
            command.arg(&dll);
            oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
        },
        |data| run(data, &messages),
    );
}
