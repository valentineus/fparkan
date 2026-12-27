use super::*;
use crate::oracle;
use proptest::prelude::*;
use std::path::PathBuf;
use std::process::Command;

#[path = "../../../../tools/oracle/property.rs"]
mod property;

const OWNER: u32 = 0x10000;
const FIRST: u32 = 0x20000;
const IMAGE: u32 = 0x1000_0000;
const WORDS: usize = 1519;
const REQUEST: usize = 20;
const RESPONSE: usize = WORDS * 4;

struct Memory {
    nulls: u32,
    fail_alloc: u32,
    fail_vector: u32,
    allocations: u32,
    vectors: u32,
    events: Vec<[u32; 3]>,
    deleted: [Option<Vec<u32>>; 11],
}

fn block_index(address: u32) -> usize {
    let index = ((address - FIRST) / 0x1000) as usize;
    assert!(index < 11 && address == FIRST + index as u32 * 0x1000);
    index
}

impl BuildingMemory for Memory {
    type Error = u32;

    fn allocate(&mut self, heap: &mut Heap, size: u32, site: u32) -> Result<u32, u32> {
        self.events.push([1, site, size]);
        let index = self.allocations;
        self.allocations += 1;
        if self.fail_alloc == index {
            return Err(0x100 + index);
        }
        if self.nulls & (1 << index) != 0 {
            return Ok(0);
        }
        let address = FIRST + index * 0x1000;
        assert!(heap
            .blocks
            .insert(address, vec![0xbaad_f00d; (size / 4) as usize])
            .is_none());
        Ok(address)
    }

    fn delete(&mut self, heap: &mut Heap, block: u32, site: u32) {
        self.events.push([2, site, block]);
        if block != 0 {
            self.deleted[block_index(block)] =
                Some(heap.blocks.remove(&block).expect("live block"));
        }
    }

    fn initialize_vector(&mut self, heap: &mut Heap, start: u32, site: u32) -> Result<(), u32> {
        self.events.push([3, site, start]);
        let index = self.vectors;
        self.vectors += 1;
        if self.fail_vector == index {
            return Err(0x200 + index);
        }
        vector_constructor_iterator(start, 8, 10, |entry| initialize_379b0(heap, entry));
        Ok(())
    }
}

fn packet(nulls: u32, alloc: u32, vector: u32, existing: bool, byte: u8) -> Vec<u8> {
    let mut p = Vec::with_capacity(REQUEST + RESPONSE);
    for word in [nulls, alloc, vector, u32::from(existing), u32::from(byte)] {
        p.extend_from_slice(&word.to_le_bytes());
    }
    p.resize(REQUEST + RESPONSE, 0);
    p
}

fn snapshot(heap: &Heap, memory: &Memory) -> Vec<u32> {
    let mut words = vec![heap.word(IMAGE + 0x72694, 0), heap.word(IMAGE + 0x72698, 0)];
    words.extend_from_slice(&heap.blocks[&OWNER]);
    for index in 0..11 {
        let address = FIRST + index as u32 * 0x1000;
        let block = memory.deleted[index]
            .as_ref()
            .or_else(|| heap.blocks.get(&address));
        let start = words.len();
        words.resize(start + 0xe8 / 4, 0xbaad_f00d);
        if let Some(block) = block {
            words[start..start + block.len()].copy_from_slice(block);
        }
    }
    words
}

