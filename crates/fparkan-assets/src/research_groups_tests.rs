use super::{ResearchRelations, ResearchTrfDocument, TRF2, TRF4};
use std::sync::Arc;

#[path = "../../../tools/oracle/compare.rs"]
mod oracle;

type GroupGetter = fn(&ResearchTrfDocument, i32, &mut u32) -> u32;
type GroupVectors = (u32, GroupGetter, [(u32, u32); INDICES.len()]);

const INITIAL_COUNT: u32 = 0xa5a5_5a5a;
const UNTOUCHED: (u32, u32) = (0, INITIAL_COUNT);
const INDICES: [i32; 7] = [i32::MIN, -1, 0, 1, 2, 3, i32::MAX];
const GETTERS: [GroupVectors; 2] = [
    (
        0x2cf0,
        ResearchTrfDocument::trf2_group,
        [
            UNTOUCHED,
            UNTOUCHED,
            (0x1234_5678, 2),
            (0, 0),
            (0xf123_4567, 0xffff_ffff),
            UNTOUCHED,
            UNTOUCHED,
        ],
    ),
    (
        0x2d20,
        ResearchTrfDocument::trf4_group,
        [
            UNTOUCHED,
            UNTOUCHED,
            (0xcafe_babe, 0),
            (0, 0x8000_0001),
            UNTOUCHED,
            UNTOUCHED,
            UNTOUCHED,
        ],
    ),
];

fn inputs() -> Vec<Vec<u8>> {
    let mut inputs = Vec::new();
    for (trf2_count, trf4_count) in [(3_i32, 2_i32), (0, 0), (-1, -1)] {
        for index in INDICES {
            let mut packet = vec![0; 0x7c];
            packet[0..4].copy_from_slice(&index.to_le_bytes());
            packet[4..8].copy_from_slice(&INITIAL_COUNT.to_le_bytes());
            packet[0x44..0x48].copy_from_slice(&trf2_count.to_le_bytes());
            packet[0x48..0x4c].copy_from_slice(&0x54_u32.to_le_bytes());
            packet[0x4c..0x50].copy_from_slice(&trf4_count.to_le_bytes());
            packet[0x50..0x54].copy_from_slice(&0x6c_u32.to_le_bytes());

            let words = [
                2_u32,
                0x1234_5678,
                0,
                0,
                0xffff_ffff,
                0xf123_4567,
                0,
                0xcafe_babe,
                0x8000_0001,
                0,
            ];
            for (slot, word) in packet[0x54..].as_chunks_mut::<4>().0.iter_mut().zip(words) {
                *slot = word.to_le_bytes();
            }
            inputs.push(packet);
        }
    }
    inputs
}

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn relations(
    bytes: &[u8],
    count_offset: usize,
    entries: usize,
    table_id: u32,
) -> ResearchRelations {
    let table_offset = word(bytes, count_offset + 4) as usize;
    let groups = (0..entries)
        .map(|index| {
            let offset = table_offset + index * 8;
            [word(bytes, offset), word(bytes, offset + 4)]
        })
        .collect();
    ResearchRelations {
        table_id,
        group_count: word(bytes, count_offset) as i32,
        groups,
        stream_base: 0,
        indices: Vec::new(),
    }
}

fn call_rust(bytes: &mut [u8], getter: GroupGetter) -> u32 {
    let archive =
        crate::decode_nres_payload(Arc::from(&b"NRes\0\x01\0\0\0\0\0\0\x10\0\0\0"[..])).unwrap();
    let document = ResearchTrfDocument {
        archive,
        records: Vec::new(),
        flags: Vec::new(),
        aliases: Vec::new(),
        name_pool: Vec::new(),
        relation_2_3: relations(bytes, 0x44, 3, TRF2),
        relation_4_5: relations(bytes, 0x4c, 2, TRF4),
    };
    let index = word(bytes, 0) as i32;
    let mut count = word(bytes, 4);
    let address = getter(&document, index, &mut count);
    bytes[4..8].copy_from_slice(&count.to_le_bytes());
    address
}

#[test]
fn research_group_getters_match_saved_original_vectors() {
    let inputs = inputs();
    for (rva, getter, expected) in GETTERS {
        for (vector, input) in inputs.iter().enumerate() {
            let (address, count) = expected.get(vector).copied().unwrap_or(UNTOUCHED);
            let mut actual = input.clone();
            let mut expected_bytes = input.clone();
            expected_bytes[4..8].copy_from_slice(&count.to_le_bytes());
            assert_eq!(
                call_rust(&mut actual, getter),
                address,
                "RVA {rva:#x}, vector {vector}"
            );
            assert_eq!(actual, expected_bytes, "RVA {rva:#x}, vector {vector}");
        }
    }
}

#[test]
#[ignore = "requires the original GOG MisLoad.dll"]
fn research_group_getters_match_original_dll() {
    let inputs = inputs();
    for (rva, getter, _) in GETTERS {
        oracle::compare_abi("MisLoad.dll", rva, 0, "trfgroups", &inputs, |bytes| {
            call_rust(bytes, getter)
        });
    }
}
