use crate::{
    oracle::compare_abi,
    terrain::sun::{
        init_angle_15, init_cos_15, init_cos_30, init_cos_60, init_glare_scale, init_height_scale,
    },
};

type Init = fn(&mut [u32; 6]);

// Terrain.dll (GOG), SHA-256
// af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
// The packet RVA starts four bytes before the six global words.
const PACKET_RVA: u32 = 0x73350;
const INITIALIZERS: [(u32, Init); 6] = [
    (0x4a710, init_angle_15),
    (0x4a730, init_cos_15),
    (0x4a740, init_glare_scale),
    (0x4a760, init_cos_30),
    (0x4a780, init_cos_60),
    (0x4a7a0, init_height_scale),
];

// Words recorded after all six calls starting from zero, in memory order.
const INITIALIZED: [u32; 6] = [
    0x402ed9fb, 0x3f00000c, 0x3f5db3db, 0x41eac841, 0x3f7746eb, 0x3e860a8b,
];

const DIRTY_INPUTS: [u32; 22] = [
    0x00000000, 0x80000000, 0x00000001, 0x807fffff, 0x00800000, 0x3e860a8b, 0x3f7746eb, 0x3f7746ea,
    0x3f5db3db, 0x3f00000c, 0x3f7fffff, 0x3f800000, 0x3f800001, 0xbf800000, 0x5f000000, 0x7f7fffff,
    0x7f800000, 0xff800000, 0x7fc12345, 0x7f801234, 0xffc12345, 0xffffffff,
];

// Output words recorded from the DLL calls, in DIRTY_INPUTS order.
const COS_15_OUTPUT: [u32; 22] = [
    0x3f800000, 0x3f800000, 0x3f800000, 0x3f800000, 0x3f800000, 0x3f7746eb, 0x3f119368, 0x3f119369,
    0x3f25da19, 0x3f60a93a, 0x3f0a5141, 0x3f0a5140, 0x3f0a513f, 0x3f0a5140, 0x5f000000, 0x7f7fffff,
    0xffc00000, 0xffc00000, 0x7fc12345, 0x7fc01234, 0xffc12345, 0xffffffff,
];
const GLARE_SCALE_OUTPUT: [u32; 22] = [
    0x3f800000, 0x3f800000, 0x3f800000, 0x3f800000, 0x3f800000, 0x3fad6502, 0x41eac841, 0x41eac826,
    0x40eeda06, 0x4000000c, 0x4b800000, 0x7f800000, 0xcb000000, 0x3f000000, 0xa0000000, 0x80200000,
    0x80000000, 0x00000000, 0x7fc12345, 0x7fc01234, 0xffc12345, 0xffffffff,
];
const HEIGHT_SCALE_OUTPUT: [u32; 22] = [
    0x7f800000, 0xff800000, 0x7e800000, 0xfe000001, 0xc0747651, 0xbfb5c914, 0x4b800000, 0x412028ed,
    0x402ed9fb, 0xc000000d, 0xcb800000, 0xcb000000, 0x3f000000, 0xa0000000, 0x80200000, 0x80000000,
    0x00000000, 0x7fc12345, 0x7fc12345, 0xffc12345, 0xffffffff, 0xffffffff,
];

fn write_word(packet: &mut [u8], index: usize, word: u32) {
    let start = 4 + 4 * index;
    packet[start..start + 4].copy_from_slice(&word.to_le_bytes());
}

fn vectors(step: usize) -> impl Iterator<Item = ([u8; 44], [u8; 44])> {
    let output_word = 5 - step;
    let mut clean_input = [0; 44];
    for (index, word) in INITIALIZED.into_iter().enumerate().skip(output_word + 1) {
        write_word(&mut clean_input, index, word);
    }
    let mut clean_output = clean_input;
    write_word(&mut clean_output, output_word, INITIALIZED[output_word]);

    let input_word = [5, 5, 4, 2, 1, 2][step];
    let outputs = match step {
        1 => COS_15_OUTPUT,
        2 => GLARE_SCALE_OUTPUT,
        5 => HEIGHT_SCALE_OUTPUT,
        _ => [INITIALIZED[output_word]; DIRTY_INPUTS.len()],
    };
    let dirty_vectors = DIRTY_INPUTS.into_iter().zip(outputs).enumerate().map(
        move |(index, (input_value, output_value))| {
            let mut input = std::array::from_fn(|offset| ((0x5d + 37 * offset) % 256) as u8);
            write_word(&mut input, input_word, input_value);
            if step == 5 {
                let next = DIRTY_INPUTS[(index + 1) % DIRTY_INPUTS.len()];
                write_word(&mut input, 1, next);
            }
            let mut output = input;
            write_word(&mut output, output_word, output_value);
            (input, output)
        },
    );
    std::iter::once((clean_input, clean_output)).chain(dirty_vectors)
}

fn apply(init: Init, packet: &mut [u8]) {
    let mut words = std::array::from_fn(|index| {
        let start = 4 + 4 * index;
        u32::from_le_bytes(packet[start..start + 4].try_into().unwrap())
    });
    init(&mut words);
    for (index, word) in words.into_iter().enumerate() {
        write_word(packet, index, word);
    }
}

#[test]
fn sun_initializers_match_recorded_vectors() {
    for (step, (rva, init)) in INITIALIZERS.into_iter().enumerate() {
        for (index, (mut packet, expected)) in vectors(step).enumerate() {
            apply(init, &mut packet);
            assert_eq!(packet, expected, "RVA {rva:#07x}, vector {index}, memory");
        }
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn sun_initializers_match_original() {
    for (step, (rva, init)) in INITIALIZERS.into_iter().enumerate() {
        let inputs: Vec<_> = vectors(step).map(|(input, _)| input.to_vec()).collect();
        compare_abi(
            "Terrain.dll",
            rva,
            PACKET_RVA,
            "global",
            &inputs,
            |packet| {
                apply(init, packet);
                0
            },
        );
    }
}
