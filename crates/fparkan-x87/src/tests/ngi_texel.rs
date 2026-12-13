//! Ngi32.dll texel converters of the texture-format table (.data 0x34478),
//! harness ABI `ngitexel` (tools/oracle/ngi_texel.inl).
//!
//! GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
//! Packet words: 0 RVA, 1 ECX of a palette converter, 2 `bytes`, 3 `repeat`,
//! 4 EAX of a palette converter, 5..36 source pixels, then 128 16-bit texels.
//! Texels start as a per-cell sentinel, so cells a row converter must not
//! touch are compared too.

use crate::{
    ngi32::texel::{
        pal_1555_5a40, pal_4444_5900, pal_555_5b70, pal_565_5c90, pal_8888_5de0, pal_x888_5db0,
        rows_1555_5a70, rows_4444_5930, rows_555_5ba0, rows_565_5cc0,
    },
    oracle::compare_abi,
};

const TABLE: u32 = 0x34478;
const PACKET: usize = 404;
const SRC: usize = 5;
const DST: usize = SRC * 4 + 32 * 4;
const CELLS: usize = 128;

const PALETTE: [u32; 6] = [0x5900, 0x5a40, 0x5b70, 0x5c90, 0x5db0, 0x5de0];
const ROWS: [u32; 4] = [0x5930, 0x5a70, 0x5ba0, 0x5cc0];

// Source lengths: rows of 0..9 pixels, with and without a partial pixel.
const BYTES: [u32; 18] = [
    0, 1, 2, 3, 4, 5, 7, 8, 12, 15, 16, 20, 24, 28, 32, 36, 37, 39,
];
// Zero, negative (no write), and odd and even fill counts k = repeat + 1.
const REPEATS: [i32; 8] = [0, -1, -5, i32::MIN, 1, 2, 3, 4];

struct Lcg(u32);

impl Lcg {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        self.0
    }
}

fn sentinel(cell: usize) -> u16 {
    0x5a00 ^ (cell as u16).wrapping_mul(0x0107)
}

fn read_word(packet: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(packet[index * 4..][..4].try_into().unwrap())
}

fn put_word(packet: &mut [u8], index: usize, value: u32) {
    packet[index * 4..][..4].copy_from_slice(&value.to_le_bytes());
}

fn packet(rva: u32, color: u32, bytes: u32, repeat: i32, src: &[u32]) -> Vec<u8> {
    let mut p = vec![0; PACKET];
    put_word(&mut p, 0, rva);
    put_word(&mut p, 1, color);
    put_word(&mut p, 2, bytes);
    put_word(&mut p, 3, repeat as u32);
    for (i, &pixel) in src.iter().enumerate() {
        put_word(&mut p, SRC + i, pixel);
    }
    for cell in 0..CELLS {
        p[DST + cell * 2..][..2].copy_from_slice(&sentinel(cell).to_le_bytes());
    }
    p
}

fn palette_inputs() -> Vec<u32> {
    let mut inputs = vec![0, u32::MAX];
    inputs.extend((0..32).map(|bit| 1u32 << bit));
    inputs.extend((0..32).map(|bit| !(1u32 << bit)));
    let mut rng = Lcg(0x7e11_5900);
    inputs.extend((0..16).map(|_| rng.next()));
    inputs
}

fn row_vectors(rva: u32) -> Vec<Vec<u8>> {
    let mut rng = Lcg(0x7e11_0000 ^ rva);
    let mut vectors = Vec::new();
    for bytes in BYTES {
        for repeat in REPEATS {
            let src: Vec<u32> = (0..10).map(|_| rng.next()).collect();
            vectors.push(packet(rva, 0, bytes, repeat, &src));
        }
    }
    let bits: Vec<u32> = (0..32).map(|bit| 1u32 << bit).collect();
    let holes: Vec<u32> = bits.iter().map(|bit| !bit).collect();
    let edges: Vec<u32> = (0..32).map(|i| [0, u32::MAX][i % 2]).collect();
    for repeat in [0, 1, 2, 3] {
        vectors.push(packet(rva, 0, 128, repeat, &bits));
    }
    for repeat in [0, 3] {
        vectors.push(packet(rva, 0, 131, repeat, &holes));
    }
    for repeat in [0, 1, -1] {
        vectors.push(packet(rva, 0, 128, repeat, &edges));
    }
    vectors
}

fn vectors(rva: u32) -> Vec<Vec<u8>> {
    if PALETTE.contains(&rva) {
        palette_inputs()
            .into_iter()
            .map(|color| packet(rva, color, 0, 0, &[]))
            .collect()
    } else {
        row_vectors(rva)
    }
}

fn run(packet: &mut [u8]) -> u32 {
    let rva = read_word(packet, 0);
    let color = read_word(packet, 1);
    let bytes = read_word(packet, 2);
    let repeat = read_word(packet, 3) as i32;
    let src: Vec<u32> = (0..32).map(|i| read_word(packet, SRC + i)).collect();
    let mut dst: Vec<u16> = (0..CELLS)
        .map(|cell| u16::from_le_bytes(packet[DST + cell * 2..][..2].try_into().unwrap()))
        .collect();
    let eax = match rva {
        0x5900 => pal_4444_5900(color),
        0x5a40 => pal_1555_5a40(color),
        0x5b70 => pal_555_5b70(color),
        0x5c90 => pal_565_5c90(color),
        0x5db0 => pal_x888_5db0(color),
        0x5de0 => pal_8888_5de0(color),
        0x5930 => {
            rows_4444_5930(&mut dst, &src, bytes, repeat);
            0
        }
        0x5a70 => {
            rows_1555_5a70(&mut dst, &src, bytes, repeat);
            0
        }
        0x5ba0 => {
            rows_555_5ba0(&mut dst, &src, bytes, repeat);
            0
        }
        0x5cc0 => {
            rows_565_5cc0(&mut dst, &src, bytes, repeat);
            0
        }
        _ => panic!("unknown texel converter RVA {rva:#x}"),
    };
    put_word(packet, 4, eax);
    for (cell, texel) in dst.iter().enumerate() {
        packet[DST + cell * 2..][..2].copy_from_slice(&texel.to_le_bytes());
    }
    eax
}

fn texels(packet: &[u8]) -> Vec<u16> {
    (0..CELLS)
        .map(|cell| u16::from_le_bytes(packet[DST + cell * 2..][..2].try_into().unwrap()))
        .collect()
}

fn hex(texels: &[u16]) -> String {
    texels.iter().map(|texel| format!("{texel:04x}")).collect()
}

#[test]
fn palette_matches_captured_vectors() {
    let inputs = palette_inputs();
    for &(rva, expected) in CAPTURED_PALETTE {
        assert_eq!(expected.len(), inputs.len(), "RVA {rva:#x}: vector count");
        for (index, (packet, &eax)) in vectors(rva).iter().zip(expected).enumerate() {
            let mut after = packet.clone();
            assert_eq!(run(&mut after), eax, "RVA {rva:#x}, vector {index}, EAX");
            assert_eq!(after[..16], packet[..16], "RVA {rva:#x}, vector {index}");
            assert_eq!(after[20..], packet[20..], "RVA {rva:#x}, vector {index}");
        }
    }
}

#[test]
fn rows_match_captured_vectors() {
    for rva in ROWS {
        let inputs = vectors(rva);
        let captured: Vec<_> = CAPTURED_ROWS.iter().filter(|row| row.0 == rva).collect();
        assert_eq!(captured.len(), inputs.len(), "RVA {rva:#x}: vector count");
        for &&(_, index, expected) in &captured {
            let mut packet = inputs[index].clone();
            assert_eq!(run(&mut packet), 0, "RVA {rva:#x}, vector {index}");
            assert_eq!(
                packet[..DST],
                inputs[index][..DST],
                "RVA {rva:#x}, vector {index}"
            );
            let texels = texels(&packet);
            let written = expected.len() / 4;
            assert_eq!(
                hex(&texels[..written]),
                expected,
                "RVA {rva:#x}, vector {index}"
            );
            for (cell, &texel) in texels.iter().enumerate().skip(written) {
                assert_eq!(
                    texel,
                    sentinel(cell),
                    "RVA {rva:#x}, vector {index}, cell {cell}"
                );
            }
        }
    }
}

#[test]
#[should_panic(expected = "Ngi32.dll RVA 0x5a01: texel write at 4")]
fn row_write_outside_destination_panics_with_rva() {
    let mut dst = [0u16; 4];
    rows_4444_5930(&mut dst, &[0; 2], 8, 1);
    rows_4444_5930(&mut dst, &[0; 2], 8, 2);
}

#[test]
#[should_panic(expected = "Ngi32.dll RVA 0x5d35: source read at pixel 2")]
fn row_read_outside_source_panics_with_rva() {
    // A negative repeat writes nothing but still reads every source pixel.
    rows_565_5cc0(&mut [], &[0; 2], 12, -1);
}

#[test]
#[ignore = "requires the original 32-bit GOG Ngi32.dll"]
fn texel_matches_original() {
    for rva in PALETTE.into_iter().chain(ROWS) {
        compare_abi("Ngi32.dll", rva, TABLE, "ngitexel", &vectors(rva), run);
    }
}

