use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::path::PathBuf;
use std::process::Command;

const IMAGE: u32 = 0x1000_0000;
const BUILDING: u32 = 0x3000;
const OBJECT: u32 = 0x4000;
const STREAM: u32 = 0x5000;
const PROFILES: [u32; 3] = [0, 0x6000, 0x6400];
const STACKS: [u32; 2] = [0x7000, 0x7400];
const TABLES: [u32; 2] = [0x8000, 0x8400];
const QUERY_TABLE: u32 = 0x8800;
const QUERY: u32 = 0x9000;
const ID: u32 = 0x9004;
const UPDATE_A: u32 = 0x9008;
const UPDATE_B: u32 = 0x900c;
const SLOT: u32 = IMAGE + 0x42fcc;
const QUERY_OUT: u32 = 0xa000;
const REQUEST: usize = 10 * 4;
const RESPONSE: usize = (3 + 8 * 4 + 1 + 8 + 32) * 4;

fn fixture(input: [u32; 10]) -> Heap {
    let mut heap = Heap::default();
    heap.blocks.insert(SLOT, vec![PROFILES[input[3] as usize]]);
    heap.blocks.insert(BUILDING, vec![QUERY_TABLE]);
    heap.blocks.insert(QUERY_TABLE, vec![QUERY]);
    heap.blocks.insert(OBJECT, vec![TABLES[0]]);
    heap.blocks
        .insert(QUERY_OUT, vec![if input[9] == 1 { OBJECT } else { 0 }]);
    for (i, table) in TABLES.into_iter().enumerate() {
        let mut words = vec![0; 13];
        words[0x30 / 4] = ID;
        words[0x2c / 4] = [UPDATE_A, UPDATE_B][i];
        heap.blocks.insert(table, words);
    }
    heap.blocks
        .insert(PROFILES[1], vec![0xfffffff0, u32::MAX, u32::MAX, STACKS[0]]);
    heap.blocks
        .insert(PROFILES[2], vec![0x12345678, 0xabcdef01, 7, STACKS[1]]);
    for stack in STACKS {
        let mut words = vec![0; 16];
        words[..6].copy_from_slice(&[1, 0xfeedbeef, 0xfffffff8, 1, 0x30, 0]);
        heap.blocks.insert(stack, words);
    }
    heap
}

struct Host {
    input: [u32; 10],
    events: Vec<[u32; 4]>,
    clocks: usize,
    fail: Option<u32>,
}

impl Host {
    fn event(&mut self, e: [u32; 4]) -> Result<(), u32> {
        self.events.push(e);
        if self.fail == Some(e[0]) {
            Err(e[0])
        } else {
            Ok(())
        }
    }
}

impl SystemUpdateHost for Host {
    type Error = u32;

    fn timestamp(&mut self, heap: &mut Heap, site: u32) -> u64 {
        self.events.push([1, site, 0, 0]);
        if self.input[4] == 6 && self.clocks == 0 {
            heap.set_word(SLOT, PROFILES[2], site);
        }
        if self.input[4] == 7 && self.clocks == 1 {
            heap.set_word(SLOT, PROFILES[1], site);
        }
        let time = u64::from(self.input[5 + self.clocks * 2])
            | (u64::from(self.input[6 + self.clocks * 2]) << 32);
        self.clocks += 1;
        time
    }

    fn log_stream(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        logger: u32,
        level: u32,
        _: u32,
    ) -> Result<u32, u32> {
        self.event([2, logger, level, 0])?;
        if self.input[4] == 8 {
            heap.set_word(SLOT, PROFILES[2], 0);
        }
        Ok(STREAM)
    }
    fn log_text(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        stream: u32,
        text: u32,
        _: u32,
    ) -> Result<u32, u32> {
        self.event([3, stream, text, 0])?;
        Ok(stream)
    }
    fn query(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        object: u32,
        method: u32,
        id: u32,
        out: u32,
        _: u32,
    ) -> Result<u32, u32> {
        assert_eq!(method, QUERY);
        self.event([4, object, id, 0])?;
        match self.input[4] {
            1 => heap.set_word(SLOT, PROFILES[2], 0),
            2 => heap.set_word(SLOT, 0, 0),
            5 => heap.set_word(SLOT, PROFILES[1], 0),
            _ => (),
        }
        if self.input[9] != 1 {
            heap.set_word(out, OBJECT, 0);
        }
        Ok(self.input[2])
    }
    fn identity(
        &mut self,
        heap: &mut Heap,
        _: &mut X87Stack,
        object: u32,
        method: u32,
        _: u32,
    ) -> Result<u32, u32> {
        assert_eq!(method, ID);
        self.event([5, object, 0, 0])?;
        if self.input[4] == 3 {
            heap.set_word(SLOT, PROFILES[2], 0);
        }
        if self.input[4] == 4 {
            heap.set_word(OBJECT, TABLES[1], 0);
        }
        Ok(0xfedcba98)
    }
    fn update(
        &mut self,
        _: &mut Heap,
        _: &mut X87Stack,
        object: u32,
        method: u32,
        argument: u32,
        _: u32,
    ) -> Result<u32, u32> {
        let method = match method {
            UPDATE_A => 0,
            UPDATE_B => 1,
            _ => panic!("unexpected update {method:#x}"),
        };
        self.event([6, object, method, argument])?;
        Ok(0xdeadbeef)
    }
}

