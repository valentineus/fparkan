use super::lzh_tests::{fnv1a, read_tables, write_tables, TABLE_BYTES};
use super::{decode, EntryId, LzhDecoder, ReadProfile, RsliMethod};
use std::path::PathBuf;
use std::sync::Arc;

#[path = "../../../tools/oracle/compare.rs"]
mod oracle;

const HEADER_BYTES: usize = 12;
const TEXT_BYTES: usize = 4156;
const STATE_BYTES: usize = TEXT_BYTES + TABLE_BYTES + 12;
const DST_OFFSET: usize = HEADER_BYTES + STATE_BYTES;
const DST_PADDING: usize = 64;

#[test]
fn decoder_fields_match_ngi32_globals() {
    use std::mem::{offset_of, size_of};
    assert_eq!(size_of::<LzhDecoder>(), STATE_BYTES);
    assert_eq!(offset_of!(LzhDecoder, text), 0);
    assert_eq!(offset_of!(LzhDecoder, d_code), 0x3b94c - 0x3a910);
    assert_eq!(offset_of!(LzhDecoder, d_len), 0x3bd4c - 0x3a910);
    assert_eq!(offset_of!(LzhDecoder, freq), 0x3be4c - 0x3a910);
    assert_eq!(offset_of!(LzhDecoder, parent), 0x3c81c - 0x3a910);
    assert_eq!(offset_of!(LzhDecoder, son), 0x3d6d0 - 0x3a910);
    assert_eq!(offset_of!(LzhDecoder, end), 0x3e09c - 0x3a910);
    assert_eq!(offset_of!(LzhDecoder, ring_pos), 0x3e0a0 - 0x3a910);
    assert_eq!(offset_of!(LzhDecoder, last_symbol), 0x3e0a4 - 0x3a910);
}

// Ngi32.dll (GOG), SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
const VECTORS: [(u32, u32, &str, u32, u64); 31] = [
    (64, 4, "", 0x2020, 0xc1b6_97c6_a9d9_4158),
    (64, 4, "00", 0x2020, 0x3f09_b1ec_6d8c_9113),
    (64, 4, "00fff1", 0x0120, 0x94b2_7b9e_e0d6_cea1),
    (64, 4, "00ff", 0x0120, 0xf02d_d888_ad87_9201),
    (64, 3, "07414243", 0x2043, 0xb717_6cd8_c7a0_9701),
    (64, 8, "0141eef6", 0x0341, 0x1b4c_1467_dbb2_0492),
    (64, 1, "000000", 0x0320, 0x87ab_e5d4_133c_9208),
    (64, 0, "0141", 0x2041, 0xdf14_fae4_70a1_2221),
    (64, 4, "0141", 0x2041, 0xa156_0033_ebad_92d9),
    (
        64,
        22,
        "ff3031323334353637ff383961626364656607676869fff0",
        0x0168,
        0xab3a_4886_72d4_bba1,
    ),
    (64, 12, "00eef0eff0", 0x002c, 0x8063_3f27_9be8_f5eb),
    (
        64,
        19,
        "ff3031323334353637ff3839616263646566036768",
        0x2068,
        0xbda6_b183_80dd_8d16,
    ),
    (128, 1, "00", 0x0074, 0x29d6_8076_3588_820f),
    (128, 0, "", 0x0074, 0x8848_dc82_86a0_67a8),
    (128, 9, "e6f3b9f1e020", 0x0043, 0x35bf_fb14_d178_3e68),
    (128, 3, "8c", 0x0020, 0x1e64_c093_063d_19c3),
    (128, 3, "8c0000", 0x0020, 0xa562_9999_c634_57e5),
    (128, 1, "c5fffc", 0x0f3c, 0x9579_ed39_0dd8_4d6c),
    (128, 3, "8cff4c", 0x0f2f, 0xbb2f_3218_fa3e_2d80),
    (128, 3, "8c2980", 0x0020, 0x06d6_2a9a_8ded_b902),
    (128, 3, "8c5440", 0x0120, 0x36da_bd9b_3a5d_11c9),
    (128, 3, "8c9210", 0x0320, 0x732f_539c_7eb6_e4cf),
    (128, 3, "8cc3e0", 0x0620, 0x1a90_3c9d_6e38_1014),
    (128, 3, "8cf2c4", 0x0c20, 0xb20c_bb9e_5520_409b),
    (128, 10, "e6c70039d18060", 0x0041, 0x841d_84dc_6714_c4f9),
    (128, 66, "8cfffa33fff8e118", 0x0020, 0x7385_57ca_5848_fff8),
    (128, 44, "e6f3b9f1", 0x0074, 0x87ec_fdfc_338c_6b98),
    (128, 64, "fffffffe", 0x0020, 0xbf0a_0fdb_6dcb_9e63),
    (128, 72, "8cfffa33fff8e118", 0x0074, 0x26b2_f9e8_9876_bdee),
    (128, 3, "c5", 0x0020, 0xa294_fe85_2e7d_2457),
    (128, 2, "e6c7", 0x0041, 0x3a81_c79f_392c_3612),
];

#[test]
fn recorded_lzss_vectors() {
    for (flags, size, src, eax, hash) in VECTORS {
        let mut input = synthetic_packet(flags, size, src);
        assert_eq!(
            run(&mut input),
            eax,
            "flags {flags}, size {size}, src {src}: EAX"
        );
        assert_eq!(
            fnv1a(&input),
            hash,
            "flags {flags}, size {size}, src {src}: FNV-1a of the packet"
        );
    }
}

