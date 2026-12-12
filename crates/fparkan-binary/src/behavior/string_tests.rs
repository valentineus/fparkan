use std::cell::Cell;

use super::{assign_first_string, assign_second_string, assign_string, assign_third_string};
use crate::oracle::compare_abi;

// GOG Behavior.dll SHA-256 ddfbdbde07832358fe6e35e01c8dba9b58e7313789498b6049ed51d4ed9baf99.
// Entry RVA and the returned field's byte offset in the captured packets.
const ENTRIES: [(u32, u32); 4] = [(0x48ca0, 0), (0x47430, 0), (0x47440, 12), (0x47450, 24)];

// Initial capacity, data offset, source (without its NUL), allocation spare.
const INPUTS: [(i32, u32, Option<&[u8]>, i32); 12] = [
    (0, 0, None, 64),
    (7, 96, None, 64),
    (7, 96, Some(b""), 64),
    (0, 0, Some(b""), 64),
    (-1, 96, Some(b""), 64),
    (7, 96, Some(b"\x81\xff"), 64),
    (3, 96, Some(b"A\x7fB"), 64),
    (1, 96, Some(b"\x81\x82"), 64),
    (0, 0, Some(b"0123456789"), 64),
    (0, 0, Some(b"A"), -2),
    (0, 0, Some(b"\xff"), 0),
    (0, 0, Some(b"ABCDEFGHIJKLMNOP"), 64),
];

// Captured capacity, data offset, freed offset, Win32 request size and call order.
const OUTPUT_WORDS: [[u32; 5]; 12] = [
    [0, 0, 0, 0, 0],
    [0, 0, 96, 0, 1],
    [7, 96, 0, 0, 0],
    [0, 0, 0, 0, 0],
    [0, 0, 96, 0, 1],
    [7, 96, 0, 0, 0],
    [3, 96, 0, 0, 0],
    [66, 144, 96, 80, 12],
    [74, 144, 0, 80, 2],
    [u32::MAX, 144, 0, 16, 2],
    [1, 144, 0, 16, 2],
    [80, 144, 0, 96, 2],
];

// Changed memory in each capture: offset, literal bytes and number of trailing zeroes.
const OUTPUT_BYTES: [(usize, &[u8], usize); 12] = [
    (0, b"", 0),
    (0, b"", 0),
    (0, b"", 0),
    (0, b"", 0),
    (0, b"", 0),
    (96, b"\x81\xff\0", 0),
    (96, b"A\x7fB\0", 0),
    (144, b"\x81\x82", 65),
    (144, b"0123456789", 65),
    (144, b"A\0", 0),
    (144, b"\xff\0", 0),
    (144, b"ABCDEFGHIJKLMNOP", 65),
];

const RAW_REQUESTS: [Option<u32>; 12] = [
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    Some(67),
    Some(75),
    Some(0),
    Some(2),
    Some(81),
];

fn read_word(packet: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(packet[offset..offset + 4].try_into().unwrap())
}

fn write_word(packet: &mut [u8], offset: usize, value: u32) {
    packet[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn input_packets() -> Vec<Vec<u8>> {
    INPUTS
        .iter()
        .map(|&(capacity, data, source, spare)| {
            let mut packet = vec![0; 256];
            for (i, vtable) in [0x1111_1111, 0x2222_2222, 0x3333_3333]
                .into_iter()
                .enumerate()
            {
                write_word(&mut packet, 12 * i, vtable);
                write_word(&mut packet, 12 * i + 4, capacity as u32);
                write_word(&mut packet, 12 * i + 8, data);
            }
            write_word(&mut packet, 36, 0xdead_beef);
            write_word(&mut packet, 40, spare as u32);
            write_word(&mut packet, 60, 0xbaad_f00d);
            packet[64..96].fill(0xff);
            let source_bytes = source.unwrap_or_default();
            packet[64..64 + source_bytes.len()].copy_from_slice(source_bytes);
            packet[64 + source_bytes.len()] = 0;
            if source.is_some() {
                write_word(&mut packet, 44, 64);
            }
            packet[96..104].copy_from_slice(b"OLDTEXT\0");
            packet[104..144].fill(0xa5);
            packet[144..256].fill(0xcc);
            packet
        })
        .collect()
}

fn run_packet(entry: u32, packet: &mut [u8]) -> (u32, Option<u32>) {
    let mut objects = [[0; 3]; 3];
    for (word, offset) in objects.iter_mut().flatten().zip((0..36).step_by(4)) {
        *word = read_word(packet, offset);
    }
    let spare = read_word(packet, 40);
    let source = read_word(packet, 44);
    let freed = Cell::new(read_word(packet, 48));
    let requested = Cell::new(read_word(packet, 52));
    let order = Cell::new(read_word(packet, 56));
    let raw_request = Cell::new(None);
    let delete = |offset| {
        freed.set(offset);
        order.set(order.get() * 10 + 1);
    };
    let allocate = |size: u32| {
        raw_request.set(Some(size));
        requested.set((size.max(1) + 15) & !15);
        order.set(order.get() * 10 + 2);
        144
    };
    let base = objects.as_ptr() as usize;
    let result = match entry {
        0x48ca0 => assign_string(&mut objects[0], source, spare, packet, delete, allocate),
        0x47430 => assign_first_string(&mut objects, source, spare, packet, delete, allocate),
        0x47440 => assign_second_string(&mut objects, source, spare, packet, delete, allocate),
        0x47450 => assign_third_string(&mut objects, source, spare, packet, delete, allocate),
        _ => unreachable!(),
    };
    let offset = (result as *mut [u32; 3] as usize - base) as u32;

    for (word, offset) in objects.into_iter().flatten().zip((0..36).step_by(4)) {
        write_word(packet, offset, word);
    }
    write_word(packet, 48, freed.get());
    write_word(packet, 52, requested.get());
    write_word(packet, 56, order.get());
    (offset, raw_request.get())
}

#[test]
fn matches_captured_packets() {
    let packets = input_packets();
    for (entry, offset) in ENTRIES {
        for (i, input) in packets.iter().enumerate() {
            let mut expected = input.clone();
            let field = offset as usize;
            for (at, word) in [field + 4, field + 8, 48, 52, 56]
                .into_iter()
                .zip(OUTPUT_WORDS[i])
            {
                write_word(&mut expected, at, word);
            }
            let (at, bytes, zeros) = OUTPUT_BYTES[i];
            let end = at + bytes.len();
            expected[at..end].copy_from_slice(bytes);
            expected[end..end + zeros].fill(0);

            let mut actual = input.clone();
            let result = run_packet(entry, &mut actual);
            assert_eq!(
                result,
                (offset, RAW_REQUESTS[i]),
                "RVA {entry:#x}, case {i}"
            );
            assert_eq!(actual, expected, "RVA {entry:#x}, case {i}");
        }
    }
}

#[test]
#[ignore = "requires GOG Behavior.dll"]
fn matches_original() {
    let packets = input_packets();
    for (entry, _) in ENTRIES {
        compare_abi(
            "Behavior.dll",
            entry,
            0x59030,
            "bstring",
            &packets,
            |bytes| run_packet(entry, bytes).0,
        );
    }
}
