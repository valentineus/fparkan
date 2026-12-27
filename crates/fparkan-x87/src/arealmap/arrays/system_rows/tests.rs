use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::cell::Cell;
use std::path::PathBuf;
use std::process::Command;

const IMAGE: u32 = 0x1000_0000;
const CALL: PlayerRowCall = PlayerRowCall {
    image: IMAGE,
    exception: 0x4000,
    seh: 0x8888_0000,
};
const STORAGE: u32 = 0x1000;
const OWNER: u32 = STORAGE + 8;
const ROW: u32 = 0x2000;
const OWNER_REPLY: usize = (1 + 20 + 162 * 5 + 20) * 4;

#[derive(Default)]
struct Memory {
    allocated: u32,
    fail_at: Option<u32>,
    events: Vec<(bool, u32, u32)>,
}

impl PlayerRowMemory for Memory {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> u32 {
        self.allocated += 1;
        self.events.push((true, bytes, rva));
        if self.fail_at == Some(self.allocated) {
            return 0;
        }
        let address = 0x10_0000 + self.allocated * 0x1_0000;
        assert!(bytes <= 0x1_0000);
        assert!(heap
            .blocks
            .insert(
                address,
                vec![0xcccc_cccc; bytes.div_ceil(4).max(1) as usize]
            )
            .is_none());
        address
    }

    fn delete(&mut self, heap: &mut Heap, address: u32, rva: u32) -> u32 {
        self.events.push((false, address, rva));
        assert!(
            heap.blocks.remove(&address).is_some(),
            "delete {address:#x}"
        );
        0xabcdef01
    }
}

fn setup(seed: u32) -> (Heap, Memory) {
    let mut heap = Heap::default();
    heap.blocks.insert(
        STORAGE,
        (0..20u32)
            .map(|i| seed.wrapping_add(i.wrapping_mul(0x9e37_79b9)))
            .collect(),
    );
    heap.blocks.insert(CALL.exception, vec![0; 66]);
    heap.blocks.insert(IMAGE + 0x3d264, vec![0]);
    heap.blocks.insert(IMAGE + 0x3d27c, vec![0]);
    (heap, Memory::default())
}

fn words<const N: usize>(heap: &Heap, address: u32) -> [u32; N] {
    std::array::from_fn(|i| heap.word(address + i as u32 * 4, 0))
}

fn owner_snapshot(heap: &Heap, live: bool) -> [u32; 20] {
    let mut result = words::<20>(heap, STORAGE);
    assert_eq!(
        (result[2], result[3], result[8]),
        (IMAGE + 0x39ba4, IMAGE + 0x39ba8, IMAGE + 0x39ba8)
    );
    if live {
        assert!(result[6] != 0 && result[11] != 0 && result[6] != result[11]);
        result[6] = 1;
        result[11] = 2;
    } else {
        assert_eq!((result[6], result[11]), (0, 0));
    }
    result
}

fn run_owner(seed: u32, net: u32) -> Vec<u32> {
    let (mut heap, mut memory) = setup(seed);
    let mut result = vec![net];
    assert_eq!(
        construct_system_rows_2b0c0(&mut heap, OWNER, CALL, &mut memory, || net),
        Ok(OWNER)
    );
    assert_eq!(memory.allocated, 162);
    result.extend(owner_snapshot(&heap, true));
    let first = heap.word(OWNER + 0x10, 0);
    let second = heap.word(OWNER + 0x24, 0);
    for (rows, active) in [(first, 32), (second, 128)] {
        assert_eq!(heap.word(rows - 4, 0), active + 1);
        for i in 0..=active {
            let row = rows + i * 0x14;
            let state = words::<5>(&heap, row);
            assert_eq!(state[0], IMAGE + 0x392dc);
            assert_eq!((state[1], state[2]), (0, if i < active { 8 } else { 0 }));
            assert_eq!(
                (state[3] != 0, state[4]),
                if i < active { (true, 4) } else { (false, 16) }
            );
            result.extend([
                state[0],
                state[1],
                state[2],
                u32::from(state[3] != 0),
                state[4],
            ]);
            heap.set_word(row + 4, seed ^ i, 0);
            heap.set_word(row + 8, seed.wrapping_add(i), 0);
            heap.set_word(row + 0x10, seed.wrapping_sub(i), 0);
        }
    }
    let second_last = heap.word(second + 127 * 0x14 + 0xc, 0);
    let first_last = heap.word(first + 31 * 0x14 + 0xc, 0);
    memory.events.clear();
    assert_eq!(
        destroy_system_rows_2b1d0(&mut heap, OWNER, CALL, &mut memory),
        first - 4
    );
    assert_eq!(memory.events.len(), 162);
    assert_eq!(memory.events[0], (false, second_last, 0x5481));
    assert_eq!(memory.events[128], (false, second - 4, 0x5428));
    assert_eq!(memory.events[129], (false, first_last, 0x5481));
    assert_eq!(memory.events[161], (false, first - 4, 0x5428));
    result.extend(owner_snapshot(&heap, false));
    result
}

#[test]
fn construction_and_destruction_preserve_order_and_guards() {
    for seed in [0, 1, 0xa55a_c33c, u32::MAX] {
        for net in [0, 1, 127, 128, u32::MAX] {
            let result = run_owner(seed, net);
            assert_eq!(result.len() * 4, OWNER_REPLY);
            assert_eq!(result[1 + 2 + 15], (net & 0x7f) << 24);
        }
    }
}

