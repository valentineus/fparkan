use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const IMAGE: u32 = 0x1000_0000;
const STORAGE: u32 = 0x4000;
const STREAM: u32 = 0x5566_7788;
const REQUEST: usize = 8 * 4;
const RESPONSE: usize = 59 * 4;

fn word(bytes: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(bytes[index * 4..index * 4 + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], index: usize, value: u32) {
    bytes[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes());
}

fn packet(input: [u32; 8]) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, value) in input.into_iter().enumerate() {
        put(&mut bytes, i, value);
    }
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    let input: [u32; 8] = std::array::from_fn(|i| word(bytes, i));
    let mut heap = Heap::default();
    heap.blocks.insert(STORAGE, vec![0xcccc_cccc; 20]);
    let system = STORAGE + 4 + (input[6] & 1);
    for (offset, value) in [(0x28, input[0]), (0x3c, input[1]), (0x30, input[2])] {
        heap.try_store_u32(system + offset, value).unwrap();
    }
    let mut stack = X87Stack::EMPTY;
    stack.fld_m32(0x3fc0_0000);
    stack.status |= (input[7] & 63) as u16;
    let mut events = Vec::new();
    let result = system_row_20310(
        &mut heap,
        &mut stack,
        system,
        input[3],
        IMAGE,
        &mut |heap, stack, rva, receiver, arg, site| {
            let read = |offset| read_word(heap, system + offset, 0);
            events.push([rva, site, receiver, arg, read(0x28), read(0x3c), read(0x30)]);
            if rva == 0x2d360 && input[4] & 1 != 0 {
                let value = read_word(heap, system + 0x28, 0) ^ 0xa5a5_a5a5;
                heap.try_store_u32(system + 0x28, value).unwrap();
            }
            if rva == 0x2ced0 && input[4] & 2 != 0 {
                let value = read_word(heap, system + 0x30, 0) ^ 0x89ab_cdef;
                heap.try_store_u32(system + 0x3c, 0).unwrap();
                heap.try_store_u32(system + 0x30, value).unwrap();
            }
            stack.status = (stack.status & !0x3f) | (input[5] & 63) as u16;
            if rva == 0x2d360 {
                STREAM
            } else {
                0x9876_5432
            }
        },
    );
    let reply = &mut bytes[REQUEST..];
    put(reply, 0, stack.status.into());
    put(reply, 1, stack.tags.into());
    for (i, &byte) in stack.st.iter().flatten().enumerate() {
        reply[8 + i] = byte;
    }
    reply[22 * 4..42 * 4].copy_from_slice(&heap.bytes(STORAGE, 0)[..80]);
    put(reply, 42, result);
    put(reply, 43, events.len() as u32);
    put(reply, 58, 0x007f);
    for (i, event) in events.into_iter().enumerate() {
        for (j, value) in event.into_iter().enumerate() {
            put(reply, 44 + i * 7 + j, value);
        }
    }
    0
}

#[test]
fn unsigned_index_and_wrapped_row_addresses() {
    for (count, index, base, expected) in [
        (0, 0, 0x1000, 0),
        (1, 0, 0x1000, 0x1004),
        (1, 1, 0x1000, 0),
        (u32::MAX, u32::MAX, 0x1000, 0),
        (2, 1, 0xffff_ff88, 0),
        (1, 0, 0xffff_fffc, 0),
    ] {
        let mut bytes = packet([count, count, base, index, 0, 0, 1, 0]);
        run(&mut bytes);
        assert_eq!(word(&bytes[REQUEST..], 42), expected);
        assert_eq!(word(&bytes[REQUEST..], 43), 0);
    }
    let mut mismatch = packet([5, 4, 0x1234, 0, 3, 0x21, 1, 0]);
    run(&mut mismatch);
    let reply = &mismatch[REQUEST..];
    assert_eq!((word(reply, 42), word(reply, 43)), (0, 2));
    assert_eq!((word(reply, 44), word(reply, 45)), (0x2d360, 0x2032a));
    assert_eq!(
        (word(reply, 51), word(reply, 52), word(reply, 53)),
        (0x2ced0, 0x20331, STREAM)
    );
    assert_eq!(word(reply, 0) & 63, 0x21);
}

fn command() -> Command {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let exe = std::env::var_os("FPARKAN_AREALMAP_SYSTEM_ROW_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/arealmap-system-row.exe")
        });
    let mut command = Command::new(exe);
    command.arg(root.join("ArealMap.dll")).current_dir(root);
    command
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    oracle::standalone_results(command(), REQUEST, RESPONSE, inputs)
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the x86 System row oracle"]
fn fixed_cases_match_original() {
    let limits = [0, 1, 2, 0x7fff_ffff, 0x8000_0000, u32::MAX];
    let mut inputs = Vec::new();
    for count in limits {
        for index in [0, count.wrapping_sub(1), count, u32::MAX] {
            for target in [0u32, 0xffff_fffc, 0x1234_5678] {
                for mismatch in 0..2 {
                    for unaligned in 0..2 {
                        let base = target.wrapping_sub(index.wrapping_mul(120));
                        inputs.push(packet([
                            count,
                            count ^ mismatch,
                            base,
                            index,
                            3,
                            0x21,
                            unaligned,
                            4,
                        ]));
                    }
                }
            }
        }
    }
    for (input, (expected_eax, expected)) in inputs.iter().zip(original(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), expected_eax);
        assert_eq!(actual, expected, "input {:02x?}", &input[..REQUEST]);
    }
}

#[test]
#[ignore = "requires GOG ArealMap.dll and the x86 System row oracle"]
fn generated_cases_match_original() {
    let bits = prop_oneof![
        3 => proptest::sample::select(vec![0, 1, 2, 0x7fff_ffff, 0x8000_0000, u32::MAX]),
        2 => any::<u32>(),
    ];
    let target = prop_oneof![
        3 => proptest::sample::select(vec![0, 0xffff_fffc, 0xffff_ffff]),
        2 => any::<u32>(),
    ];
    property::compare(
        "ArealMap.dll RVA 0x20310",
        property::seed(0x20310),
        1024,
        (
            bits.clone(),
            any::<bool>(),
            0u32..5,
            bits,
            target,
            0u32..4,
            any::<u8>(),
            any::<bool>(),
            any::<u8>(),
        ),
        |(count, mismatch, index_kind, random_index, row, mutations, flags, unaligned, initial)| {
            let index = match index_kind {
                0 => 0,
                1 => count,
                2 => count.wrapping_sub(1),
                3 => u32::MAX,
                _ => random_index,
            };
            let base = row.wrapping_sub(index.wrapping_mul(120));
            packet([
                count,
                count ^ u32::from(mismatch),
                base,
                index,
                mutations,
                flags.into(),
                unaligned.into(),
                initial.into(),
            ])
        },
        original,
        run,
    );
}
