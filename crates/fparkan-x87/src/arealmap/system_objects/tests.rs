use super::*;
use crate::arealmap::arrays::player_rows::{PlayerRowCall, PlayerRowMemory};
use crate::arealmap::arrays::system_rows::{
    construct_system_rows_2b0c0, destroy_system_rows_2b1d0,
};
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

mod zone;

const SYSTEM: u32 = 0x1000;
const HIGH_BUCKET: u32 = 0x2000;
const LOW_BUCKET: u32 = 0x3000;
const HIGH: u32 = 0x4000;
const LOW: u32 = 0x5000;
const REQUEST: usize = 21 * 4;
const RESPONSE: usize = 2 * 4;

fn word(bytes: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
}

fn packet(input: [u32; 21]) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (dst, value) in bytes[..REQUEST].chunks_exact_mut(4).zip(input) {
        dst.copy_from_slice(&value.to_le_bytes());
    }
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    let input: [u32; 21] = std::array::from_fn(|i| word(bytes, i));
    let mut heap = Heap::default();
    for (address, length) in [
        (SYSTEM, 0x210 / 4),
        (HIGH_BUCKET, 5),
        (LOW_BUCKET, 5),
        (HIGH, 16),
        (LOW, 16),
    ] {
        heap.blocks.insert(address, vec![0xcccc_cccc; length]);
    }
    let group = SYSTEM + 0x1cc;
    for (offset, value) in [
        (
            0x10,
            HIGH_BUCKET.wrapping_sub((input[1] & input[0]).wrapping_mul(0x14)),
        ),
        (
            0x24,
            LOW_BUCKET.wrapping_sub((input[2] & input[0]).wrapping_mul(0x14)),
        ),
        (0x2c, input[1]),
        (0x30, input[2]),
    ] {
        heap.set_word(group + offset, value, 0);
    }
    for (bucket, entries, count, keys, values, sentinel) in [
        (HIGH_BUCKET, HIGH, input[3], 5, 9, 0x1111_0000),
        (LOW_BUCKET, LOW, input[4], 13, 17, 0x3333_0000),
    ] {
        heap.set_word(bucket + 4, count, 0);
        heap.set_word(
            bucket + 0xc,
            if count as i32 > 0 {
                entries
            } else {
                0xdead_beef
            },
            0,
        );
        for i in 0..4u32 {
            let entry = entries + i * 16;
            heap.set_word(entry, input[keys + i as usize], 0);
            heap.set_word(entry + 4, input[values + i as usize], 0);
            heap.set_word(entry + 8, sentinel + i, 0);
            heap.set_word(entry + 12, sentinel + 0x1111_0000 + i, 0);
        }
    }
    let before = heap.clone();
    let entry = object_entry_2b250(&heap, group, input[0]);
    let value = system_object_value_21070(&heap, SYSTEM, input[0]);
    assert_eq!(heap, before);
    let identity = if entry == 0 {
        0
    } else if (HIGH..HIGH + 64).contains(&entry) && (entry - HIGH).is_multiple_of(16) {
        0x100 + (entry - HIGH) / 16
    } else if (LOW..LOW + 64).contains(&entry) && (entry - LOW).is_multiple_of(16) {
        0x200 + (entry - LOW) / 16
    } else {
        panic!("unexpected entry address {entry:#x}");
    };
    bytes[REQUEST..REQUEST + 4].copy_from_slice(&identity.to_le_bytes());
    bytes[REQUEST + 4..].copy_from_slice(&value.to_le_bytes());
    0
}

fn sample(id: u32) -> [u32; 21] {
    let mut input = [0; 21];
    input[..5].copy_from_slice(&[id, u32::MAX, 0x8765_4321, 4, 4]);
    for i in 0..4 {
        input[5 + i] = id ^ (1 << i);
        input[9 + i] = 0x1000 + i as u32;
        input[13 + i] = id ^ (0x10 << i);
        input[17 + i] = 0x2000 + i as u32;
    }
    input
}

fn fixed() -> Vec<Vec<u8>> {
    let mut packets = Vec::new();
    for id in [0, 1, 0x7fff_ffff, 0x8000_0000, u32::MAX] {
        for mask in [0, 1, 0x8000_0000, u32::MAX] {
            for count in [0, 1, 2, 4, 0x8000_0000, u32::MAX] {
                for matching in [0, 1, 8, 10, 15] {
                    let mut input = sample(id);
                    input[1] = mask;
                    input[2] = !mask;
                    input[3] = count;
                    input[4] = count;
                    for i in 0..4 {
                        if matching & (1 << i) != 0 {
                            input[5 + i] = id;
                            input[13 + i] = id;
                        }
                        input[9 + i] = if i == 0 { 0 } else { u32::MAX };
                        input[17 + i] = if i == 0 { u32::MAX } else { 0 };
                    }
                    packets.push(packet(input));
                }
            }
        }
    }
    packets
}