fn run(p: &mut [u8]) -> u32 {
    let input: Vec<_> = p[..REQUEST]
        .chunks_exact(4)
        .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
        .collect();
    let mut heap = Heap::default();
    heap.blocks.insert(OWNER, vec![0xcccc_cccc; 0x118 / 4]);
    heap.blocks.insert(IMAGE + 0x72694, vec![0, 0]);
    if input[3] != 0 {
        let address = FIRST + 10 * 0x1000;
        let mut old = vec![0xbaad_f00d; 0x24 / 4];
        old[0] = address;
        old[1] = 0;
        old[2] = address;
        old[8] = 1;
        heap.blocks.insert(address, old);
        heap.set_word(IMAGE + 0x72694, 1, 0);
        heap.set_word(IMAGE + 0x72698, address, 0);
    }
    let mut memory = Memory {
        nulls: input[0],
        fail_alloc: input[1],
        fail_vector: input[2],
        allocations: 0,
        vectors: 0,
        events: Vec::new(),
        deleted: std::array::from_fn(|_| None),
    };
    let mut live = None;
    let outcome = match construct_prefix_324d0(
        &mut heap,
        &mut memory,
        OWNER,
        IMAGE,
        0x3344_5566,
        input[4] as u8,
    ) {
        Ok(owner) => {
            assert_eq!(owner, OWNER);
            // The caller reaches the resource-open call with its first argument.
            memory.events.push([4, 0x32820, 0x30000]);
            live = Some(snapshot(&heap, &memory));
            unwind_prefix_324d0(&mut heap, &mut memory, IMAGE, OWNER, 11, 0);
            0xff
        }
        Err(PrefixError::Call(code)) => code,
        Err(PrefixError::Access { site, address }) => {
            assert_eq!(address, 4);
            0x3000_0000 | site
        }
    };
    let mut words = vec![0; WORDS];
    words[0] = outcome;
    let end = snapshot(&heap, &memory);
    words[1..1 + end.len()].copy_from_slice(&end);
    let mut cursor = 1 + end.len();
    words[cursor] = memory.events.len() as u32;
    cursor += 1;
    for event in &memory.events {
        words[cursor..cursor + 3].copy_from_slice(event);
        cursor += 3;
    }
    let live_at = 808;
    if let Some(live) = live {
        words[live_at] = 1;
        words[live_at + 1..live_at + 1 + live.len()].copy_from_slice(&live);
    }
    for (bytes, word) in p[REQUEST..].chunks_exact_mut(4).zip(words) {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let exe = std::env::var_os("FPARKAN_TERRAIN_BUILDING_PREFIX_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/terrain-building-prefix.exe")
        });
    let mut command = Command::new(exe);
    command.arg(root.join("Terrain.dll")).arg("--stdio");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn allocation_and_reverse_cleanup_order() {
    let mut p = packet(0, u32::MAX, u32::MAX, false, 0x5a);
    run(&mut p);
    let words: Vec<_> = p[REQUEST..]
        .chunks_exact(4)
        .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
        .collect();
    assert_eq!(&words[..3], &[0xff, 0, 0]);
    assert_eq!(words[3 + 0x104 / 4] & 0xffff, 0x5a5a);
    let count_at = 3 + 0x118 / 4 + 11 * (0xe8 / 4);
    let deletes: Vec<_> = words[count_at + 1..count_at + 1 + words[count_at] as usize * 3]
        .chunks_exact(3)
        .filter(|event| event[0] == 2)
        .map(|event| event[2])
        .collect();
    assert_eq!(
        deletes,
        (0..10)
            .rev()
            .map(|i| FIRST + i * 0x1000)
            .collect::<Vec<_>>()
    );
}

