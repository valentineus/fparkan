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

fn write_words(bytes: &mut [u8], words: &[u32]) {
    assert_eq!(bytes.len(), 4 * words.len());
    for (slot, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(words) {
        *slot = word.to_le_bytes();
    }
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
    let document = ResearchTrfDocument {
        archive: empty_archive(),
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

fn empty_archive() -> crate::NresDocument {
    crate::decode_nres_payload(Arc::from(&b"NRes\0\x01\0\0\0\0\0\0\x10\0\0\0"[..])).unwrap()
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

// GOG MisLoad.dll SHA-256 c607762bb67db14ca530927c8e1347339b62b0a163ac90c708ee83142292e2bf.
const INVALID_ROW_INDICES: [i32; 4] = [i32::MIN, -1, 2, i32::MAX];
const SAVED_ROW_FLAGS: [[u32; 3]; 8] = [
    [0, 0, 0],
    [0, 1, 0],
    [1, 0, 0],
    [1, 1, 0],
    [0, 0, 1],
    [0, 1, 1],
    [1, 0, 1],
    [1, 1, 1],
];
const SAVED_ROW_WORDS: [[u32; 5]; 2] = [
    [0x1234_5678, 0x8765_4321, 0x8000_0000, 0x7f81_0000, 11],
    [0xcafe_babe, 0x1020_3040, 0x3f80_0000, 0xff80_0000, 3],
];

fn row_inputs() -> Vec<Vec<u8>> {
    INVALID_ROW_INDICES
        .into_iter()
        .map(|index| (index, 0))
        .chain((0..2).flat_map(|index| (0..8).map(move |flags| (index, flags))))
        .map(|(index, flags)| {
            let mut packet = vec![0; 184];
            packet[0..4].copy_from_slice(&index.to_le_bytes());
            packet[4..36].fill(0xa5);
            write_words(&mut packet[52..76], &[2, 76, 156, 2, 160, 168]);
            write_words(
                &mut packet[76..156],
                &[
                    0x1234_5678,
                    0x8765_4321,
                    0x8000_0000,
                    0x7f81_0000,
                    4,
                    5,
                    6,
                    7,
                    0xffff_0001,
                    9,
                    0xcafe_babe,
                    0x1020_3040,
                    0x3f80_0000,
                    0xff80_0000,
                    14,
                    15,
                    16,
                    17,
                    0xbeef_0000,
                    19,
                ],
            );
            packet[156] = flags;
            packet[157] = 248 + flags;
            write_words(&mut packet[160..168], &[0x0001_0003, 11]);
            packet[171] = b'A';
            packet[179] = b'B';
            packet
        })
        .collect()
}

fn call_read_record(bytes: &mut [u8]) -> u32 {
    let index = word(bytes, 0) as i32;
    let row_count = word(bytes, 52);
    let rows_offset = word(bytes, 56) as usize;
    let flags_offset = word(bytes, 60) as usize;
    let alias_count = word(bytes, 64);
    let aliases_offset = word(bytes, 68) as usize;
    let names_offset = word(bytes, 72) as usize;
    let name_pool = bytes[names_offset..].to_vec();
    let empty_relations = |table_id| ResearchRelations {
        table_id,
        group_count: 0,
        groups: Vec::new(),
        stream_base: 0,
        indices: Vec::new(),
    };
    let document = ResearchTrfDocument {
        archive: empty_archive(),
        records: super::read_research_rows(&bytes[rows_offset..flags_offset], row_count).unwrap(),
        flags: bytes[flags_offset..flags_offset + row_count as usize].to_vec(),
        aliases: super::read_aliases(
            &bytes[aliases_offset..names_offset],
            &name_pool,
            alias_count,
        )
        .unwrap(),
        name_pool,
        relation_2_3: empty_relations(TRF2),
        relation_4_5: empty_relations(TRF4),
    };
    let mut output = std::array::from_fn(|i| word(bytes, 4 + 4 * i));
    let result = document.read_record(index, &mut output);
    write_words(&mut bytes[4..36], &output);
    u32::from(result)
}

#[test]
fn research_record_getter_matches_saved_original_vectors() {
    for (vector, input) in row_inputs().into_iter().enumerate() {
        let index = word(&input, 0) as i32;
        let mut expected = input.clone();
        let row_words = SAVED_ROW_WORDS.get(index as usize);
        if let Some(words) = row_words {
            let flag = (vector - INVALID_ROW_INDICES.len()) % SAVED_ROW_FLAGS.len();
            write_words(&mut expected[4..16], &SAVED_ROW_FLAGS[flag]);
            write_words(&mut expected[16..36], words);
        }

        let mut actual = input;
        let label = format!("RVA 0x2aa0, vector {vector}, row {index}");
        assert_eq!(
            call_read_record(&mut actual),
            u32::from(row_words.is_some()),
            "{label}"
        );
        assert_eq!(actual, expected, "{label}");
    }
}

#[test]
#[ignore = "requires the original GOG MisLoad.dll"]
fn research_record_getter_matches_original_dll() {
    let inputs = row_inputs();
    oracle::compare_abi(
        "MisLoad.dll",
        0x2aa0,
        0,
        "trfrow",
        &inputs,
        call_read_record,
    );
}