// EAX of each palette converter for `palette_inputs()`, in order, captured
// from the original DLL through the `ngitexel` harness.
const CAPTURED_PALETTE: &[(u32, &[u32])] = &[
    (
        0x5900,
        &[
            0x00000000, 0x0000ffff, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000100,
            0x00000200, 0x00000400, 0x00000800, 0x00000000, 0x00000000, 0x00000000, 0x00000000,
            0x00000010, 0x00000020, 0x00000040, 0x00000080, 0x00000000, 0x00000000, 0x00000000,
            0x00000000, 0x00000001, 0x00000002, 0x00000004, 0x00000008, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00001000, 0x00002000, 0x00004000, 0x00008000, 0x0000ffff,
            0x0000ffff, 0x0000ffff, 0x0000ffff, 0x0000feff, 0x0000fdff, 0x0000fbff, 0x0000f7ff,
            0x0000ffff, 0x0000ffff, 0x0000ffff, 0x0000ffff, 0x0000ffef, 0x0000ffdf, 0x0000ffbf,
            0x0000ff7f, 0x0000ffff, 0x0000ffff, 0x0000ffff, 0x0000ffff, 0x0000fffe, 0x0000fffd,
            0x0000fffb, 0x0000fff7, 0x0000ffff, 0x0000ffff, 0x0000ffff, 0x0000ffff, 0x0000efff,
            0x0000dfff, 0x0000bfff, 0x00007fff, 0x0000357c, 0x000033eb, 0x00004ec5, 0x0000c3b1,
            0x0000f03e, 0x0000281a, 0x00005281, 0x00008ad1, 0x0000dee4, 0x00007195, 0x0000cbae,
            0x000015a4, 0x0000c0d6, 0x00005e67, 0x0000270f, 0x00004549,
        ],
    ),
    (
        0x5a40,
        &[
            0x00000000, 0x0000ffff, 0x00000000, 0x00000000, 0x00000000, 0x00000400, 0x00000800,
            0x00001000, 0x00002000, 0x00004000, 0x00000000, 0x00000000, 0x00000000, 0x00000020,
            0x00000040, 0x00000080, 0x00000100, 0x00000200, 0x00000000, 0x00000000, 0x00000000,
            0x00000001, 0x00000002, 0x00000004, 0x00000008, 0x00000010, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00008000, 0x0000ffff,
            0x0000ffff, 0x0000ffff, 0x0000fbff, 0x0000f7ff, 0x0000efff, 0x0000dfff, 0x0000bfff,
            0x0000ffff, 0x0000ffff, 0x0000ffff, 0x0000ffdf, 0x0000ffbf, 0x0000ff7f, 0x0000feff,
            0x0000fdff, 0x0000ffff, 0x0000ffff, 0x0000ffff, 0x0000fffe, 0x0000fffd, 0x0000fffb,
            0x0000fff7, 0x0000ffef, 0x0000ffff, 0x0000ffff, 0x0000ffff, 0x0000ffff, 0x0000ffff,
            0x0000ffff, 0x0000ffff, 0x00007fff, 0x00002df8, 0x00001bb7, 0x0000770b, 0x00009ae3,
            0x000080fd, 0x00004054, 0x00001623, 0x0000d762, 0x0000f388, 0x00000e4b, 0x0000da9c,
            0x00002e88, 0x0000876c, 0x0000758e, 0x0000383f, 0x00002932,
        ],
    ),
    (
        0x5b70,
        &[
            0x00000000, 0x00007fff, 0x00000000, 0x00000000, 0x00000000, 0x00000400, 0x00000800,
            0x00001000, 0x00002000, 0x00004000, 0x00000000, 0x00000000, 0x00000000, 0x00000020,
            0x00000040, 0x00000080, 0x00000100, 0x00000200, 0x00000000, 0x00000000, 0x00000000,
            0x00000001, 0x00000002, 0x00000004, 0x00000008, 0x00000010, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00007fff,
            0x00007fff, 0x00007fff, 0x00007bff, 0x000077ff, 0x00006fff, 0x00005fff, 0x00003fff,
            0x00007fff, 0x00007fff, 0x00007fff, 0x00007fdf, 0x00007fbf, 0x00007f7f, 0x00007eff,
            0x00007dff, 0x00007fff, 0x00007fff, 0x00007fff, 0x00007ffe, 0x00007ffd, 0x00007ffb,
            0x00007ff7, 0x00007fef, 0x00007fff, 0x00007fff, 0x00007fff, 0x00007fff, 0x00007fff,
            0x00007fff, 0x00007fff, 0x00007fff, 0x00002df8, 0x00001bb7, 0x0000770b, 0x00001ae3,
            0x000000fd, 0x00004054, 0x00001623, 0x00005762, 0x00007388, 0x00000e4b, 0x00005a9c,
            0x00002e88, 0x0000076c, 0x0000758e, 0x0000383f, 0x00002932,
        ],
    ),
    (
        0x5c90,
        &[
            0x00000000, 0x0000ffff, 0x00000000, 0x00000000, 0x00000000, 0x00000800, 0x00001000,
            0x00002000, 0x00004000, 0x00008000, 0x00000000, 0x00000000, 0x00000020, 0x00000040,
            0x00000080, 0x00000100, 0x00000200, 0x00000400, 0x00000000, 0x00000000, 0x00000000,
            0x00000001, 0x00000002, 0x00000004, 0x00000008, 0x00000010, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x0000ffff,
            0x0000ffff, 0x0000ffff, 0x0000f7ff, 0x0000efff, 0x0000dfff, 0x0000bfff, 0x00007fff,
            0x0000ffff, 0x0000ffff, 0x0000ffdf, 0x0000ffbf, 0x0000ff7f, 0x0000feff, 0x0000fdff,
            0x0000fbff, 0x0000ffff, 0x0000ffff, 0x0000ffff, 0x0000fffe, 0x0000fffd, 0x0000fffb,
            0x0000fff7, 0x0000ffef, 0x0000ffff, 0x0000ffff, 0x0000ffff, 0x0000ffff, 0x0000ffff,
            0x0000ffff, 0x0000ffff, 0x0000ffff, 0x00005bd8, 0x00003757, 0x0000ee0b, 0x000035e3,
            0x000001dd, 0x000080b4, 0x00002c43, 0x0000aec2, 0x0000e708, 0x00001c8b, 0x0000b51c,
            0x00005d08, 0x00000ecc, 0x0000eb2e, 0x0000707f, 0x00005272,
        ],
    ),
    (
        0x5db0,
        &[
            0x00000000, 0x00ffffff, 0x00010000, 0x00020000, 0x00040000, 0x00080000, 0x00100000,
            0x00200000, 0x00400000, 0x00800000, 0x00000100, 0x00000200, 0x00000400, 0x00000800,
            0x00001000, 0x00002000, 0x00004000, 0x00008000, 0x00000001, 0x00000002, 0x00000004,
            0x00000008, 0x00000010, 0x00000020, 0x00000040, 0x00000080, 0x00000000, 0x00000000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00feffff,
            0x00fdffff, 0x00fbffff, 0x00f7ffff, 0x00efffff, 0x00dfffff, 0x00bfffff, 0x007fffff,
            0x00fffeff, 0x00fffdff, 0x00fffbff, 0x00fff7ff, 0x00ffefff, 0x00ffdfff, 0x00ffbfff,
            0x00ff7fff, 0x00fffffe, 0x00fffffd, 0x00fffffb, 0x00fffff7, 0x00ffffef, 0x00ffffdf,
            0x00ffffbf, 0x00ffff7f, 0x00ffffff, 0x00ffffff, 0x00ffffff, 0x00ffffff, 0x00ffffff,
            0x00ffffff, 0x00ffffff, 0x00ffffff, 0x005f78c6, 0x0032eabf, 0x00e9c35f, 0x0034bc1b,
            0x00033ae8, 0x008617a2, 0x002d891f, 0x00a8d815, 0x00e7e345, 0x001a9058, 0x00b1a0e2,
            0x005ca240, 0x000bda63, 0x00ee6774, 0x00750eff, 0x00504d92,
        ],
    ),
    (
        0x5de0,
        &[
            0x00000000, 0xffffffff, 0x00010000, 0x00020000, 0x00040000, 0x00080000, 0x00100000,
            0x00200000, 0x00400000, 0x00800000, 0x00000100, 0x00000200, 0x00000400, 0x00000800,
            0x00001000, 0x00002000, 0x00004000, 0x00008000, 0x00000001, 0x00000002, 0x00000004,
            0x00000008, 0x00000010, 0x00000020, 0x00000040, 0x00000080, 0x01000000, 0x02000000,
            0x04000000, 0x08000000, 0x10000000, 0x20000000, 0x40000000, 0x80000000, 0xfffeffff,
            0xfffdffff, 0xfffbffff, 0xfff7ffff, 0xffefffff, 0xffdfffff, 0xffbfffff, 0xff7fffff,
            0xfffffeff, 0xfffffdff, 0xfffffbff, 0xfffff7ff, 0xffffefff, 0xffffdfff, 0xffffbfff,
            0xffff7fff, 0xfffffffe, 0xfffffffd, 0xfffffffb, 0xfffffff7, 0xffffffef, 0xffffffdf,
            0xffffffbf, 0xffffff7f, 0xfeffffff, 0xfdffffff, 0xfbffffff, 0xf7ffffff, 0xefffffff,
            0xdfffffff, 0xbfffffff, 0x7fffffff, 0x3d5f78c6, 0x3432eabf, 0x40e9c35f, 0xcb34bc1b,
            0xfa033ae8, 0x2b8617a2, 0x552d891f, 0x85a8d815, 0xdbe7e345, 0x791a9058, 0xc1b1a0e2,
            0x125ca240, 0xc50bda63, 0x56ee6774, 0x27750eff, 0x4d504d92,
        ],
    ),
];

