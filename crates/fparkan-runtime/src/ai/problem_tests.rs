use super::*;

const IMAGE_BASE: u32 = 0x1000_0000;
type RustCall = fn(&mut [u8]) -> u32;

// Packet length in DWORDs, including both guards and any stack arguments.
const CALLS: [(u32, usize, RustCall); 8] = [
    (0x2970, 7, |packet| {
        let words = decode_words(packet);
        list_count(words[1..6].try_into().unwrap())
    }),
    (0x4330, 81, |packet| call_constructor(packet, 1, init_query)),
    (0x4380, 67, |packet| {
        call_constructor(packet, 1, init_query_data)
    }),
    (0x43a0, 9, |packet| {
        call_constructor(packet, 1, init_query_tail)
    }),
    (0x4e50, 35, |packet| {
        let args = decode_words(&packet[..32]).try_into().unwrap();
        call_constructor(packet, 9, |object| init_problem(object, IMAGE_BASE, args))
    }),
    (0x6c80, 7, |packet| {
        call_constructor(packet, 1, |object| init_conditions(object, IMAGE_BASE))
    }),
    (0x6cd0, 7, |packet| {
        call_constructor(packet, 1, |object| init_groups(object, IMAGE_BASE))
    }),
    (0x6d60, 7, |packet| {
        let mut words = decode_words(packet);
        clear_list((&mut words[1..6]).try_into().unwrap());
        encode_words(packet, &words);
        0
    }),
];

fn inputs(word_count: usize) -> [Vec<u8>; 4] {
    let len = word_count * 4;
    [
        vec![0; len],
        vec![0xff; len],
        (0..len).map(|i| (17 + 73 * i) as u8).collect(),
        (0..len).map(|i| (165 + 3 * i) as u8).collect(),
    ]
}

fn decode_words(packet: &[u8]) -> Vec<u32> {
    packet
        .chunks_exact(4)
        .map(|bytes| u32::from_le_bytes(bytes.try_into().unwrap()))
        .collect()
}

fn encode_words(packet: &mut [u8], words: &[u32]) {
    for (bytes, word) in packet.chunks_exact_mut(4).zip(words) {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
}

fn call_constructor<const N: usize>(
    packet: &mut [u8],
    start: usize,
    init: impl FnOnce(&mut [u32; N]) -> &mut [u32; N],
) -> u32 {
    let mut words = decode_words(packet);
    let object: &mut [u32; N] = (&mut words[start..start + N]).try_into().unwrap();
    let self_ptr = object.as_ptr();
    assert_eq!(init(object).as_ptr(), self_ptr);
    encode_words(packet, &words);
    (start * 4) as u32
}

// ai.dll SHA-256 c19cd6cd31cd2896f8c4ba0f0e700dd3408aec8182daaf4863d98a7d233a2abc.
// Preserve input words in the captured output wherever the original leaves them intact.
fn recorded_output(rva: u32, vector: usize, words: &mut [u32]) -> u32 {
    const CONDITIONS: [u32; 5] = [0x1003_449c, 0, 0, 0, 16];
    const GROUPS: [u32; 5] = [0x1003_44ac, 0, 0, 0, 16];
    match rva {
        0x2970 => return [0, u32::MAX, 0x34eb_a259, 0xc6c3_c0bd][vector],
        0x4330 => {
            let object = &mut words[1..80];
            object[..69].fill(0);
            object[72..].fill(0);
            object[3] = 0x204;
            object[73] = u32::MAX;
            object[78] = 0x3f80_0000;
        }
        0x4380 => {
            words[1] = 0x204;
            words[2..66].fill(0);
        }
        0x43a0 => {
            words[1] = 0;
            words[5..8].copy_from_slice(&[0, u32::MAX, 0]);
        }
        0x4e50 => {
            let object = &mut words[9..34];
            object[..13].copy_from_slice(&PROBLEM_PREFIX[vector]);
            object[13..18].copy_from_slice(&CONDITIONS);
            object[18] = 0;
            object[19..24].copy_from_slice(&GROUPS);
            object[24] = [0, u32::MAX, 0xeca3_5a11, 0xaeab_a8a5][vector];
            return 36;
        }
        0x6c80 => words[1..6].copy_from_slice(&CONDITIONS),
        0x6cd0 => words[1..6].copy_from_slice(&GROUPS),
        0x6d60 => {
            words[2] = 0;
            return 0;
        }
        _ => unreachable!("unrecorded ai.dll RVA {rva:#x}"),
    }
    4
}

const PROBLEM_PREFIX: [[u32; 13]; 4] = [
    [0, 0, 0, 0, u32::MAX, 0, 0, 0, 0, 0, 0, 0, 0],
    [
        u32::MAX,
        u32::MAX,
        u32::MAX,
        u32::MAX,
        u32::MAX,
        u32::MAX,
        0,
        0,
        0,
        u32::MAX,
        u32::MAX,
        u32::MAX,
        0xffff_ff00,
    ],
    [
        0x10c7_7e35,
        0xa057_0ec5,
        0xc47b_32e9,
        0xe89f_560d,
        u32::MAX,
        0x34eb_a259,
        0,
        0,
        0,
        0x580f_c67d,
        0x580f_c67d,
        0x7c33_eaa1,
        0xe097_4e00,
    ],
    [
        0xbab7_b4b1,
        0xeae7_e4e1,
        0xf6f3_f0ed,
        0x02ff_fcf9,
        u32::MAX,
        0xc6c3_c0bd,
        0,
        0,
        0,
        0xd2cf_ccc9,
        0xd2cf_ccc9,
        0xdedb_d8d5,
        0xaaa7_a400,
    ],
];

#[test]
fn problem_functions_match_recorded_gog_vectors() {
    for (rva, word_count, rust) in CALLS {
        for (vector, mut packet) in inputs(word_count).into_iter().enumerate() {
            let mut expected = decode_words(&packet);
            let result = recorded_output(rva, vector, &mut expected);
            let context = format!("ai.dll RVA {rva:#x}, vector {vector}");
            assert_eq!(rust(&mut packet), result, "{context}: return value");
            assert_eq!(decode_words(&packet), expected, "{context}: packet memory");
        }
    }
}

#[test]
#[ignore = "requires the original 32-bit GOG ai.dll"]
fn problem_functions_match_gog_dll() {
    for (rva, word_count, rust) in CALLS {
        super::oracle::compare_abi("ai.dll", rva, 0, "aiproblem", &inputs(word_count), rust);
    }
}
