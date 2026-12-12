use crate::{
    oracle::{compare, compare_abi},
    terrain::sky::*,
};

type Init = fn(&mut [u32; 9]) -> u32;

// The oracle reports zero as EAX for void calls.
macro_rules! void_init {
    ($init:path) => {
        |words| {
            $init(words);
            0
        }
    };
}

// Terrain.dll (GOG), SHA-256
// af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
// The packet RVA starts four bytes before the nine global words.
const CHAINS: [(u32, [(u32, Init); 9]); 5] = [
    (
        0x72de8,
        [
            (0x3e230, void_init!(init_3e230)),
            (0x3e250, void_init!(init_3e250)),
            (0x3e270, void_init!(init_3e270)),
            (0x3e280, void_init!(init_3e280)),
            (0x3e2a0, void_init!(init_3e2a0)),
            (0x3e2d0, void_init!(init_3e2d0)),
            (0x3e2f0, void_init!(init_3e2f0)),
            (0x3e310, void_init!(init_3e310)),
            (0x3e330, init_3e330),
        ],
    ),
    (
        0x72ee0,
        [
            (0x43150, void_init!(init_43150)),
            (0x43170, void_init!(init_43170)),
            (0x43190, void_init!(init_43190)),
            (0x431a0, void_init!(init_431a0)),
            (0x431c0, void_init!(init_431c0)),
            (0x431f0, void_init!(init_431f0)),
            (0x43210, void_init!(init_43210)),
            (0x43230, void_init!(init_43230)),
            (0x43250, init_43250),
        ],
    ),
    (
        0x73034,
        [
            (0x43db0, void_init!(init_43db0)),
            (0x43dd0, void_init!(init_43dd0)),
            (0x43df0, void_init!(init_43df0)),
            (0x43e00, void_init!(init_43e00)),
            (0x43e20, void_init!(init_43e20)),
            (0x43e50, void_init!(init_43e50)),
            (0x43e70, void_init!(init_43e70)),
            (0x43e90, void_init!(init_43e90)),
            (0x43eb0, init_43eb0),
        ],
    ),
    (
        0x7322c,
        [
            (0x47150, void_init!(init_47150)),
            (0x47170, void_init!(init_47170)),
            (0x47190, void_init!(init_47190)),
            (0x471a0, void_init!(init_471a0)),
            (0x471c0, void_init!(init_471c0)),
            (0x471f0, void_init!(init_471f0)),
            (0x47210, void_init!(init_47210)),
            (0x47230, void_init!(init_47230)),
            (0x47250, init_47250),
        ],
    ),
    (
        0x7336c,
        [
            (0x49a30, void_init!(init_49a30)),
            (0x49a50, void_init!(init_49a50)),
            (0x49a70, void_init!(init_49a70)),
            (0x49a80, void_init!(init_49a80)),
            (0x49aa0, void_init!(init_49aa0)),
            (0x49ad0, void_init!(init_49ad0)),
            (0x49af0, void_init!(init_49af0)),
            (0x49b10, void_init!(init_49b10)),
            (0x49b30, init_49b30),
        ],
    ),
];

// Words recorded after all nine calls starting from zero, in memory order.
const INITIALIZED: [u32; 9] = [
    0x00000410, 0x461c4000, 0x4631d2eb, 0x459c4000, 0x47055e30, 0x3f490fd0, 0x40c90fd0, 0x3fc90fd0,
    0x3ea2f98c,
];

const DIRTY_INPUTS: [u32; 20] = [
    0x00000000, 0x80000000, 0x00000001, 0x807fffff, 0x00800000, 0x3fc90fd0, 0x3f490fd0, 0x3f490fdb,
    0x3f800000, 0xbf123456, 0x3fc00000, 0x47150aeb, 0x5f800000, 0x7f7fffff, 0x7f800000, 0xff800000,
    0x7fc12345, 0x7f801234, 0xffc12345, 0xffffffff,
];