#[test]
fn every_allocation_failure_unwinds_both_arrays() {
    for fail_at in 1..=162 {
        let (mut heap, mut memory) = setup(0xa55a_c33c);
        memory.fail_at = Some(fail_at);
        let error = construct_system_rows_2b0c0(&mut heap, OWNER, CALL, &mut memory, || {
            panic!("net called")
        })
        .unwrap_err();
        assert_eq!(
            error,
            [
                0xe06d7363,
                1,
                3,
                0x19930520,
                CALL.exception,
                IMAGE + 0x3a53c
            ]
        );
        assert_eq!(heap.word(CALL.exception + 4, 0), 8);
        assert_eq!(memory.allocated, fail_at);
        assert_eq!(heap.blocks.len(), 4, "leaked allocation at {fail_at}");
        for group in [OWNER + 4, OWNER + 0x18] {
            assert_eq!(words::<4>(&heap, group), [IMAGE + 0x39ba8, 0, 0, 0]);
        }
    }
}

#[test]
fn null_vectors_and_single_row_deletion() {
    let (mut heap, mut memory) = setup(42);
    heap.blocks.insert(ROW, vec![0xcccccccc; 5]);
    construct_system_row_2c890(&mut heap, ROW, IMAGE);
    assert_eq!(
        grow_system_row_54a0(&mut heap, ROW, (-16i32) as u32, CALL, &mut memory),
        Ok(0)
    );
    assert_eq!(
        words::<5>(&heap, ROW),
        [IMAGE + 0x392dc, (-16i32) as u32, 0, 0, 16]
    );
    assert_eq!(
        delete_system_rows_5400(&mut heap, ROW, 0, CALL, &mut memory),
        ROW
    );
    assert_eq!(words::<5>(&heap, ROW), [IMAGE + 0x392dc, 0, 0, 0, 16]);
    heap.set_word(OWNER + 0x10, 0, 0);
    heap.set_word(OWNER + 0x24, 0, 0);
    assert_eq!(
        destroy_system_rows_2b1d0(&mut heap, OWNER, CALL, &mut memory),
        CALL.seh
    );
    assert!(memory.events.is_empty());
}

fn exe() -> PathBuf {
    std::env::var_os("FPARKAN_AREALMAP_SYSTEM_ROWS_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-system-rows.exe")
        })
}

fn command(mode: &str) -> Command {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut cmd = Command::new(exe());
    cmd.arg(root.join("ArealMap.dll")).arg(mode);
    cmd
}

fn read_word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn grow_result(packet: &mut [u8]) -> u32 {
    let [size, step, old, seed] = std::array::from_fn(|i| read_word(packet, i * 4));
    let (mut heap, mut memory) = setup(seed);
    heap.blocks.insert(ROW, vec![0; 5]);
    construct_system_row_2c890(&mut heap, ROW, IMAGE);
    heap.set_word(ROW + 4, seed, 0);
    heap.set_word(ROW + 8, seed ^ 0xa5a5_5a5a, 0);
    heap.set_word(ROW + 0x10, step, 0);
    if old != 0 {
        let allocation = memory.allocate(&mut heap, 16, 0);
        heap.set_word(ROW + 0xc, allocation, 0);
    }
    let eax = grow_system_row_54a0(&mut heap, ROW, size, CALL, &mut memory).unwrap();
    let state = words::<5>(&heap, ROW);
    let normalized = if state[3] != 0 && eax == state[3] {
        0xfedc_ba98
    } else {
        eax
    };
    let output = [
        normalized,
        state[0],
        state[1],
        state[2],
        u32::from(state[3] != 0),
        state[4],
    ];
    for (word, dest) in output.iter().zip(packet[16..].chunks_exact_mut(4)) {
        dest.copy_from_slice(&word.to_le_bytes());
    }
    delete_system_rows_5400(&mut heap, ROW, 0, CALL, &mut memory);
    0
}

#[test]
#[ignore = "requires the verified GOG ArealMap.dll and x86 oracle"]
fn grow_matches_original_property() {
    let capacity = prop_oneof![Just(0i32), Just(1), Just(-1), -32i32..=64];
    property::compare(
        "ArealMap.dll RVA 0x54a0",
        property::seed(0x54a0),
        1024,
        (capacity, any::<u32>(), any::<bool>(), any::<u32>()),
        |(capacity, step, old, seed)| {
            let request = [
                (capacity as u32).wrapping_sub(step),
                step,
                u32::from(old),
                seed,
            ];
            let mut packet = vec![0; 16 + 24];
            for (word, dest) in request.iter().zip(packet[..16].chunks_exact_mut(4)) {
                dest.copy_from_slice(&word.to_le_bytes());
            }
            packet
        },
        |inputs| oracle::standalone_results(command("--grow-stdio"), 16, 24, inputs),
        grow_result,
    );
}

#[test]
#[ignore = "requires the verified GOG ArealMap.dll and x86 oracle"]
fn owner_matches_original_property() {
    let net = Cell::new(0);
    property::compare(
        "ArealMap.dll RVA 0x2b0c0 and 0x2b1d0",
        property::seed(0x2b0c0),
        32,
        any::<u32>(),
        |seed| {
            let mut packet = vec![0; 4 + OWNER_REPLY];
            packet[..4].copy_from_slice(&seed.to_le_bytes());
            packet
        },
        |inputs| {
            let results =
                oracle::standalone_results(command("--owner-stdio"), 4, OWNER_REPLY, inputs);
            let value = read_word(&results[0].1, 4);
            assert!(results.iter().all(|(_, p)| read_word(p, 4) == value));
            net.set(value);
            results
        },
        |packet| {
            let output = run_owner(read_word(packet, 0), net.get());
            for (word, dest) in output.iter().zip(packet[4..].chunks_exact_mut(4)) {
                dest.copy_from_slice(&word.to_le_bytes());
            }
            0
        },
    );
}
