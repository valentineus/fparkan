use crate::{
    oracle::compare_abi,
    terrain::sun_params::{
        params_0c, params_10_14, params_18, params_1c, params_20, params_24, params_28,
        query_from_params, query_interface, set_param, sun_14,
    },
};

// Terrain.dll (GOG), SHA-256
// af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
const VTABLE_RVA: u32 = 0x660e0;
const RVAS: [u32; 11] = [
    0x4b680, 0x4bd20, 0x4b6b0, 0x43790, 0xfe20, 0x41860, 0x45b70, 0x437a0, 0x437c0, 0x437b0,
    0x41850,
];

type Packet = [u8; 2560];
const OUTPUT: usize = 12;
const OBJECT: usize = 20;
const OBJECT_SIZE: usize = 0x9e8;
const SELF_VA: u32 = 0x12345678;

struct Vector {
    input: Packet,
    expected: Packet,
    eax: u32,
}

fn read_word(packet: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(packet[offset..offset + 4].try_into().unwrap())
}

fn write_word(packet: &mut [u8], offset: usize, word: u32) {
    packet[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
}

fn input_packet(self_va: u32, index: u32) -> Packet {
    let mut packet = std::array::from_fn(|offset| ((0x35 + 97 * offset) % 256) as u8);
    write_word(&mut packet, 0, self_va);
    write_word(&mut packet, 4, index);
    packet
}

fn query_vectors(outputs: [u32; 5]) -> Vec<Vector> {
    let mut vectors = Vec::new();
    for (self_va, output) in [0, 4, SELF_VA, 0xfffffffc, 0xffffffff]
        .into_iter()
        .zip(outputs)
    {
        for index in [0, 7, 8, 65543, 0xffffffff] {
            let input = input_packet(self_va, index);
            let mut expected = input;
            if index == 7 {
                write_word(&mut expected, OUTPUT, output);
            }
            vectors.push(Vector {
                input,
                expected,
                eax: u32::from(index == 7),
            });
        }
    }
    vectors
}

fn setter_vectors() -> Vec<Vector> {
    const INDICES: [u32; 14] = [
        0, 1, 2, 3, 4, 5, 6, 7, 65535, 65536, 65543, 0xffff0001, 0xffff0006, 0xffffffff,
    ];
    const VALUES: [u32; 8] = [
        0, 0x80000000, 1, 0x3fa12345, 0x7f800000, 0x7f801234, 0xffc00011, 0xffffffff,
    ];
    const FLOAT_OUTPUTS: [u32; 8] = [
        0, 0x80000000, 1, 0x3fa12345, 0x7f800000, 0x7fc01234, 0xffc00011, 0xffffffff,
    ];
    const FIELD_OFFSETS: [usize; 7] = [0x84, 0x88, 0x8c, 0x94, 0x98, 0x95c, 0x964];

    let mut vectors = Vec::new();
    for index in INDICES {
        let param = index & 0xffff;
        for (value, float_output) in VALUES.into_iter().zip(FLOAT_OUTPUTS) {
            let mut input = input_packet(SELF_VA, index);
            write_word(&mut input, 8, value);
            let mut expected = input;
            if let Some(&offset) = FIELD_OFFSETS.get(param as usize) {
                let output = if param <= 4 { float_output } else { value };
                write_word(&mut expected, OBJECT + offset, output);
            }
            let eax = match param {
                0 | 3 => SELF_VA,
                5 => value,
                _ => param,
            };
            vectors.push(Vector {
                input,
                expected,
                eax,
            });
        }
    }
    vectors
}

fn unchanged_vectors(eax: u32) -> Vec<Vector> {
    [0, 1, 7, 65543, 0xffffffff]
        .into_iter()
        .map(|index| {
            let input = input_packet(SELF_VA, index);
            Vector {
                input,
                expected: input,
                eax,
            }
        })
        .collect()
}

fn vectors(rva: u32) -> Vec<Vector> {
    match rva {
        0x4b680 => query_vectors([0, 8, 0x1234567c, 0, 3]),
        0x4bd20 => query_vectors([0, 0, SELF_VA, 0xfffffffc, 0xffffffff]),
        0x4b6b0 => setter_vectors(),
        0x43790 | 0x437c0 => unchanged_vectors(1),
        0x45b70 => unchanged_vectors(2),
        0xfe20 | 0x41860 | 0x437a0 | 0x437b0 | 0x41850 => unchanged_vectors(0),
        _ => unreachable!(),
    }
}

fn apply(rva: u32, packet: &mut [u8]) -> u32 {
    let self_va = read_word(packet, 0);
    let index = read_word(packet, 4);
    let value = read_word(packet, 8);
    let mut out = read_word(packet, OUTPUT);
    let mut sun: [u32; OBJECT_SIZE / 4] =
        std::array::from_fn(|word| read_word(packet, OBJECT + 4 * word));

    let eax = match rva {
        0x4b680 => query_interface(self_va, index, &mut out),
        0x4bd20 => query_from_params(self_va, index, &mut out),
        0x4b6b0 => set_param(&mut sun, self_va, index, value),
        0x43790 => params_0c(&mut sun, index, &mut out),
        0xfe20 => {
            params_10_14(&mut sun, index, &mut out);
            0
        }
        0x41860 => params_18(&mut sun, index),
        0x45b70 => params_1c(&mut sun, index),
        0x437a0 => {
            params_20(&mut sun, index);
            0
        }
        0x437c0 => params_28(&mut sun, index),
        0x437b0 => params_24(&mut sun),
        0x41850 => sun_14(&mut sun),
        _ => unreachable!(),
    };

    write_word(packet, OUTPUT, out);
    for (word, value) in sun.into_iter().enumerate() {
        write_word(packet, OBJECT + 4 * word, value);
    }
    eax
}

#[test]
fn sun_params_match_recorded_vectors() {
    for rva in RVAS {
        for (
            index,
            Vector {
                mut input,
                expected,
                eax,
            },
        ) in vectors(rva).into_iter().enumerate()
        {
            let actual_eax = apply(rva, &mut input);
            assert_eq!(actual_eax, eax, "RVA {rva:#07x}, vector {index}, EAX");
            if let Some(offset) = input.iter().zip(expected.iter()).position(|(a, b)| a != b) {
                panic!(
                    "RVA {rva:#07x}, vector {index}, byte {offset:#05x}: got {:#04x}, expected {:#04x}",
                    input[offset], expected[offset]
                );
            }
        }
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn sun_params_match_original() {
    for rva in RVAS {
        let inputs: Vec<_> = vectors(rva)
            .into_iter()
            .map(|vector| vector.input.to_vec())
            .collect();
        compare_abi(
            "Terrain.dll",
            rva,
            VTABLE_RVA,
            "sunparams",
            &inputs,
            |packet| apply(rva, packet),
        );
    }
}