fn packet(input: [u32; 10]) -> Vec<u8> {
    let mut bytes: Vec<_> = input.into_iter().flat_map(u32::to_le_bytes).collect();
    bytes.resize(REQUEST + RESPONSE, 0);
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    let input =
        std::array::from_fn(|i| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap()));
    let mut heap = fixture(input);
    let mut host = Host {
        input,
        events: vec![],
        clocks: 0,
        fail: None,
    };
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(1.0_f32.to_bits());
    let before = stack;
    let eax = if input[0] == 0 {
        update_system_object_1fa20(
            &mut heap,
            &mut stack,
            0x11223344,
            if input[1] == 0 { 0 } else { BUILDING },
            QUERY_OUT,
            IMAGE,
            &mut host,
        )
        .unwrap()
    } else {
        profile::unwind(&mut heap, SLOT, &mut host);
        0
    };
    assert_eq!(stack, before);
    let token = PROFILES
        .iter()
        .position(|p| *p == heap.word(SLOT, 0))
        .unwrap() as u32;
    let mut output = vec![eax, token, host.events.len() as u32];
    host.events.resize(8, [0; 4]);
    output.extend(host.events.into_iter().flatten());
    output.push(u32::from(heap.word(OBJECT, 0) == TABLES[1]));
    for p in &PROFILES[1..] {
        output.extend_from_slice(&heap.blocks[p]);
    }
    for s in STACKS {
        output.extend_from_slice(&heap.blocks[&s]);
    }
    assert_eq!(output.len() * 4, RESPONSE);
    for (chunk, word) in bytes[REQUEST..].chunks_exact_mut(4).zip(output) {
        chunk.copy_from_slice(&word.to_le_bytes());
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_AREALMAP_SYSTEM_UPDATE_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-system-notify.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut command = Command::new(exe);
    command.arg(root.join("ArealMap.dll")).current_dir(root);
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn unwind_rereads_the_profile_after_elapsed_stores() {
    let mut heap = Heap::default();
    let slot = 0x1000;
    heap.blocks.insert(0x0ff8, vec![1, 0]);
    heap.blocks.insert(slot, vec![0x2000, 0]);
    heap.blocks.insert(0x2000, vec![0, 0, 0, 0x0ff8]);
    heap.blocks.insert(0x3000, vec![100, 0, 0, 0x4000]);
    heap.blocks.insert(0x4000, vec![0, 0, 0x10, 0, 3, 0]);
    let mut host = Host {
        input: [0, 0, 0, 0, 0, 0x5000, 0, 0, 0, 0],
        events: vec![],
        clocks: 0,
        fail: None,
    };
    profile::unwind(&mut heap, slot, &mut host);
    assert_eq!(heap.word(slot, 0), 0x3000);
    assert_eq!(heap.word(0x3000, 0), 113);
    assert_eq!(heap.word(0x2000, 0), 0);
}

#[test]
fn callbacks_stop_and_unwind_the_profile() {
    for (building, fail) in [(0, 2), (0, 3), (1, 4), (1, 5), (1, 6)] {
        let input = [0, building, 1, 1, 0, 0xfffffff0, 2, 0x20, 3, 0];
        let mut heap = fixture(input);
        let mut stack = X87Stack::EMPTY;
        let mut host = Host {
            input,
            events: vec![],
            clocks: 0,
            fail: Some(fail),
        };
        assert_eq!(
            update_system_object_1fa20(
                &mut heap,
                &mut stack,
                0,
                if building == 0 { 0 } else { BUILDING },
                QUERY_OUT,
                IMAGE,
                &mut host
            ),
            Err(fail)
        );
        assert_eq!(host.events.last(), Some(&[1, 0x2030, 0, 0]));
        assert_eq!(heap.word(STACKS[0], 0), 1);
        assert_eq!(host.clocks, 2);
    }
}

#[test]
#[ignore = "requires the GOG ArealMap.dll and the x86 system update oracle"]
fn fixed_and_generated_match_native() {
    let mut cases = vec![];
    for kind in 0..=1 {
        for building in 0..=1 {
            for query in [0, 1, 0x80000000] {
                for profile in 0..=2 {
                    for mutation in 0..=8 {
                        for seed in 0..=1 {
                            cases.push(packet([
                                kind, building, query, profile, mutation, 0xfffffff0, 1, 0x20, 2,
                                seed,
                            ]));
                        }
                    }
                }
            }
        }
    }
    for (input, (_, expected)) in cases.iter().zip(original(&cases)) {
        let mut actual = input.clone();
        run(&mut actual);
        if let Some(i) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
            panic!(
                "input {:02x?}, byte {i:#x}: Rust {:02x}, native {:02x}",
                &input[..REQUEST],
                actual[i],
                expected[i]
            );
        }
    }
    let bits = prop_oneof![3 => proptest::sample::select(vec![0, 1, u32::MAX, 0x80000000, 0x7fffffff]), 2 => any::<u32>()];
    property::compare(
        "ArealMap.dll RVA 0x1fa20 / 0x02020",
        property::seed(0x1fa20),
        1024,
        (
            0u32..=1,
            0u32..=1,
            bits.clone(),
            0u32..=2,
            0u32..=8,
            bits.clone(),
            bits.clone(),
            bits.clone(),
            bits,
            0u32..=1,
        ),
        |(a, b, c, d, e, f, g, h, i, j)| packet([a, b, c, d, e, f, g, h, i, j]),
        original,
        run,
    );
}
