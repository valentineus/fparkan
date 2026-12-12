use super::*;

const IMAGE_BASE: u32 = 0x1000_0000;
const ENTRIES: [u32; 8] = [
    0x43c0, 0x4420, 0x4460, 0x4490, 0x44b0, 0x4510, 0x4520, 0x4790,
];

fn call(rva: u32, packet: &mut [u8]) -> u32 {
    let mut words: Vec<u32> = packet
        .chunks_exact(4)
        .map(|bytes| u32::from_le_bytes(bytes.try_into().unwrap()))
        .collect();
    let eax = if rva == 0x4790 {
        let list: &mut [u32; 5] = (&mut words[1..6]).try_into().unwrap();
        let self_ptr = list.as_ptr();
        assert_eq!(init_record_list(list, IMAGE_BASE).as_ptr(), self_ptr);
        4
    } else {
        let (prefix, tail) = words.split_at_mut(9);
        let source: &[u32; 8] = prefix[..8].try_into().unwrap();
        let record: &mut [u32; 8] = (&mut tail[..8]).try_into().unwrap();
        let self_ptr = record.as_ptr();
        let result = match rva {
            0x43c0 => Some(init_record(record, IMAGE_BASE)),
            0x4420 => Some(copy_record(record, IMAGE_BASE, source)),
            0x4460 => Some(init_record_with(record, IMAGE_BASE, source[1], source[2])),
            0x4490 => return record_id_equal(record, source),
            0x44b0 => Some(assign_record(record, source)),
            0x4510 => {
                clear_record_list(record);
                None
            }
            0x4520 => {
                reset_record(record);
                None
            }
            _ => unreachable!("unrecorded ai.dll RVA {rva:#x}"),
        };
        if let Some(result) = result {
            assert_eq!(result.as_ptr(), self_ptr);
            36
        } else {
            0
        }
    };
    write_packet(packet, &words);
    eax
}

fn write_packet(packet: &mut [u8], words: &[u32]) {
    for (bytes, word) in packet.chunks_exact_mut(4).zip(words) {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
}

fn packet_bytes(words: &[u32]) -> Vec<u8> {
    words.iter().copied().flat_map(u32::to_le_bytes).collect()
}

struct Vector {
    input: Vec<u8>,
    output: Vec<u8>,
    eax: u32,
}

// GOG ai.dll SHA-256 c19cd6cd31cd2896f8c4ba0f0e700dd3408aec8182daaf4863d98a7d233a2abc.
fn recorded_vectors(rva: u32) -> Vec<Vector> {
    const FIRST_GUARD: u32 = 0x1122_3344;
    const LAST_GUARD: u32 = 0x8877_6655;
    const RECORD_VTABLE: u32 = 0x1003_43f4;
    const LIST_VTABLE: u32 = 0x1003_43f8;
    const SOURCE_OWNER: u32 = 0x1234_5678;
    const RECORD_OWNER: u32 = 0xabcd_ef01;
    const EMPTY_LIST: [u32; 5] = [LIST_VTABLE, 0, 0, 0, 16];
    if rva == 0x4790 {
        let mut output = [FIRST_GUARD, 1, 2, 3, 4, 5, LAST_GUARD];
        let input = packet_bytes(&output);
        output[1..6].copy_from_slice(&EMPTY_LIST);
        return vec![Vector {
            input,
            output: packet_bytes(&output),
            eax: 4,
        }];
    }

    [
        (0xc0de_1234, 0xc0de_1234, 0xc0de_1201),
        (0xc0de_1235, 0xc0de_1234, 0xc0de_1200),
        (u32::MAX, u32::MAX, 0xffff_ff01),
    ]
    .into_iter()
    .map(|(source_id, record_id, comparison)| {
        let mut output = [
            RECORD_VTABLE,
            SOURCE_OWNER,
            source_id,
            LIST_VTABLE,
            3,
            0x10,
            0x0071_0000,
            0x10,
            FIRST_GUARD,
            RECORD_VTABLE,
            RECORD_OWNER,
            record_id,
            LIST_VTABLE,
            7,
            0x20,
            0x0071_2340,
            0x55,
            LAST_GUARD,
        ];
        if matches!(rva, 0x43c0 | 0x4420 | 0x4460) {
            output[9] = 0xddcc_bbaa;
            output[12] = 0xaabb_ccdd;
        }
        let input = packet_bytes(&output);

        let eax = match rva {
            0x43c0 => {
                output[9..12].copy_from_slice(&[RECORD_VTABLE, 0, u32::MAX]);
                output[12..17].copy_from_slice(&EMPTY_LIST);
                36
            }
            0x4420 | 0x4460 => {
                output[9..12].copy_from_slice(&[RECORD_VTABLE, SOURCE_OWNER, source_id]);
                output[12..17].copy_from_slice(&EMPTY_LIST);
                36
            }
            0x4490 => comparison,
            0x44b0 => {
                output[10..12].copy_from_slice(&[SOURCE_OWNER, source_id]);
                output[13] = 0;
                36
            }
            0x4510 => {
                output[13] = 0;
                0
            }
            0x4520 => {
                output[11] = u32::MAX;
                output[13] = 0;
                0
            }
            _ => unreachable!("unrecorded ai.dll RVA {rva:#x}"),
        };
        Vector {
            input,
            output: packet_bytes(&output),
            eax,
        }
    })
    .collect()
}

#[test]
fn record_functions_match_recorded_gog_vectors() {
    for rva in ENTRIES {
        for (index, vector) in recorded_vectors(rva).into_iter().enumerate() {
            let mut packet = vector.input;
            let result = call(rva, &mut packet);
            let context = format!("ai.dll RVA {rva:#x}, vector {index}");
            assert_eq!(result, vector.eax, "{context}: return value");
            assert_eq!(packet, vector.output, "{context}: packet memory");
        }
    }
}

#[test]
#[ignore = "requires the original 32-bit GOG ai.dll"]
fn record_functions_match_gog_dll() {
    for rva in ENTRIES {
        let inputs: Vec<_> = recorded_vectors(rva)
            .into_iter()
            .map(|vector| vector.input)
            .collect();
        super::oracle::compare_abi("ai.dll", rva, 0, "aiproblem", &inputs, |packet| {
            call(rva, packet)
        });
    }
}