// (RVA, index into row_vectors(RVA), texels up to the last cell that differs
// from the sentinel, 4 hex digits each), captured from the original DLL
// through the `ngitexel` harness. Every later cell keeps its sentinel.
const CAPTURED_ROWS: &[(u32, usize, &str)] = &[
    (0x5930, 0, ""),
    (0x5930, 1, ""),
    (0x5930, 2, ""),
    (0x5930, 3, ""),
    (0x5930, 4, ""),
    (0x5930, 5, ""),
    (0x5930, 6, ""),
    (0x5930, 7, ""),
    (0x5930, 8, ""),
    (0x5930, 9, ""),
    (0x5930, 10, ""),
    (0x5930, 11, ""),
    (0x5930, 12, ""),
    (0x5930, 13, ""),
    (0x5930, 14, ""),
    (0x5930, 15, ""),
    (0x5930, 16, ""),
    (0x5930, 17, ""),
    (0x5930, 18, ""),
    (0x5930, 19, ""),
    (0x5930, 20, ""),
    (0x5930, 21, ""),
    (0x5930, 22, ""),
    (0x5930, 23, ""),
    (0x5930, 24, ""),
    (0x5930, 25, ""),
    (0x5930, 26, ""),
    (0x5930, 27, ""),
    (0x5930, 28, ""),
    (0x5930, 29, ""),
    (0x5930, 30, ""),
    (0x5930, 31, ""),
    (0x5930, 32, "40e0"),
    (0x5930, 33, ""),
    (0x5930, 34, ""),
    (0x5930, 35, ""),
    (0x5930, 36, "ca7bca7b"),
    (0x5930, 37, "066c066c066c"),
    (0x5930, 38, "837e837e837e837e"),
    (0x5930, 39, "f319f319f319f319f319"),
    (0x5930, 40, "ba55"),
    (0x5930, 41, ""),
    (0x5930, 42, ""),
    (0x5930, 43, ""),
    (0x5930, 44, "2a102a10"),
    (0x5930, 45, "bcf9bcf9bcf9"),
    (0x5930, 46, "1763176317631763"),
    (0x5930, 47, "fc46fc46fc46fc46fc46"),
    (0x5930, 48, "2d6a"),
    (0x5930, 49, ""),
    (0x5930, 50, ""),
    (0x5930, 51, ""),
    (0x5930, 52, "48d548d5"),
    (0x5930, 53, "a4e6a4e6a4e6"),
    (0x5930, 54, "fcb8fcb8fcb8fcb8"),
    (0x5930, 55, "69036903690369036903"),
    (0x5930, 56, "471f8095"),
    (0x5930, 57, ""),
    (0x5930, 58, ""),
    (0x5930, 59, ""),
    (0x5930, 60, "56ba56baa61da61d"),
    (0x5930, 61, "e803e803e803f3e4f3e4f3e4"),
    (0x5930, 62, "aa7daa7daa7daa7ddbf7dbf7dbf7dbf7"),
    (0x5930, 63, "75307530753075307530a850a850a850a850a850"),
    (0x5930, 64, "ea6412f65bb5"),
    (0x5930, 65, ""),
    (0x5930, 66, ""),
    (0x5930, 67, ""),
    (0x5930, 68, "77cf77cfe07ee07e03440344"),
    (0x5930, 69, "f860f860f860811d811d811dfe02fe02fe02"),
    (0x5930, 70, "bf82bf82bf82bf82f848f848f848f848c3c9c3c9c3c9c3c9"),
    (0x5930, 71, "b00db00db00db00db00d5709570957095709570934213421342134213421"),
    (0x5930, 72, "1b6975a79202"),
    (0x5930, 73, ""),
    (0x5930, 74, ""),
    (0x5930, 75, ""),
    (0x5930, 76, "53f453f4dcbfdcbfef91ef91"),
    (0x5930, 77, "951d951d951d3dc63dc63dc634d734d734d7"),
    (0x5930, 78, "2c072c072c072c07b399b399b399b3994296429642964296"),
    (0x5930, 79, "8b4a8b4a8b4a8b4a8b4a33723372337233723372adf6adf6adf6adf6adf6"),
    (0x5930, 80, "640e89a8c59fc910"),
    (0x5930, 81, ""),
    (0x5930, 82, ""),
    (0x5930, 83, ""),
    (0x5930, 84, "7549754974c074c06aae6aaec38cc38c"),
    (0x5930, 85, "060a060a060a7aef7aef7aefd89cd89cd89c2a542a542a54"),
    (0x5930, 86, "a4eca4eca4eca4ec6a0a6a0a6a0a6a0ab063b063b063b0634471447144714471"),
    (0x5930, 87, "201720172017201720178b9b8b9b8b9b8b9b8b9b83fb83fb83fb83fb83fb9f7a9f7a9f7a9f7a9f7a"),
    (0x5930, 88, "64437109a57c5df9a57e"),
    (0x5930, 89, ""),
    (0x5930, 90, ""),
    (0x5930, 91, ""),
    (0x5930, 92, "5ebe5ebee5a1e5a1968b968b9685968523502350"),
    (0x5930, 93, "4447444744472e682e682e68793179317931b535b535b535ba0bba0bba0b"),
    (0x5930, 94, "d231d231d231d231008b008b008b008bee30ee30ee30ee30071a071a071a071a3ae73ae73ae73ae7"),
    (0x5930, 95, "49544954495449544954936493649364936493641f101f101f101f101f1048db48db48db48db48db533d533d533d533d533d"),
    (0x5930, 96, "fb38b4ba029969429d43b7af"),
    (0x5930, 97, ""),
    (0x5930, 98, ""),
    (0x5930, 99, ""),
    (0x5930, 100, "b153b153b252b25217281728f87ef87eece5ece5b62fb62f"),
    (0x5930, 101, "4fb44fb44fb49371937193716bb66bb66bb62fa62fa62fa67d287d287d2825f825f825f8"),
    (0x5930, 102, "b1e6b1e6b1e6b1e66b1c6b1c6b1c6b1c621d621d621d621dfbe3fbe3fbe3fbe38e1c8e1c8e1c8e1c1cfe1cfe1cfe1cfe"),
    (0x5930, 103, "3531353135313531353171fd71fd71fd71fd71fd1c551c551c551c551c55291c291c291c291c291cf4baf4baf4baf4baf4ba32c832c832c832c832c8"),
    (0x5930, 104, "40cd3fbbd4f6201b73e82420e35a"),
    (0x5930, 105, ""),
    (0x5930, 106, ""),
    (0x5930, 107, ""),
    (0x5930, 108, "46184618fee3fee3e585e585c557c557eaeaeaeaf4c0f4c087e187e1"),
    (0x5930, 109, "99719971997197ea97ea97ea131b131b131b0fa70fa70fa797c597c597c5f511f511f511808980898089"),
    (0x5930, 110, "f4fbf4fbf4fbf4fb36bd36bd36bd36bd34fa34fa34fa34fad8fcd8fcd8fcd8fca6f1a6f1a6f1a6f14b0f4b0f4b0f4b0f851a851a851a851a"),
    (0x5930, 111, "488e488e488e488e488e72267226722672267226fbbafbbafbbafbbafbbaff2dff2dff2dff2dff2d3007300730073007300723712371237123712371770c770c770c770c770c"),
    (0x5930, 112, "7cf2700c9593f754c47da931bb67ff1b"),
    (0x5930, 113, ""),
    (0x5930, 114, ""),
    (0x5930, 115, ""),
    (0x5930, 116, "89fd89fd454445443cb23cb27d307d308c4f8c4f9f819f810e8e0e8e71807180"),
    (0x5930, 117, "377e377e377e5cd35cd35cd38d608d608d60e248e248e248dce2dce2dce28eda8eda8eda753e753e753e7e217e217e21"),
    (0x5930, 118, "3d603d603d603d60007e007e007e007e72d772d772d772d72b352b352b352b351b761b761b761b76d270d270d270d2706587658765876587cb28cb28cb28cb28"),
    (0x5930, 119, "fa5bfa5bfa5bfa5bfa5bc21fc21fc21fc21fc21f5e4f5e4f5e4f5e4f5e4f3c1e3c1e3c1e3c1e3c1e28142814281428142814951a951a951a951a951a21812181218121812181979b979b979b979b979b"),
    (0x5930, 120, "eec74bad72802a0d65e28dd2e8f426340c10"),
    (0x5930, 121, ""),
    (0x5930, 122, ""),
    (0x5930, 123, ""),
    (0x5930, 124, "5af25af2b375b3751c9f1c9fb5f9b5f968046804e542e5423d3b3d3bcb49cb497d4a7d4a"),
    (0x5930, 125, "65bb65bb65bb083c083c083c489548954895797979797979439f439f439f4e534e534e53ee13ee13ee13e722e722e7222a982a982a98"),
    (0x5930, 126, "47354735473547356a4f6a4f6a4f6a4f7eb47eb47eb47eb476ae76ae76ae76aead9bad9bad9bad9be521e521e521e52163446344634463446e616e616e616e61b926b926b926b926"),
    (0x5930, 127, "64b864b864b864b864b8c7c8c7c8c7c8c7c8c7c86ff46ff46ff46ff46ff4e5cfe5cfe5cfe5cfe5cfc6e1c6e1c6e1c6e1c6e1d4a3d4a3d4a3d4a3d4a306760676067606760676837c837c837c837c837c4ccd4ccd4ccd4ccd4ccd"),
    (0x5930, 128, "563c69ae1fadb5364b47c7032a0140fd2995"),
    (0x5930, 129, ""),
    (0x5930, 130, ""),
    (0x5930, 131, ""),
    (0x5930, 132, "2c272c270b760b767b4c7b4cf4b2f4b2a739a739aa23aa23b6f8b6f81c421c42a3bfa3bf"),
    (0x5930, 133, "70487048704816051605160506aa06aa06aa793a793a793a08cc08cc08cc6a9c6a9c6a9c11181118111806e306e306e3ed35ed35ed35"),
    (0x5930, 134, "ae7aae7aae7aae7add20dd20dd20dd204d914d914d914d912d472d472d472d47fb60fb60fb60fb606a326a326a326a3271317131713171312e1a2e1a2e1a2e1a2dcb2dcb2dcb2dcb"),
    (0x5930, 135, "a795a795a795a795a79507110711071107110711d8c9d8c9d8c9d8c9d8c923502350235023502350378e378e378e378e378ec03cc03cc03cc03cc03ca7cba7cba7cba7cba7cb045d045d045d045d045d2fea2fea2fea2fea2fea"),
    (0x5930, 136, "5c51e3ff121a7bcf417c25d4939e1976103a"),
    (0x5930, 137, ""),
    (0x5930, 138, ""),
    (0x5930, 139, ""),
    (0x5930, 140, "877c877cb157b157f0b9f0b9067b067b24be24bea424a4241ea51ea5888b888b5cd45cd4"),
    (0x5930, 141, "ab15ab15ab15f24ef24ef24ede9fde9fde9fea8bea8bea8b3a793a793a794875487548754c3d4c3d4c3d9484948494846b926b926b92"),
    (0x5930, 142, "b31fb31fb31fb31f1121112111211121c78ec78ec78ec78efa20fa20fa20fa209dd59dd59dd59dd54e934e934e934e93d47ed47ed47ed47e7b437b437b437b435c505c505c505c50"),
    (0x5930, 143, "070207020702070207026c2a6c2a6c2a6c2a6c2ab9beb9beb9beb9beb9be85b185b185b185b185b12adb2adb2adb2adb2adb2da52da52da52da52da5b870b870b870b870b870085e085e085e085e085eae07ae07ae07ae07ae07"),
    (0x5930, 144, "00000000000000000001000200040008000000000000000000100020004000800000000000000000010002000400080000000000000000001000200040008000"),
    (0x5930, 145, "0000000000000000000000000000000000010001000200020004000400080008000000000000000000000000000000000010001000200020004000400080008000000000000000000000000000000000010001000200020004000400080008000000000000000000000000000000000010001000200020004000400080008000"),
    (0x5930, 146, "000000000000000000000000000000000000000000000000000100010001000200020002000400040004000800080008000000000000000000000000000000000000000000000000001000100010002000200020004000400040008000800080000000000000000000000000000000000000000000000000010001000100020002000200040004000400080008000800000000000000000000000000000000000000000000000000100010001000200020002000400040004000800080008000"),
    (0x5930, 147, "00000000000000000000000000000000000000000000000000000000000000000001000100010001000200020002000200040004000400040008000800080008000000000000000000000000000000000000000000000000000000000000000000100010001000100020002000200020004000400040004000800080008000800000000000000000000000000000000000000000000000000000000000000000010001000100010002000200020002000400040004000400080008000800080000000000000000000000000000000000000000000000000000000000000000001000100010001000200020002000200040004000400040008000800080008000"),
    (0x5930, 148, "fffffffffffffffffffefffdfffbfff7ffffffffffffffffffefffdfffbfff7ffffffffffffffffffefffdfffbfff7ffffffffffffffffffefffdfffbfff7fff"),
    (0x5930, 149, "fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffefffefffefffefffdfffdfffdfffdfffbfffbfffbfffbfff7fff7fff7fff7ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffefffefffefffefffdfffdfffdfffdfffbfffbfffbfffbfff7fff7fff7fff7ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffefffefffefffefffdfffdfffdfffdfffbfffbfffbfffbfff7fff7fff7fff7ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffefffefffefffefffdfffdfffdfffdfffbfffbfffbfffbfff7fff7fff7fff7fff"),
    (0x5930, 150, "0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff"),
    (0x5930, 151, "00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff"),
    (0x5930, 152, ""),
    (0x5a70, 0, ""),
    (0x5a70, 1, ""),
    (0x5a70, 2, ""),
    (0x5a70, 3, ""),
    (0x5a70, 4, ""),
    (0x5a70, 5, ""),
    (0x5a70, 6, ""),
    (0x5a70, 7, ""),
    (0x5a70, 8, ""),
    (0x5a70, 9, ""),
    (0x5a70, 10, ""),
    (0x5a70, 11, ""),
    (0x5a70, 12, ""),
    (0x5a70, 13, ""),
    (0x5a70, 14, ""),
    (0x5a70, 15, ""),
    (0x5a70, 16, ""),
    (0x5a70, 17, ""),
    (0x5a70, 18, ""),
    (0x5a70, 19, ""),
    (0x5a70, 20, ""),
    (0x5a70, 21, ""),
    (0x5a70, 22, ""),
    (0x5a70, 23, ""),
    (0x5a70, 24, ""),
    (0x5a70, 25, ""),
    (0x5a70, 26, ""),
    (0x5a70, 27, ""),
    (0x5a70, 28, ""),
    (0x5a70, 29, ""),
    (0x5a70, 30, ""),
    (0x5a70, 31, ""),
    (0x5a70, 32, "cec9"),
    (0x5a70, 33, ""),
    (0x5a70, 34, ""),
    (0x5a70, 35, ""),
    (0x5a70, 36, "29be29be"),
    (0x5a70, 37, "622162216221"),
    (0x5a70, 38, "db85db85db85db85"),
    (0x5a70, 39, "ad3bad3bad3bad3bad3b"),
    (0x5a70, 40, "19d3"),
    (0x5a70, 41, ""),
    (0x5a70, 42, ""),
    (0x5a70, 43, ""),
    (0x5a70, 44, "45684568"),
    (0x5a70, 45, "a7fba7fba7fb"),
    (0x5a70, 46, "4c8f4c8f4c8f4c8f"),
    (0x5a70, 47, "a155a155a155a155a155"),
    (0x5a70, 48, "1f5d"),
    (0x5a70, 49, ""),
    (0x5a70, 50, ""),
    (0x5a70, 51, ""),
    (0x5a70, 52, "91b291b2"),
    (0x5a70, 53, "3eb53eb53eb5"),
    (0x5a70, 54, "9719971997199719"),
    (0x5a70, 55, "9b6f9b6f9b6f9b6f9b6f"),
    (0x5a70, 56, "cf47a792"),
    (0x5a70, 57, ""),
    (0x5a70, 58, ""),
    (0x5a70, 59, ""),
    (0x5a70, 60, "869c869c1d631d63"),
    (0x5a70, 61, "fa6ffa6ffa6fa110a110a110"),
    (0x5a70, 62, "ff23ff23ff23ff2394b794b794b794b7"),
    (0x5a70, 63, "e7a9e7a9e7a9e7a9e7a976a976a976a976a976a9"),
    (0x5a70, 64, "b1f1a934b5d3"),
    (0x5a70, 65, ""),
    (0x5a70, 66, ""),
    (0x5a70, 67, ""),
    (0x5a70, 68, "c3e6c3e633453345e9b0e9b0"),
    (0x5a70, 69, "d369d369d36998029802980210ac10ac10ac"),
    (0x5a70, 70, "70ed70ed70ed70ed99f999f999f999f9861a861a861a861a"),
    (0x5a70, 71, "09e309e309e309e309e3dfdbdfdbdfdbdfdbdfdb1dea1dea1dea1dea1dea"),
    (0x5a70, 72, "fb3b7c36f64d"),
    (0x5a70, 73, ""),
    (0x5a70, 74, ""),
    (0x5a70, 75, ""),
    (0x5a70, 76, "09f009f060676067e62ae62a"),
    (0x5a70, 77, "59435943594364f464f464f4355635563556"),
    (0x5a70, 78, "6c376c376c376c37b39bb39bb39bb39b2094209420942094"),
    (0x5a70, 79, "1a5d1a5d1a5d1a5d1a5db3cdb3cdb3cdb3cdb3cd5e945e945e945e945e94"),
    (0x5a70, 80, "f6e59c9863c7a0a8"),
    (0x5a70, 81, ""),
    (0x5a70, 82, ""),
    (0x5a70, 83, ""),
    (0x5a70, 84, "387a387a78e978e965c465c42f812f81"),
    (0x5a70, 85, "3c5d3c5d3c5d0f860f860f86e160e160e160935093509350"),
    (0x5a70, 86, "a0e1a0e1a0e1a0e1599d599d599d599d5b0e5b0e5b0e5b0e554a554a554a554a"),
    (0x5a70, 87, "d0b7d0b7d0b7d0b7d0b7de9fde9fde9fde9fde9fc3bec3bec3bec3bec3be763d763d763d763d763d"),
    (0x5a70, 88, "952fa63a7261a67a2d84"),
    (0x5a70, 89, ""),
    (0x5a70, 90, ""),
    (0x5a70, 91, ""),
    (0x5a70, 92, "4f844f84e4abe4ab687e687e09d309d36b896b89"),
    (0x5a70, 93, "d077d077d077481848184818052a052a052a22f222f222f2cd9fcd9fcd9f"),
    (0x5a70, 94, "4b4b4b4b4b4b4b4b9fdf9fdf9fdf9fdfb188b188b188b1882e3c2e3c2e3c2e3cd897d897d897d897"),
    (0x5a70, 95, "0d310d310d310d310d318411841184118411841101680168016801680168241f241f241f241f241f4ba24ba24ba24ba24ba2"),
    (0x5a70, 96, "6619591c323bc60cddce6b46"),
    (0x5a70, 97, ""),
    (0x5a70, 98, ""),
    (0x5a70, 99, ""),
    (0x5a70, 100, "674e674e37cd37cd92389238f7c5f7c59b139b13df67df67"),
    (0x5a70, 101, "8d918d918d91e64ae64ae64a3c743c743c740cf40cf40cf43d593d593d59675967596759"),
    (0x5a70, 102, "db35db35db35db35ba41ba41ba41ba41d822d822d822d82247ae47ae47ae47ae36a136a136a136a11b441b441b441b44"),
    (0x5a70, 103, "47ab47ab47ab47ab47abd863d863d863d863d86383d283d283d283d283d29d419d419d419d419d41b51cb51cb51cb51cb51c47994799479947994799"),
    (0x5a70, 104, "15830d5edaf5977e09d8b1682abd"),
    (0x5a70, 105, ""),
    (0x5a70, 106, ""),
    (0x5a70, 107, ""),
    (0x5a70, 108, "bf78bf788e2f8e2f2af22af255975597bc5dbc5d16291629606a606a"),
    (0x5a70, 109, "ffcbffcbffcbd67cd67cd67c3f3e3f3e3f3e995699569956cf13cf13cf138deb8deb8deb399a399a399a"),
    (0x5a70, 110, "4cbf4cbf4cbf4cbf7d237d237d237d231adc1adc1adc1adcde20de20de20de20276b276b276b276bfbc6fbc6fbc6fbc6007d007d007d007d"),
    (0x5a70, 111, "18451845184518451845b795b795b795b795b7953a9c3a9c3a9c3a9c3a9cc9c3c9c3c9c3c9c3c9c369766976697669766976688b688b688b688b688b45214521452145214521"),
    (0x5a70, 112, "738dc2e034cfc6b0a5222dea9e176c9f"),
    (0x5a70, 113, ""),
    (0x5a70, 114, ""),
    (0x5a70, 115, ""),
    (0x5a70, 116, "38423842c7f1c7f10acc0acc2b292b295b075b07e14be14bae44ae4435483548"),
    (0x5a70, 117, "d705d705d705286e286e286e5da85da85da82bf82bf82bf89aed9aed9aedf77df77df77dd184d184d184daebdaebdaeb"),
    (0x5a70, 118, "4fc94fc94fc94fc96045604560456045dd96dd96dd96dd96e552e552e552e552f6b5f6b5f6b5f6b56588658865886588c597c597c597c59736f836f836f836f8"),
    (0x5a70, 119, "beffbeffbeffbeffbeff0d870d870d870d870d87ce06ce06ce06ce06ce0631a531a531a531a531a588f088f088f088f088f0ad5dad5dad5dad5dad5df48bf48bf48bf48bf48b503f503f503f503f503f"),
    (0x5a70, 120, "ec1791c23fa9a7a24c2c84ac1b9127317568"),
    (0x5a70, 121, ""),
    (0x5a70, 122, ""),
    (0x5a70, 123, ""),
    (0x5a70, 124, "d58cd58c3cf33cf3bdc6bdc690bb90bb1751175134ad34ad5c5e5c5ebabababa2add2add"),
    (0x5a70, 125, "6f5f6f5f6f5f8c008c008c0013921392139244fa44fa44fad8c7d8c7d8c79baf9baf9baf364e364e364eaf0daf0daf0da7d8a7d8a7d8"),
    (0x5a70, 126, "a073a073a073a07377c777c777c777c72870287028702870e144e144e144e144107f107f107f107f74aa74aa74aa74aabbb1bbb1bbb1bbb1e62ae62ae62ae62a6a346a346a346a34"),
    (0x5a70, 127, "0fb90fb90fb90fb90fb9027902790279027902797df07df07df07df07df004c704c704c704c704c7df6adf6adf6adf6adf6af5cff5cff5cff5cff5cfcd75cd75cd75cd75cd7593c193c193c193c193c1d702d702d702d702d702"),
    (0x5a70, 128, "934139e48383a694b2d67dce1f0b74830cd2"),
    (0x5a70, 129, ""),
    (0x5a70, 130, ""),
    (0x5a70, 131, ""),
    (0x5a70, 132, "af96af968d558d5563a063a04ded4dedb93bb93b246f246ffa78fa782d0c2d0c11e711e7"),
    (0x5a70, 133, "30b930b930b9d9b2d9b2d9b2f51cf51cf51c883c883c883c64c164c164c18ea18ea18ea1a378a378a3783e6f3e6f3e6f899289928992"),
    (0x5a70, 134, "329d329d329d329df3a9f3a9f3a9f3a9b34ab34ab34ab34afa36fa36fa36fa360ce90ce90ce90ce9e92ce92ce92ce92ceaebeaebeaebeaeb4f5c4f5c4f5c4f5cea1eea1eea1eea1e"),
    (0x5a70, 135, "8a738a738a738a738a73460b460b460b460b460b9e9a9e9a9e9a9e9a9e9a1349134913491349134941044104410441044104ba21ba21ba21ba21ba2157ff57ff57ff57ff57ffa3a3a3a3a3a3a3a3a3a3b2dcb2dcb2dcb2dcb2dc"),
    (0x5a70, 136, "8ceb9b66b49d5746ace0f53040a5b8b5a89c"),
    (0x5a70, 137, ""),
    (0x5a70, 138, ""),
    (0x5a70, 139, ""),
    (0x5a70, 140, "8600860058f758f7b8dab8da3f1f3f1f28a528a564716471b092b092b81eb81e0b910b91"),
    (0x5a70, 141, "3733373337337504750475043a263a263a2645de45de45de3edb3edb3edb0c930c930c93f942f942f942c931c931c931be6cbe6cbe6c"),
    (0x5a70, 142, "86478647864786472bab2bab2bab2bab3a243a243a243a24fbc8fbc8fbc8fbc813d313d313d313d31aee1aee1aee1aee0b250b250b250b25062e062e062e062e5568556855685568"),
    (0x5a70, 143, "c74dc74dc74dc74dc74d347d347d347d347d347d3ba43ba43ba43ba43ba4c10bc10bc10bc10bc10b3dbe3dbe3dbe3dbe3dbea673a673a673a673a673340934093409340934097bc57bc57bc57bc57bc59a969a969a969a969a96"),
    (0x5a70, 144, "00000000000000010002000400080010000000000000002000400080010002000000000000000400080010002000400000000000000000000000000000008000"),
    (0x5a70, 145, "0000000000000000000000000001000100020002000400040008000800100010000000000000000000000000002000200040004000800080010001000200020000000000000000000000000004000400080008001000100020002000400040000000000000000000000000000000000000000000000000000000000080008000"),
    (0x5a70, 146, "000000000000000000000000000000000000000100010001000200020002000400040004000800080008001000100010000000000000000000000000000000000000002000200020004000400040008000800080010001000100020002000200000000000000000000000000000000000000040004000400080008000800100010001000200020002000400040004000000000000000000000000000000000000000000000000000000000000000000000000000000000000000800080008000"),
    (0x5a70, 147, "00000000000000000000000000000000000000000000000000010001000100010002000200020002000400040004000400080008000800080010001000100010000000000000000000000000000000000000000000000000002000200020002000400040004000400080008000800080010001000100010002000200020002000000000000000000000000000000000000000000000000000400040004000400080008000800080010001000100010002000200020002000400040004000400000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000008000800080008000"),
    (0x5a70, 148, "fffffffffffffffefffdfffbfff7ffefffffffffffffffdfffbfff7ffefffdfffffffffffffffbfff7ffefffdfffbfffffffffffffffffffffffffffffff7fff"),
    (0x5a70, 149, "fffffffffffffffffffffffffffffffffffffffffffffffffffefffefffefffefffdfffdfffdfffdfffbfffbfffbfffbfff7fff7fff7fff7ffefffefffefffefffffffffffffffffffffffffffffffffffffffffffffffffffdfffdfffdfffdfffbfffbfffbfffbfff7fff7fff7fff7ffefffefffefffefffdfffdfffdfffdfffffffffffffffffffffffffffffffffffffffffffffffffffbfffbfffbfffbfff7fff7fff7fff7ffefffefffefffefffdfffdfffdfffdfffbfffbfffbfffbfffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7fff7fff7fff7fff"),
    (0x5a70, 150, "0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff"),
    (0x5a70, 151, "00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff"),
    (0x5a70, 152, ""),
    (0x5ba0, 0, ""),
    (0x5ba0, 1, ""),
    (0x5ba0, 2, ""),
    (0x5ba0, 3, ""),
    (0x5ba0, 4, ""),
    (0x5ba0, 5, ""),
    (0x5ba0, 6, ""),
    (0x5ba0, 7, ""),
    (0x5ba0, 8, ""),
    (0x5ba0, 9, ""),
    (0x5ba0, 10, ""),
    (0x5ba0, 11, ""),
    (0x5ba0, 12, ""),
    (0x5ba0, 13, ""),
    (0x5ba0, 14, ""),
    (0x5ba0, 15, ""),
    (0x5ba0, 16, ""),
    (0x5ba0, 17, ""),
    (0x5ba0, 18, ""),
    (0x5ba0, 19, ""),
    (0x5ba0, 20, ""),
    (0x5ba0, 21, ""),
    (0x5ba0, 22, ""),
    (0x5ba0, 23, ""),
    (0x5ba0, 24, ""),
    (0x5ba0, 25, ""),
    (0x5ba0, 26, ""),
    (0x5ba0, 27, ""),
    (0x5ba0, 28, ""),
    (0x5ba0, 29, ""),
    (0x5ba0, 30, ""),
    (0x5ba0, 31, ""),
    (0x5ba0, 32, "4c57"),
    (0x5ba0, 33, ""),
    (0x5ba0, 34, ""),
    (0x5ba0, 35, ""),
    (0x5ba0, 36, "1bcc1bcc"),
    (0x5ba0, 37, "371f371f371f"),
    (0x5ba0, 38, "4993499349934993"),
    (0x5ba0, 39, "5a595a595a595a595a59"),
    (0x5ba0, 40, "1361"),
    (0x5ba0, 41, ""),
    (0x5ba0, 42, ""),
    (0x5ba0, 43, ""),
    (0x5ba0, 44, "45b645b6"),
    (0x5ba0, 45, "647964796479"),
    (0x5ba0, 46, "43bd43bd43bd43bd"),
    (0x5ba0, 47, "19331933193319331933"),
    (0x5ba0, 48, "0d2b"),
    (0x5ba0, 49, ""),
    (0x5ba0, 50, ""),
    (0x5ba0, 51, ""),
    (0x5ba0, 52, "48204820"),
    (0x5ba0, 53, "36d336d336d3"),
    (0x5ba0, 54, "5b675b675b675b67"),
    (0x5ba0, 55, "79ed79ed79ed79ed79ed"),
    (0x5ba0, 56, "11756ca8"),
    (0x5ba0, 57, ""),
    (0x5ba0, 58, ""),
    (0x5ba0, 59, ""),
    (0x5ba0, 60, "0b2a0b2a18591859"),
    (0x5ba0, 61, "5a6d5a6d5a6d3e163e163e16"),
    (0x5ba0, 62, "3cd13cd13cd13cd1278d278d278d278d"),
    (0x5ba0, 63, "34e734e734e734e734e748af48af48af48af48af"),
    (0x5ba0, 64, "0c3f04ca4d91"),
    (0x5ba0, 65, ""),
    (0x5ba0, 66, ""),
    (0x5ba0, 67, ""),
    (0x5ba0, 68, "06d406d416bb16bb41ae41ae"),
    (0x5ba0, 69, "22e722e722e7690869086908423a423a423a"),
    (0x5ba0, 70, "2bbb2bbb2bbb2bbb344f344f344f344f50f850f850f850f8"),
    (0x5ba0, 71, "29c129c129c129c129c120a120a120a120a120a15db85db85db85db85db8"),
    (0x5ba0, 72, "0d89064c09ab"),
    (0x5ba0, 73, ""),
    (0x5ba0, 74, ""),
    (0x5ba0, 75, ""),
    (0x5ba0, 76, "56fe56fe343d343d03e803e8"),
    (0x5ba0, 77, "0081008100815dda5dda5dda2e042e042e04"),
    (0x5ba0, 78, "0c050c050c050c0519711971197119713012301230123012"),
    (0x5ba0, 79, "4cfb4cfb4cfb4cfb4cfb4f934f934f934f934f931c621c621c621c621c62"),
    (0x5ba0, 80, "4193510e1ee54bee"),
    (0x5ba0, 81, ""),
    (0x5ba0, 82, ""),
    (0x5ba0, 83, ""),
    (0x5ba0, 84, "3fa83fa8253f253f1d421d424f474f47"),
    (0x5ba0, 85, "0f5b0f5b0f5b046c046c046c754e754e754e0ca60ca60ca6"),
    (0x5ba0, 86, "6e0f6e0f6e0f6e0f32b332b332b332b35f4c5f4c5f4c5f4c6b906b906b906b90"),
    (0x5ba0, 87, "3df53df53df53df53df5214521452145214521456fcc6fcc6fcc6fcc6fcc25d325d325d325d325d3"),
    (0x5ba0, 88, "781d5d105d5f5da05052"),
    (0x5ba0, 89, ""),
    (0x5ba0, 90, ""),
    (0x5ba0, 91, ""),
    (0x5ba0, 92, "1cf21cf2356135617d9c7d9c5779577912771277"),
    (0x5ba0, 93, "77157715771574fe74fe74fe70387038703839c839c839c8429d429d429d"),
    (0x5ba0, 94, "6d996d996d996d996475647564756475428642864286428601220122012201223525352535253525"),
    (0x5ba0, 95, "392f392f392f392f392f1db71db71db71db71db76bb66bb66bb66bb66bb65035503550355035503508a008a008a008a008a0"),
    (0x5ba0, 96, "1d074a723cb901325bdc679c"),
    (0x5ba0, 97, ""),
    (0x5ba0, 98, ""),
    (0x5ba0, 99, ""),
    (0x5ba0, 100, "6edc6edc50e350e321162116536b536b5f215f213add3add"),
    (0x5ba0, 101, "0fef0fef0fef5f105f105f101aa21aa21aa26d2a6d2a6d2a64f764f764f705df05df05df"),
    (0x5ba0, 102, "56a356a356a356a3567756775677567765c065c065c065c037b437b437b437b40f6f0f6f0f6f0f6f037a037a037a037a"),
    (0x5ba0, 103, "12491249124912491249510951095109510951095420542054205420542029d729d729d729d729d713ba13ba13ba13ba13ba299f299f299f299f299f"),
    (0x5ba0, 104, "40b1553449332a843ae6631e685b"),
    (0x5ba0, 105, ""),
    (0x5ba0, 106, ""),
    (0x5ba0, 107, ""),
    (0x5ba0, 108, "5146514603c503c52b902b900b3d0b3d258b258b511f511f2dc82dc8"),
    (0x5ba0, 109, "49c949c949c90b220b220b2200ac00ac00ac5b0c5b0c5b0c0971097109710f510f510f516fa86fa86fa8"),
    (0x5ba0, 110, "0d6d0d6d0d6d0d6d2cb92cb92cb92cb9753a753a753a753a2f062f062f062f061859185918591859225c225c225c225c6e7b6e7b6e7b6e7b"),
    (0x5ba0, 111, "45a345a345a345a345a37f3b7f3b7f3b7f3b7f3b094a094a094a094a094a02d902d902d902d902d925d425d425d425d425d410711071107110711071554f554f554f554f554f"),
    (0x5ba0, 112, "12fb55363ead69d6419065006e556645"),
    (0x5ba0, 113, ""),
    (0x5ba0, 114, ""),
    (0x5ba0, 115, ""),
    (0x5ba0, 116, "0430043075e775e7590a590a5acf5acf497549753f813f810062006262ee62ee"),
    (0x5ba0, 117, "34a334a334a37114711471145e565e565e563b0e3b0e3b0e2feb2feb2feb47a347a347a3661266126612668166816681"),
    (0x5ba0, 118, "19b719b719b719b7475b475b475b475b3cb43cb43cb43cb42b382b382b382b3803c303c303c303c34a9e4a9e4a9e4a9e5f355f355f355f3502be02be02be02be"),
    (0x5ba0, 119, "72fd72fd72fd72fd72fd740d740d740d740d740d0ad40ad40ad40ad40ad4431b431b431b431b431b3f0e3f0e3f0e3f0e3f0e0323032303230323032371f971f971f971f971f977d577d577d577d577d5"),
    (0x5ba0, 120, "63a5527865276aa867da71227e8f6fd712d6"),
    (0x5ba0, 121, ""),
    (0x5ba0, 122, ""),
    (0x5ba0, 123, ""),
    (0x5ba0, 124, "67da67da7b697b6915a415a4462146215aff5aff566356636b1c6b1c1d601d6059ab59ab"),
    (0x5ba0, 125, "0cbd0cbd0cbd20a620a620a60b600b600b6071707170717068856885688502d502d502d518dc18dc18dc43034303430305b605b605b6"),
    (0x5ba0, 126, "2361236123612361123d123d123d123d202e202e202e202e1c2a1c2a1c2a1c2a19cd19cd19cd19cd7020702070207020050f050f050f050f75f075f075f075f05f625f625f625f62"),
    (0x5ba0, 127, "4e574e574e574e574e5733df33df33df33df33df711e711e711e711e711e76bd76bd76bd76bd76bd0748074807480748074839b539b539b539b539b53c033c033c033c033c0342d742d742d742d742d737a037a037a037a037a0"),
    (0x5ba0, 128, "1aef591a34e1059a458433a478a918292c20"),
    (0x5ba0, 129, ""),
    (0x5ba0, 130, ""),
    (0x5ba0, 131, ""),
    (0x5ba0, 132, "7bc47bc4782b782b5d5e5d5e69536953760976090985098555d655d64892489264f564f5"),
    (0x5ba0, 133, "1dd71dd71dd74a384a384a38782a782a782a0e320e320e327b3f7b3f7b3f3cc73cc73cc72846284628465ee55ee55ee5313031303130"),
    (0x5ba0, 134, "6ecb6ecb6ecb6ecb257f257f257f257f37a837a837a837a809fc09fc09fc09fc4e574e574e574e57330233023302330257e957e957e957e916e216e216e216e25e6c5e6c5e6c5e6c"),
    (0x5ba0, 135, "37d137d137d137d137d14e714e714e714e714e717fa87fa87fa87fa87fa84d9f4d9f4d9f4d9f4d9f3e823e823e823e823e821807180718071807180723ad23ad23ad23ad23ad1e391e391e391e391e393c1a3c1a3c1a3c1a3c1a"),
    (0x5ba0, 136, "48d9351c3d9b222c0eee60865903233b5e4a"),
    (0x5ba0, 137, ""),
    (0x5ba0, 138, ""),
    (0x5ba0, 139, ""),
    (0x5ba0, 140, "548e548e004d004d541854180845084562b362b3710771074cb04cb0648464843abf3abf"),
    (0x5ba0, 141, "5bf15bf15bf13d6a3d6a3d6a44744474447429342934293437f937f937f915b915b915b94c304c304c306207620762070faa0faa0faa"),
    (0x5ba0, 142, "63b563b563b563b535013501350135011b421b421b421b421c8e1c8e1c8e1c8e29812981298129814f244f244f244f2467c367c367c367c355d455d455d455d41d161d161d161d16"),
    (0x5ba0, 143, "274b274b274b274b274b03c303c303c303c303c31312131213121312131213c113c113c113c113c140fc40fc40fc40fc40fc1e391e391e391e391e3924f724f724f724f724f761db61db61db61db61db00940094009400940094"),
    (0x5ba0, 144, "00000000000000010002000400080010000000000000002000400080010002000000000000000400080010002000400000000000000000000000000000000000"),
    (0x5ba0, 145, "0000000000000000000000000001000100020002000400040008000800100010000000000000000000000000002000200040004000800080010001000200020000000000000000000000000004000400080008001000100020002000400040000000000000000000000000000000000000000000000000000000000000000000"),
    (0x5ba0, 146, "000000000000000000000000000000000000000100010001000200020002000400040004000800080008001000100010000000000000000000000000000000000000002000200020004000400040008000800080010001000100020002000200000000000000000000000000000000000000040004000400080008000800100010001000200020002000400040004000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000"),
    (0x5ba0, 147, "00000000000000000000000000000000000000000000000000010001000100010002000200020002000400040004000400080008000800080010001000100010000000000000000000000000000000000000000000000000002000200020002000400040004000400080008000800080010001000100010002000200020002000000000000000000000000000000000000000000000000000400040004000400080008000800080010001000100010002000200020002000400040004000400000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000"),
    (0x5ba0, 148, "7fff7fff7fff7ffe7ffd7ffb7ff77fef7fff7fff7fff7fdf7fbf7f7f7eff7dff7fff7fff7fff7bff77ff6fff5fff3fff7fff7fff7fff7fff7fff7fff7fff7fff"),
    (0x5ba0, 149, "7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7ffe7ffe7ffe7ffe7ffd7ffd7ffd7ffd7ffb7ffb7ffb7ffb7ff77ff77ff77ff77fef7fef7fef7fef7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fdf7fdf7fdf7fdf7fbf7fbf7fbf7fbf7f7f7f7f7f7f7f7f7eff7eff7eff7eff7dff7dff7dff7dff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7bff7bff7bff7bff77ff77ff77ff77ff6fff6fff6fff6fff5fff5fff5fff5fff3fff3fff3fff3fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff7fff"),
    (0x5ba0, 150, "00007fff00007fff00007fff00007fff00007fff00007fff00007fff00007fff00007fff00007fff00007fff00007fff00007fff00007fff00007fff00007fff"),
    (0x5ba0, 151, "000000007fff7fff000000007fff7fff000000007fff7fff000000007fff7fff000000007fff7fff000000007fff7fff000000007fff7fff000000007fff7fff000000007fff7fff000000007fff7fff000000007fff7fff000000007fff7fff000000007fff7fff000000007fff7fff000000007fff7fff000000007fff7fff"),
    (0x5ba0, 152, ""),
    (0x5cc0, 0, ""),
    (0x5cc0, 1, ""),
    (0x5cc0, 2, ""),
    (0x5cc0, 3, ""),
    (0x5cc0, 4, ""),
    (0x5cc0, 5, ""),
    (0x5cc0, 6, ""),
    (0x5cc0, 7, ""),
    (0x5cc0, 8, ""),
    (0x5cc0, 9, ""),
    (0x5cc0, 10, ""),
    (0x5cc0, 11, ""),
    (0x5cc0, 12, ""),
    (0x5cc0, 13, ""),
    (0x5cc0, 14, ""),
    (0x5cc0, 15, ""),
    (0x5cc0, 16, ""),
    (0x5cc0, 17, ""),
    (0x5cc0, 18, ""),
    (0x5cc0, 19, ""),
    (0x5cc0, 20, ""),
    (0x5cc0, 21, ""),
    (0x5cc0, 22, ""),
    (0x5cc0, 23, ""),
    (0x5cc0, 24, ""),
    (0x5cc0, 25, ""),
    (0x5cc0, 26, ""),
    (0x5cc0, 27, ""),
    (0x5cc0, 28, ""),
    (0x5cc0, 29, ""),
    (0x5cc0, 30, ""),
    (0x5cc0, 31, ""),
    (0x5cc0, 32, "f00b"),
    (0x5cc0, 33, ""),
    (0x5cc0, 34, ""),
    (0x5cc0, 35, ""),
    (0x5cc0, 36, "50205020"),
    (0x5cc0, 37, "581358135813"),
    (0x5cc0, 38, "d7c7d7c7d7c7d7c7"),
    (0x5cc0, 39, "474d474d474d474d474d"),
    (0x5cc0, 40, "6c95"),
    (0x5cc0, 41, ""),
    (0x5cc0, 42, ""),
    (0x5cc0, 43, ""),
    (0x5cc0, 44, "924a924a"),
    (0x5cc0, 45, "4b0d4b0d4b0d"),
    (0x5cc0, 46, "3e713e713e713e71"),
    (0x5cc0, 47, "89078907890789078907"),
    (0x5cc0, 48, "763f"),
    (0x5cc0, 49, ""),
    (0x5cc0, 50, ""),
    (0x5cc0, 51, ""),
    (0x5cc0, 52, "e574e574"),
    (0x5cc0, 53, "182718271827"),
    (0x5cc0, 54, "601b601b601b601b"),
    (0x5cc0, 55, "df01df01df01df01df01"),
    (0x5cc0, 56, "24e9a42c"),
    (0x5cc0, 57, ""),
    (0x5cc0, 58, ""),
    (0x5cc0, 59, ""),
    (0x5cc0, 60, "89de89de421d421d"),
    (0x5cc0, 61, "c781c781c781e5dae5dae5da"),
    (0x5cc0, 62, "14e514e514e514e51951195119511951"),
    (0x5cc0, 63, "311b311b311b311b311b9e339e339e339e339e33"),
    (0x5cc0, 64, "d8d34dae4c45"),
    (0x5cc0, 65, ""),
    (0x5cc0, 66, ""),
    (0x5cc0, 67, ""),
    (0x5cc0, 68, "ff28ff284fdf4fdf42c242c2"),
    (0x5cc0, 69, "58fb58fb58fbf70cf70cf70cf18ef18ef18e"),
    (0x5cc0, 70, "5cef5cef5cef5cef3013301330133013ffecffecffecffec"),
    (0x5cc0, 71, "c755c755c755c755c7550d850d850d850d850d85c76cc76cc76cc76cc76c"),
    (0x5cc0, 72, "39dd99d094ff"),
    (0x5cc0, 73, ""),
    (0x5cc0, 74, ""),
    (0x5cc0, 75, ""),
    (0x5cc0, 76, "f5d2f5d2b441b441979c979c"),
    (0x5cc0, 77, "547554755475abdeabdeabde035803580358"),
    (0x5cc0, 78, "8019801980198019af75af75af75af758266826682668266"),
    (0x5cc0, 79, "018f018f018f018f018fda97da97da97da97da9743564356435643564356"),
    (0x5cc0, 80, "1007c892b7b99492"),
    (0x5cc0, 81, ""),
    (0x5cc0, 82, ""),
    (0x5cc0, 83, ""),
    (0x5cc0, 84, "7d7c7d7c4f634f630a760a76f2ebf2eb"),
    (0x5cc0, 85, "4a0f4a0f4a0f7450745074500c220c220c228b0a8b0a8b0a"),
    (0x5cc0, 86, "1e431e431e431e43b757b757b757b7572500250025002500b094b094b094b094"),
    (0x5cc0, 87, "a009a009a009a009a0094d294d294d294d294d293040304030403040304009370937093709370937"),
    (0x5cc0, 88, "8b5151f4d493234424a6"),
    (0x5cc0, 89, ""),
    (0x5cc0, 90, ""),
    (0x5cc0, 91, ""),
    (0x5cc0, 92, "c646c64631053105f350f3502e7d2e7d33eb33eb"),
    (0x5cc0, 93, "21c921c921c9e862e862e8622c4c2c4c2c4cda8cda8cda8c5e315e315e31"),
    (0x5cc0, 94, "f7adf7adf7adf7adb7f9b7f9b7f9b7f947ba47ba47ba47ba6b266b266b266b26d299d299d299d299"),
    (0x5cc0, 95, "9a839a839a839a839a83c57bc57bc57bc57bc57b664a664a664a664a664a8719871987198719871998149814981498149814"),
    (0x5cc0, 96, "03bbf5f663adf596cdf06e80"),
    (0x5cc0, 97, ""),
    (0x5cc0, 98, ""),
    (0x5cc0, 99, ""),
    (0x5cc0, 100, "48504850c167c167ca6aca6ab98fb98f6fd56fd58da18da1"),
    (0x5cc0, 101, "03c303c303c3f014f014f014e376e376e3763eae3eae3eaeb74bb74bb74b166316631663"),
    (0x5cc0, 102, "1417141714171417513b513b513b513b6a946a946a946a945f985f985f985f98fd63fd63fd63fd6328be28be28be28be"),
    (0x5cc0, 103, "193d193d193d193d193df34df34df34df34df34dc594c594c594c594c594ebbbebbbebbbebbbebbb8e4e8e4e8e4e8e4e8e4e7a637a637a637a637a63"),
    (0x5cc0, 104, "09259c98f4c77b88565a62e2b44f"),
    (0x5cc0, 105, ""),
    (0x5cc0, 106, ""),
    (0x5cc0, 107, ""),
    (0x5cc0, 108, "d35ad35a9049904957a457a4946194610ebf0ebfa763a763579c579c"),
    (0x5cc0, 109, "57dd57dd57ddab66ab66ab66d1a0d1a0d1a06f906f906f90d465d465d46550d550d550d5399c399c399c"),
    (0x5cc0, 110, "cba1cba1cba1cba17b1d7b1d7b1d7b1d758e758e758e758e556a556a556a556a1d6d1d6d1d6d1d6dafe0afe0afe0afe0dc4fdc4fdc4fdc4f"),
    (0x5cc0, 111, "a417a417a417a417a417d6bfd6bfd6bfd6bfd6bf8dde8dde8dde8dde8dde5edd5edd5edd5edd5edd6ac86ac86ac86ac86ac833753375337533753375d0c3d0c3d0c3d0c3d0c3"),
    (0x5cc0, 112, "8bcf85da7801451ae5e4e4049cc9e349"),
    (0x5cc0, 113, ""),
    (0x5cc0, 114, ""),
    (0x5cc0, 115, ""),
    (0x5cc0, 116, "578457847deb7deb9afe9afe0ed30ed368c968c919c519c5e116e1162e322e32"),
    (0x5cc0, 117, "bdf7bdf7bdf77a587a587a58ef2aef2aef2a7cf27cf27cf23dbf3dbf3dbfa8c7a8c7a8c7d446d446d446376537653765"),
    (0x5cc0, 118, "ae6bae6bae6bae6b557f557f557f557f70a870a870a870a864fc64fc64fc64fc129712971297129789a289a289a289a2e629e629e629e6298802880288028802"),
    (0x5cc0, 119, "daf1daf1daf1daf1daf197d197d197d197d197d14f484f484f484f484f4828bf28bf28bf28bf28bfcd62cd62cd62cd62cd6254075407540754075407042d042d042d042d042d5ad95ad95ad95ad95ad9"),
    (0x5cc0, 120, "a39931bc157b3a4cf48e61a6e143159b704a"),
    (0x5cc0, 121, ""),
    (0x5cc0, 122, ""),
    (0x5cc0, 123, ""),
    (0x5cc0, 124, "0cce0cce920d920de478e47890c590c5161316131ca71ca732b032b01a441a44035f035f"),
    (0x5cc0, 125, "163116311631fceafceafcea5bb45bb45bb4b6f4b6f4b6f4a339a339a3395e795e795e79405040504050e9c7e9c7e9c7d7aad7aad7aa"),
    (0x5cc0, 126, "7c557c557c557c554081408140814081bbe2bbe2bbe2bbe2d62ed62ed62ed62efcc1fcc1fcc1fcc136043604360436040a030a030a030a0349b449b449b449b448f648f648f648f6"),
    (0x5cc0, 127, "c60bc60bc60bc60bc60b9e839e839e839e839e83b1d2b1d2b1d2b1d2b1d2f921f921f921f921f9216e1c6e1c6e1c6e1c6e1cec59ec59ec59ec59ec5912b712b712b712b712b7561b561b561b561b561b1a741a741a741a741a74"),
    (0x5cc0, 128, "a063503e24f5833e2a58b3e8ca1dd56d5194"),
    (0x5cc0, 129, ""),
    (0x5cc0, 130, ""),
    (0x5cc0, 131, ""),
    (0x5cc0, 132, "7b587b583cef3cefac12ac12ea77ea77d67dd67d08490849946a946a67f667f620092009"),
    (0x5cc0, 133, "888b888b888b0b3c0b3c0b3c875e875e875ea596a596a596fcb3fcb3fcb3c9abc9abc9ab455a455a455a2aa92aa92aa9cee4cee4cee4"),
    (0x5cc0, 134, "4d5f4d5f4d5f4d5ff443f443f443f443ef5cef5cef5cef5c40e040e040e040e03c2b3c2b3c2b3c2b6d066d066d066d06a81da81da81da81d87068706870687068940894089408940"),
    (0x5cc0, 135, "8d258d258d258d258d25a2f5a2f5a2f5a2f5a2f5bd9cbd9cbd9cbd9cbd9c9823982398239823982354f654f654f654f654f6344b344b344b344b344b4441444144414441444121fd21fd21fd21fd21fd376e376e376e376e376e"),
    (0x5cc0, 136, "2a6de1405eaf77907742e2cac6d70aff3bde"),
    (0x5cc0, 137, ""),
    (0x5cc0, 138, ""),
    (0x5cc0, 139, ""),
    (0x5cc0, 140, "5ae25ae206510651c1ccc1cc23a923a9b1e7b1e78c8b8c8b9644964497489748e9f3e9f3"),
    (0x5cc0, 141, "8d258d258d25d4eed4eed4ee22282228222800f800f800f8726d726d726daa7daa7daa7dc384c384c384da4bda4bda4b8c5e8c5e8c5e"),
    (0x5cc0, 142, "616961696169616950a550a550a550a5cad6cad6cad6cad67d727d727d727d7268b568b568b568b526a826a826a826a86837683768376837a818a818a818a81880aa80aa80aa80aa"),
    (0x5cc0, 143, "a89fa89fa89fa89fa89f9ce79ce79ce79ce79ce7b266b266b266b266b2662de52de52de52de52de5c1f0c1f0c1f0c1f0c1f0a3dda3dda3dda3dda3dd28eb28eb28eb28eb28ebf67ff67ff67ff67ff67f4c884c884c884c884c88"),
    (0x5cc0, 144, "00000000000000010002000400080010000000000020004000800100020004000000000000000800100020004000800000000000000000000000000000000000"),
    (0x5cc0, 145, "0000000000000000000000000001000100020002000400040008000800100010000000000000000000200020004000400080008001000100020002000400040000000000000000000000000008000800100010002000200040004000800080000000000000000000000000000000000000000000000000000000000000000000"),
    (0x5cc0, 146, "000000000000000000000000000000000000000100010001000200020002000400040004000800080008001000100010000000000000000000000000002000200020004000400040008000800080010001000100020002000200040004000400000000000000000000000000000000000000080008000800100010001000200020002000400040004000800080008000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000"),
    (0x5cc0, 147, "00000000000000000000000000000000000000000000000000010001000100010002000200020002000400040004000400080008000800080010001000100010000000000000000000000000000000000020002000200020004000400040004000800080008000800100010001000100020002000200020004000400040004000000000000000000000000000000000000000000000000000800080008000800100010001000100020002000200020004000400040004000800080008000800000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000"),
    (0x5cc0, 148, "fffffffffffffffefffdfffbfff7ffefffffffffffdfffbfff7ffefffdfffbfffffffffffffff7ffefffdfffbfff7fffffffffffffffffffffffffffffffffff"),
    (0x5cc0, 149, "fffffffffffffffffffffffffffffffffffffffffffffffffffefffefffefffefffdfffdfffdfffdfffbfffbfffbfffbfff7fff7fff7fff7ffefffefffefffefffffffffffffffffffffffffffffffffffdfffdfffdfffdfffbfffbfffbfffbfff7fff7fff7fff7ffefffefffefffefffdfffdfffdfffdfffbfffbfffbfffbfffffffffffffffffffffffffffffffffffffffffffffffffff7fff7fff7fff7ffefffefffefffefffdfffdfffdfffdfffbfffbfffbfffbfff7fff7fff7fff7fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff"),
    (0x5cc0, 150, "0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff0000ffff"),
    (0x5cc0, 151, "00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff00000000ffffffff"),
    (0x5cc0, 152, ""),
];
