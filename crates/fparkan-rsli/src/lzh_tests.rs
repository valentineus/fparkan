use super::LzhDecoder;

#[path = "../../../tools/oracle/compare.rs"]
mod oracle;

const START: u32 = 0x1afe0;
const UPDATE: u32 = 0x1b0ae;
const CODE_BYTES: usize = 256 * 4;
const LENGTH_BYTES: usize = 256;
pub(super) const TABLE_BYTES: usize = 10_064;
const ROOT: u32 = 626;
const ROOT_FREQUENCY_OFFSET: usize = CODE_BYTES + LENGTH_BYTES + ROOT as usize * 4;
const MIX: &[u16] = &[0, 313, 256, 65, 65, 0, 66, 313, 65, 258, 2];

#[test]
fn recorded_lzh_tree_vectors() {
    for (index, (input, frequency, hash)) in vectors().into_iter().enumerate() {
        let mut actual = input.clone();
        let eax = run(&mut actual);
        let root_frequency = u32::from_le_bytes(
            actual[ROOT_FREQUENCY_OFFSET..ROOT_FREQUENCY_OFFSET + 4]
                .try_into()
                .unwrap(),
        );
        let state_hash = fnv1a(&actual[..TABLE_BYTES]);
        assert_eq!(eax, ROOT, "vector {index}: EAX");
        assert_eq!(root_frequency, frequency, "vector {index}: root frequency");
        assert_eq!(state_hash, hash, "vector {index}: FNV-1a of the state");
        assert!(
            actual[TABLE_BYTES..] == input[TABLE_BYTES..],
            "vector {index}: input symbols changed"
        );
    }
}

#[test]
#[ignore = "requires the original GOG Ngi32.dll and the native oracle"]
fn gog_lzh_tree_vectors() {
    let [start, updates @ ..] = vectors().map(|(input, _, _)| input);
    oracle::compare_abi("Ngi32.dll", START, 0x3b94c, "lzhtree", &[start], run);
    oracle::compare_abi("Ngi32.dll", UPDATE, 0x3b94c, "lzhtree", &updates, run);
}

// Ngi32.dll (GOG), SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
fn vectors() -> [(Vec<u8>, u32, u64); 9] {
    let all: [u16; 314] = std::array::from_fn(|symbol| symbol as u16);
    let cases: [(usize, &[u16], u32, u64); 9] = [
        (0, &[], 314, 0xd91f_ea7b_4fcc_e787),
        (1, &[0], 315, 0xc083_6b31_13e4_83cc),
        (1, &[313], 315, 0xb010_c1bc_70ab_7634),
        (11, MIX, 325, 0x292f_c9a7_d30e_7436),
        (314, &all, 628, 0x4bbc_85a2_feaa_4386),
        (32_454, MIX, 32_768, 0x8063_3706_0bb4_dacd),
        (32_455, MIX, 16_540, 0x9dd0_42e5_d92a_62f6),
        (32_455, &all, 16_441, 0xf4d9_4613_77db_f421),
        (65_000, MIX, 16_627, 0x3758_5423_7da0_d0d9),
    ];
    cases.map(|(count, pattern, frequency, hash)| {
        let mut packet = vec![0xa5; TABLE_BYTES + 2 * count];
        for (slot, symbol) in packet[TABLE_BYTES..]
            .chunks_exact_mut(2)
            .zip(pattern.iter().cycle())
        {
            slot.copy_from_slice(&symbol.to_le_bytes());
        }
        (packet, frequency, hash)
    })
}

fn run(packet: &mut [u8]) -> u32 {
    let (tables, symbols) = packet.split_at_mut(TABLE_BYTES);
    assert_eq!(symbols.len() % 2, 0);
    let mut decoder = LzhDecoder::new();
    let tables: &mut [u8; TABLE_BYTES] = tables.try_into().unwrap();
    read_tables(tables, &mut decoder);

    let mut eax = decoder.start_huff();
    for symbol in symbols.chunks_exact(2) {
        eax = decoder.update(u16::from_le_bytes(symbol.try_into().unwrap()) as usize);
    }

    write_tables(&decoder, tables);
    eax
}

pub(super) fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

pub(super) fn read_tables(tables: &[u8; TABLE_BYTES], decoder: &mut LzhDecoder) {
    let (codes, rest) = tables.split_at(CODE_BYTES);
    let (lengths, tree) = rest.split_at(LENGTH_BYTES);
    decoder.d_len.copy_from_slice(lengths);
    let words = decoder
        .d_code
        .iter_mut()
        .chain(&mut decoder.freq)
        .chain(&mut decoder.parent)
        .chain(&mut decoder.son);
    for (word, slot) in words.zip(codes.chunks_exact(4).chain(tree.chunks_exact(4))) {
        *word = u32::from_le_bytes(slot.try_into().unwrap());
    }
}

pub(super) fn write_tables(decoder: &LzhDecoder, tables: &mut [u8; TABLE_BYTES]) {
    let (codes, rest) = tables.split_at_mut(CODE_BYTES);
    let (lengths, tree) = rest.split_at_mut(LENGTH_BYTES);
    lengths.copy_from_slice(&decoder.d_len);
    let words = decoder
        .d_code
        .iter()
        .chain(&decoder.freq)
        .chain(&decoder.parent)
        .chain(&decoder.son);
    for (slot, word) in codes
        .chunks_exact_mut(4)
        .chain(tree.chunks_exact_mut(4))
        .zip(words)
    {
        slot.copy_from_slice(&word.to_le_bytes());
    }
}