#[test]
fn signed_counts_first_match_and_values() {
    for (id, expected) in [(0, [0x200, u32::MAX]), (u32::MAX, [0x100, 0])] {
        let mut input = sample(id);
        input[5] = id;
        input[6] = id;
        input[13] = id;
        input[14] = id;
        input[9] = 0;
        input[17] = u32::MAX;
        let mut bytes = packet(input);
        run(&mut bytes);
        assert_eq!(
            [word(&bytes[REQUEST..], 0), word(&bytes[REQUEST..], 1)],
            expected
        );
        input[3] = u32::MAX;
        input[4] = 0x8000_0000;
        let mut bytes = packet(input);
        run(&mut bytes);
        assert_eq!(
            [word(&bytes[REQUEST..], 0), word(&bytes[REQUEST..], 1)],
            [0, u32::MAX]
        );
    }
}

#[test]
fn empty_bucket_does_not_read_entries_pointer() {
    let mut heap = Heap::default();
    heap.blocks.insert(SYSTEM, vec![0; 0x34 / 4]);
    heap.blocks.insert(HIGH_BUCKET + 4, vec![u32::MAX]);
    heap.set_word(SYSTEM + 0x10, HIGH_BUCKET, 0);
    heap.set_word(SYSTEM + 0x2c, 0, 0);
    assert_eq!(object_entry_2b250(&heap, SYSTEM, 0x8000_0000), 0);
}

#[derive(Default)]
struct RowMemory(u32);

impl PlayerRowMemory for RowMemory {
    fn allocate(&mut self, heap: &mut Heap, bytes: u32, _: u32) -> u32 {
        self.0 += 1;
        let address = 0x0100_0000 + self.0 * 0x1_0000;
        assert!(bytes <= 0x1_0000);
        assert!(heap
            .blocks
            .insert(address, vec![0; bytes.div_ceil(4) as usize])
            .is_none());
        address
    }

    fn delete(&mut self, heap: &mut Heap, address: u32, _: u32) -> u32 {
        assert!(heap.blocks.remove(&address).is_some());
        0
    }
}

#[test]
fn lookup_uses_constructed_system_rows() {
    let mut heap = Heap::default();
    heap.blocks.insert(SYSTEM, vec![0; 0x210 / 4]);
    let mut memory = RowMemory::default();
    let call = PlayerRowCall {
        image: 0x1000_0000,
        exception: 0x8000,
        seh: 0,
    };
    let owner = SYSTEM + 0x1cc;
    assert_eq!(
        construct_system_rows_2b0c0(&mut heap, owner, call, &mut memory, || 0),
        Ok(owner)
    );
    for (id, table_offset, value) in [(0x8000_0003, 0x10, 77), (3, 0x24, 88)] {
        let table = heap.word(owner + table_offset, 0);
        let row = table + 3 * 0x14;
        let entries = heap.word(row + 0xc, 0);
        heap.set_word(row + 4, 2, 0);
        for i in 0..2 {
            heap.set_word(entries + i * 16, id, 0);
            heap.set_word(entries + i * 16 + 4, value + i, 0);
        }
        assert_eq!(object_entry_2b250(&heap, owner, id), entries);
        assert_eq!(system_object_value_21070(&heap, SYSTEM, id), value);
    }
    destroy_system_rows_2b1d0(&mut heap, owner, call, &mut memory);
    assert_eq!(heap.blocks.len(), 1);
}

fn command() -> Command {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let exe = std::env::var_os("FPARKAN_AREALMAP_SYSTEM_OBJECTS_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-system-objects.exe")
        });
    let mut command = Command::new(exe);
    command.arg(root.join("ArealMap.dll")).current_dir(root);
    command
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    oracle::standalone_results(command(), REQUEST, RESPONSE, inputs)
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the x86 system objects oracle"]
fn fixed_matches_original() {
    let inputs = fixed();
    for (input, (eax, expected)) in inputs.iter().zip(original(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), eax);
        assert_eq!(actual, expected, "request {:02x?}", &input[..REQUEST]);
    }
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the x86 system objects oracle"]
fn generated_matches_original() {
    let bits = prop_oneof![
        3 => proptest::sample::select(vec![0, 1, 0x7fff_ffff, 0x8000_0000, u32::MAX]),
        2 => any::<u32>(),
    ];
    let count = proptest::sample::select(vec![0, 1, 2, 3, 4, 0x8000_0000, u32::MAX]);
    let strategy = (
        bits.clone(),
        bits.clone(),
        bits.clone(),
        count.clone(),
        count,
        any::<u8>(),
        proptest::array::uniform8(bits),
    );
    for seed in [property::seed(0x2b250), property::seed(1)] {
        property::compare(
            "ArealMap.dll RVA 0x2b250/0x21070",
            seed,
            1024,
            strategy.clone(),
            |(id, high_mask, low_mask, high_count, low_count, matches, values)| {
                let mut input = sample(id);
                input[..5].copy_from_slice(&[id, high_mask, low_mask, high_count, low_count]);
                for i in 0..4 {
                    if matches & (1 << i) != 0 {
                        input[5 + i] = id;
                    }
                    if matches & (0x10 << i) != 0 {
                        input[13 + i] = id;
                    }
                    input[9 + i] = values[i];
                    input[17 + i] = values[4 + i];
                }
                packet(input)
            },
            original,
            run,
        );
    }
}