#[test]
#[ignore = "requires the original GOG Ngi32.dll and the native oracle"]
fn gog_lzss_vectors() {
    let inputs = VECTORS.map(|(flags, size, src, _, _)| synthetic_packet(flags, size, src));
    compare_original(&inputs);
}

#[test]
#[ignore = "requires gamefont.rlb, sprites.lib, Ngi32.dll, and the native oracle"]
fn gog_lzss_archives() {
    let root = PathBuf::from(
        std::env::var_os("FPARKAN_CORPUS_PART1_ROOT").expect("FPARKAN_CORPUS_PART1_ROOT"),
    );
    let mut inputs = Vec::new();
    let mut outputs = Vec::new();
    for archive in ["gamefont.rlb", "sprites.lib"] {
        let bytes =
            std::fs::read(root.join(archive)).unwrap_or_else(|error| panic!("{archive}: {error}"));
        let doc = decode(Arc::from(bytes), ReadProfile::Compatible)
            .unwrap_or_else(|error| panic!("{archive}: {error}"));
        for (index, entry) in doc.entries().iter().enumerate() {
            if entry.method != RsliMethod::Lzss {
                continue;
            }
            let id = EntryId(u32::try_from(index).unwrap());
            let packed = doc.load_packed(id).expect("packed LZSS entry");
            let size = packed.meta.unpacked_size;
            let mut input = packet(packed.meta.flags as u32, size, &packed.packed);
            input[HEADER_BYTES..HEADER_BYTES + TEXT_BYTES].fill(0);
            inputs.push(input);
            outputs.push((
                format!("{archive}/{}", entry.name),
                size as usize,
                doc.load(id),
            ));
        }
    }
    assert_eq!(inputs.len(), 2);
    compare_original(&inputs);
    for (mut input, (name, size, loaded)) in inputs.into_iter().zip(outputs) {
        let mut other_tail = input.clone();
        other_tail[HEADER_BYTES + 4078..HEADER_BYTES + 4096].fill(0xa5);
        let mut other_padding = input.clone();
        *other_padding.last_mut().unwrap() = 0;
        run(&mut input);
        run(&mut other_tail);
        run(&mut other_padding);
        let range = DST_OFFSET..DST_OFFSET + size;
        let actual = &input[range.clone()];
        assert!(
            actual == &other_tail[range.clone()],
            "{name}: output depends on the previous window"
        );
        assert!(
            actual == &other_padding[range],
            "{name}: output depends on the trailing source byte"
        );
        let loaded = loaded.unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(loaded.len(), size, "{name}: decoded entry size");
        let first_difference = actual.iter().zip(&loaded).position(|(a, b)| a != b);
        assert_eq!(first_difference, None, "{name}: doc.load output differs");
    }
}

fn compare_original(inputs: &[Vec<u8>]) {
    oracle::compare_abi("Ngi32.dll", 0x1b22e, 0x3a910, "lzss", inputs, run);
}

fn synthetic_packet(flags: u32, size: u32, hex: &str) -> Vec<u8> {
    let src: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).unwrap())
        .collect();
    let mut input = packet(flags, size, &src);
    input[HEADER_BYTES + 4036..HEADER_BYTES + 4096]
        .copy_from_slice(&std::array::from_fn::<_, 60, _>(|index| index as u8 + 1));
    input
}

fn packet(flags: u32, size: u32, src: &[u8]) -> Vec<u8> {
    let src_offset = DST_OFFSET + size as usize + DST_PADDING;
    let mut input = vec![0xa5; src_offset + src.len() + 1];
    write_words(
        &mut input[..HEADER_BYTES],
        [flags, size, u32::try_from(src.len()).unwrap()],
    );
    input[DST_OFFSET..src_offset].fill(0xcc);
    input[src_offset..src_offset + src.len()].copy_from_slice(src);
    *input.last_mut().unwrap() = 0xf1;
    input
}

fn run(packet: &mut [u8]) -> u32 {
    let (header, rest) = packet.split_at_mut(HEADER_BYTES);
    let [flags, size, packed] = read_words(header);
    let (state, rest) = rest.split_at_mut(STATE_BYTES);
    let (text, rest_of_state) = state.split_at_mut(TEXT_BYTES);
    let (tables, scratch) = rest_of_state.split_at_mut(TABLE_BYTES);
    let tables: &mut [u8; TABLE_BYTES] = tables.try_into().unwrap();
    let (dst, src) = rest.split_at_mut(size as usize + DST_PADDING);
    assert_eq!(src.len(), packed as usize + 1);

    let mut decoder = LzhDecoder::new();
    decoder.text.copy_from_slice(text);
    read_tables(tables, &mut decoder);
    [decoder.end, decoder.ring_pos, decoder.last_symbol] = read_words(scratch);
    let (eax, _) = decoder
        .unpack(flags, dst, size as usize, src, packed as usize)
        .unwrap();
    text.copy_from_slice(&decoder.text);
    write_tables(&decoder, tables);
    write_words(
        scratch,
        [decoder.end, decoder.ring_pos, decoder.last_symbol],
    );
    eax
}

fn read_words(bytes: &[u8]) -> [u32; 3] {
    let mut words = bytes.chunks_exact(4);
    std::array::from_fn(|_| u32::from_le_bytes(words.next().unwrap().try_into().unwrap()))
}

fn write_words(bytes: &mut [u8], words: [u32; 3]) {
    for (slot, word) in bytes.chunks_exact_mut(4).zip(words) {
        slot.copy_from_slice(&word.to_le_bytes());
    }
}