// Output words recorded from each DLL call, in DIRTY_INPUTS order.
const HALF_OUTPUT: [u32; 20] = [
    0x00000000, 0x80000000, 0x00000000, 0x80400000, 0x00400000, 0x3f490fd0, 0x3ec90fd0, 0x3ec90fdb,
    0x3f000000, 0xbe923456, 0x3f400000, 0x46950aeb, 0x5f000000, 0x7effffff, 0x7f800000, 0xff800000,
    0x7fc12345, 0x7fc01234, 0xffc12345, 0xffffffff,
];
const SIN_SCALE_OUTPUT: [u32; 20] = [
    0x7f800000, 0x7f800000, 0x7f800000, 0x7f800000, 0x7f800000, 0x461c400d, 0x47055e30, 0x47055e22,
    0x46a9f2da, 0x47762452, 0x462824e0, 0x459f3ef6, 0x069c4000, 0x00000000, 0xffc00000, 0xffc00000,
    0x7fc12345, 0x7fc01234, 0xffc12345, 0xffffffff,
];
const THIRD_OUTPUT: [u32; 20] = [
    0x00000000, 0x80000000, 0x00000000, 0x802aaaaa, 0x002aaaab, 0x3f060a8b, 0x3e860a8b, 0x3e860a92,
    0x3eaaaaab, 0xbe42f073, 0x3f000000, 0x4646b93a, 0x5eaaaaab, 0x7eaaaaaa, 0x7f800000, 0xff800000,
    0x7fc12345, 0x7fc01234, 0xffc12345, 0xffffffff,
];

fn write_word(packet: &mut [u8], index: usize, word: u32) {
    let start = 4 + 4 * index;
    packet[start..start + 4].copy_from_slice(&word.to_le_bytes());
}

fn vectors(step: usize) -> impl Iterator<Item = ([u8; 44], [u8; 44])> {
    let output_word = 8 - step;
    let mut clean_input = [0; 44];
    for (index, word) in INITIALIZED.into_iter().enumerate().skip(output_word + 1) {
        write_word(&mut clean_input, index, word);
    }
    let mut clean_output = clean_input;
    write_word(&mut clean_output, output_word, INITIALIZED[output_word]);

    let (input_word, outputs) = match step {
        3 => (7, HALF_OUTPUT),
        4 => (5, SIN_SCALE_OUTPUT),
        6 => (4, THIRD_OUTPUT),
        _ => (output_word, [INITIALIZED[output_word]; 20]),
    };
    let dirty_vectors =
        DIRTY_INPUTS
            .into_iter()
            .zip(outputs)
            .map(move |(input_value, output_value)| {
                let mut input = std::array::from_fn(|index| ((0x5d + 37 * index) % 256) as u8);
                write_word(&mut input, input_word, input_value);
                let mut output = input;
                write_word(&mut output, output_word, output_value);
                (input, output)
            });
    std::iter::once((clean_input, clean_output)).chain(dirty_vectors)
}

fn apply(init: Init, packet: &mut [u8]) -> u32 {
    let mut words = std::array::from_fn(|index| {
        let start = 4 + 4 * index;
        u32::from_le_bytes(packet[start..start + 4].try_into().unwrap())
    });
    let eax = init(&mut words);
    for (index, word) in words.into_iter().enumerate() {
        write_word(packet, index, word);
    }
    eax
}

#[test]
fn sky_initializers_match_recorded_vectors() {
    for (_, chain) in CHAINS {
        for (step, (rva, init)) in chain.into_iter().enumerate() {
            let expected_eax = if step == 8 { 0x410 } else { 0 };
            for (index, (mut packet, expected)) in vectors(step).enumerate() {
                let eax = apply(init, &mut packet);
                assert_eq!(eax, expected_eax, "RVA {rva:#07x}, vector {index}, EAX");
                assert_eq!(packet, expected, "RVA {rva:#07x}, vector {index}, memory");
            }
        }
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn sky_initializers_match_original() {
    for (packet_rva, chain) in CHAINS {
        for (step, (rva, init)) in chain.into_iter().enumerate() {
            let inputs: Vec<_> = vectors(step).map(|(input, _)| input.to_vec()).collect();
            let rust = |packet: &mut [u8]| apply(init, packet);
            if step == 8 {
                compare("Terrain.dll", rva, packet_rva, &inputs, rust);
            } else {
                compare_abi("Terrain.dll", rva, packet_rva, "global", &inputs, rust);
            }
        }
    }
}