#[test]
fn null_list_headers_leave_the_native_global_state() {
    for (mask, existing, outcome, count, list) in [
        (1 << 8, false, 0x3003_2772, 0, 0),
        (1 << 8, true, 0x3003_2772, 1, FIRST + 10 * 0x1000),
        (1 << 9, false, 0x3003_27c3, 1, FIRST + 8 * 0x1000),
        (1 << 9, true, 0x3003_27c3, 2, FIRST + 10 * 0x1000),
    ] {
        let mut p = packet(mask, u32::MAX, u32::MAX, existing, 0x5a);
        run(&mut p);
        let words: Vec<_> = p[REQUEST..]
            .chunks_exact(4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
            .collect();
        assert_eq!(&words[..3], &[outcome, count, list]);
        assert_eq!(words[808], 0);
    }
}

#[test]
fn fixed_prefix_corpus_preserves_previous_rust_results() {
    let mut digest = 0xcbf2_9ce4_8422_2325u64;
    let mut record = |mut input: Vec<u8>| {
        let eax = run(&mut input);
        for byte in eax.to_le_bytes().into_iter().chain(input) {
            digest = (digest ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
        }
    };
    for existing in [false, true] {
        for nulls in 0..=1023 {
            record(packet(nulls, u32::MAX, u32::MAX, existing, nulls as u8));
        }
        for nulls in [0, 0x155, 0x2aa, 1023] {
            for fail in 0..10 {
                record(packet(nulls, fail, u32::MAX, existing, 0xa5));
            }
            for fail in 0..6 {
                record(packet(nulls, u32::MAX, fail, existing, 0x5a));
            }
        }
    }
    // Captured from the preceding implementation using the fixed oracle inputs.
    assert_eq!(digest, 0x54df_cd53_f18c_e07d);
}

struct SharedMemoryProbe {
    inner: Memory,
    old_head: u32,
}

impl BuildingMemory for SharedMemoryProbe {
    type Error = u32;

    fn allocate(&mut self, heap: &mut Heap, size: u32, site: u32) -> Result<u32, u32> {
        if site == 0x3276d {
            heap.set_word(IMAGE + 0x72694, 41, 0);
            heap.set_word(IMAGE + 0x72698, self.old_head, 0);
        }
        self.inner.allocate(heap, size, site)
    }

    fn delete(&mut self, heap: &mut Heap, block: u32, site: u32) {
        match site {
            0x327ae => {
                assert_eq!(heap.word(IMAGE + 0x72694, 0), 42);
                assert_eq!(heap.word(IMAGE + 0x72698, 0), self.old_head);
                heap.set_word(IMAGE + 0x72698, 0, 0);
            }
            0x3323d => {
                assert_eq!(heap.word(IMAGE + 0x72694, 0), 42);
                assert_eq!(heap.word(IMAGE + 0x72698, 0), 0);
                heap.set_word(IMAGE + 0x72694, 1, 0);
                heap.set_word(IMAGE + 0x72698, self.old_head, 0);
            }
            0x33268 => {
                assert_eq!(block, self.old_head);
                assert_eq!(heap.word(IMAGE + 0x72694, 0), 0);
                assert_eq!(heap.word(IMAGE + 0x72698, 0), 0);
            }
            _ => {}
        }
        self.inner.delete(heap, block, site);
    }

    fn initialize_vector(&mut self, heap: &mut Heap, start: u32, site: u32) -> Result<(), u32> {
        self.inner.initialize_vector(heap, start, site)
    }
}

fn clean_memory() -> Memory {
    Memory {
        nulls: 0,
        fail_alloc: u32::MAX,
        fail_vector: u32::MAX,
        allocations: 0,
        vectors: 0,
        events: Vec::new(),
        deleted: std::array::from_fn(|_| None),
    }
}

#[test]
fn callbacks_and_unwind_share_the_image_slots() {
    let mut heap = Heap::default();
    heap.blocks.insert(OWNER, vec![0xcccc_cccc; 0x118 / 4]);
    heap.blocks.insert(IMAGE + 0x72694, vec![0, 0]);
    let old_head = FIRST + 10 * 0x1000;
    heap.blocks.insert(old_head, vec![0; 0x24 / 4]);
    let mut memory = SharedMemoryProbe {
        inner: clean_memory(),
        old_head,
    };
    assert_eq!(
        construct_prefix_324d0(&mut heap, &mut memory, OWNER, IMAGE, 0, 0),
        Ok(OWNER)
    );
    // +0x327b6 reads the head again after the candidate's delete.
    let list = heap.word(OWNER + 0x108, 0);
    assert_eq!(heap.word(list + 4, 0), 0);
    unwind_prefix_324d0(&mut heap, &mut memory, IMAGE, OWNER, 11, 0);
    assert_eq!(heap.word(IMAGE + 0x72694, 0), 0);
    assert_eq!(heap.word(IMAGE + 0x72698, 0), 0);
    assert!(!heap.mapped(old_head));
}

#[test]
fn final_allocation_failure_keeps_the_published_head_and_count() {
    let mut heap = Heap::default();
    heap.blocks.insert(OWNER, vec![0xcccc_cccc; 0x118 / 4]);
    heap.blocks.insert(IMAGE + 0x72694, vec![0, 0]);
    let mut memory = clean_memory();
    memory.fail_alloc = 9;
    assert_eq!(
        construct_prefix_324d0(&mut heap, &mut memory, OWNER, IMAGE, 0, 0),
        Err(PrefixError::Call(0x109))
    );
    assert_eq!(heap.word(IMAGE + 0x72694, 0), 1);
    assert_eq!(heap.word(IMAGE + 0x72698, 0), FIRST + 8 * 0x1000);
    assert!(heap.mapped(FIRST + 8 * 0x1000));
}

struct AliasedAllocation {
    inner: Memory,
    candidate: u32,
}

impl BuildingMemory for AliasedAllocation {
    type Error = u32;

    fn allocate(&mut self, heap: &mut Heap, size: u32, site: u32) -> Result<u32, u32> {
        let block = self.inner.allocate(heap, size, site)?;
        if site == 0x3276d {
            heap.blocks.remove(&block).unwrap();
            Ok(self.candidate)
        } else {
            Ok(block)
        }
    }

    fn delete(&mut self, heap: &mut Heap, block: u32, site: u32) {
        self.inner.delete(heap, block, site);
    }

    fn initialize_vector(&mut self, heap: &mut Heap, start: u32, site: u32) -> Result<(), u32> {
        self.inner.initialize_vector(heap, start, site)
    }
}

#[test]
fn publication_and_count_use_the_live_image_words() {
    let count_slot = IMAGE + 0x72694;
    let nil_slot = IMAGE + 0x72698;
    let mut heap = Heap::default();
    heap.blocks.insert(OWNER, vec![0xcccc_cccc; 0x118 / 4]);
    heap.blocks.insert(count_slot, vec![0; 0x28 / 4]);
    heap.set_word(count_slot, 41, 0);
    let mut memory = AliasedAllocation {
        inner: clean_memory(),
        candidate: count_slot,
    };
    assert_eq!(
        construct_prefix_324d0(&mut heap, &mut memory, OWNER, IMAGE, 0, 0),
        Ok(OWNER)
    );
    // +0x32790 clears the aliased count before +0x3279c reads it.
    assert_eq!(heap.word(count_slot, 0), 1);
    assert_eq!(heap.word(nil_slot, 0), count_slot);
    let list = heap.word(OWNER + 0x108, 0);
    assert_eq!(heap.word(list + 4, 0), count_slot);
}

#[test]
fn publication_reloads_the_head_after_the_first_node_store() {
    let count_slot = IMAGE + 0x72694;
    let nil_slot = IMAGE + 0x72698;
    let mut heap = Heap::default();
    heap.blocks.insert(OWNER, vec![0xcccc_cccc; 0x118 / 4]);
    heap.blocks.insert(count_slot, vec![0; 0x28 / 4]);
    heap.set_word(count_slot, 41, 0);
    let mut memory = AliasedAllocation {
        inner: clean_memory(),
        candidate: nil_slot,
    };
    assert_eq!(
        construct_prefix_324d0(&mut heap, &mut memory, OWNER, IMAGE, 0, 0),
        Err(PrefixError::Access {
            site: 0x32799,
            address: 8,
        })
    );
    assert_eq!(heap.word(count_slot, 0), 41);
    assert_eq!(heap.word(nil_slot, 0), 0);
}

#[test]
fn missing_image_words_unwind_at_the_live_read() {
    for has_nil in [false, true] {
        let mut heap = Heap::default();
        heap.blocks.insert(OWNER, vec![0xcccc_cccc; 0x118 / 4]);
        if has_nil {
            heap.blocks.insert(IMAGE + 0x72698, vec![0]);
        }
        let mut memory = clean_memory();
        let expected = if has_nil {
            PrefixError::Access {
                site: 0x3279c,
                address: IMAGE + 0x72694,
            }
        } else {
            PrefixError::Access {
                site: 0x3277c,
                address: IMAGE + 0x72698,
            }
        };
        assert_eq!(
            construct_prefix_324d0(&mut heap, &mut memory, OWNER, IMAGE, 0, 0),
            Err(expected)
        );
        assert!(heap.mapped(FIRST + 8 * 0x1000));
        assert!(!heap.mapped(FIRST + 7 * 0x1000));
        if has_nil {
            assert_eq!(heap.word(IMAGE + 0x72698, 0), FIRST + 8 * 0x1000);
        }
    }
}

#[test]
#[ignore = "requires GOG Terrain.dll and x86 building prefix oracle"]
fn fixed_vectors_match_original() {
    let mut inputs = Vec::new();
    for existing in [false, true] {
        for nulls in 0..=1023 {
            inputs.push(packet(nulls, u32::MAX, u32::MAX, existing, nulls as u8));
        }
        for nulls in [0, 0x155, 0x2aa, 1023] {
            for fail in 0..10 {
                inputs.push(packet(nulls, fail, u32::MAX, existing, 0xa5));
            }
            for fail in 0..6 {
                inputs.push(packet(nulls, u32::MAX, fail, existing, 0x5a));
            }
        }
    }
    for (i, (mut input, (eax, expected))) in
        inputs.iter().cloned().zip(original(&inputs)).enumerate()
    {
        assert_eq!(run(&mut input), eax);
        if let Some(offset) = input.iter().zip(&expected).position(|(a, b)| a != b) {
            panic!(
                "case {i}, byte {offset:#x}: Rust {:02x}, original {:02x}",
                input[offset], expected[offset]
            );
        }
    }
}

#[test]
#[ignore = "requires GOG Terrain.dll and x86 building prefix oracle"]
fn generated_vectors_match_original() {
    property::compare(
        "Terrain.dll RVA 0x324d0 allocation prefix",
        property::seed(0x324d0),
        1024,
        (
            0u32..=1023,
            prop::sample::select(vec![u32::MAX, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9]),
            prop::sample::select(vec![u32::MAX, 0, 1, 2, 3, 4, 5]),
            any::<bool>(),
            any::<u8>(),
        ),
        |(nulls, alloc, vector, existing, byte)| packet(nulls, alloc, vector, existing, byte),
        original,
        run,
    );
}
