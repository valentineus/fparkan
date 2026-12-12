use crate::{
    ngi32::compose::{add_floor, compose, compose_aligned, product},
    oracle::compare_abi,
};

// GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
const ADD_FLOOR: u32 = 0x1d980;
const COMPOSE: u32 = 0x1d9a0;
const COMPOSE_ALIGNED: u32 = 0x1dac0;
const BUFFER: usize = 32;
type Packet = [u8; 288];

const WORD_OFFSETS: [[u32; 3]; 11] = [
    [36, 0, 16],
    [36, 0, 17],
    [36, 1, 20],
    [37, 0, 20],
    [37, 1, 19],
    [0, 0, 16],
    [16, 0, 16],
    [4, 0, 24],
    [1, 0, 24],
    [20, 0, 16],
    [8, 8, 8],
];

const SPECIAL: [u32; 16] = [
    0, 0x80000000, 0x7f800000, 0xff800000, 1, 0x807fffff, 0x3f800000, 0xbf800000, 0x7fc01234,
    0xffc05678, 0x7f800111, 0x40000000, 0x7f7fffff, 0x00800000, 0x34000000, 0xc0000000,
];

fn read_word(bytes: &[u8], index: usize) -> u32 {
    u32::from_le_bytes(bytes[index * 4..index * 4 + 4].try_into().unwrap())
}

fn put_words(bytes: &mut [u8], words: &[u32]) {
    let (slots, _) = bytes.as_chunks_mut::<4>();
    for (slot, word) in slots.iter_mut().zip(words) {
        *slot = word.to_le_bytes();
    }
}

fn vectors(mxcsr: u32) -> Vec<Packet> {
    let mut seed = 1_u32;
    let mut inputs = Vec::new();
    for pattern in 0..3 {
        for [dst, left, right] in WORD_OFFSETS {
            for rva in [COMPOSE, COMPOSE_ALIGNED] {
                if rva == COMPOSE_ALIGNED && (dst | left | right) & 3 != 0 {
                    continue;
                }
                let mut packet = [0; 288];
                put_words(
                    &mut packet[..BUFFER],
                    &[dst * 4, left * 4, right * 4, rva, mxcsr, 0, 0, pattern],
                );
                let (slots, _) = packet[BUFFER..].as_chunks_mut::<4>();
                for slot in slots {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    let word = match pattern {
                        0 => (seed & 0x807fffff) | 0x3f000000,
                        1 => SPECIAL[(seed >> 28) as usize],
                        _ => seed,
                    };
                    *slot = word.to_le_bytes();
                }
                inputs.push(packet);
            }
        }
    }
    inputs
}

fn run(packet: &mut [u8]) -> u32 {
    let [dst, left, right, rva, mut mxcsr] = std::array::from_fn(|i| read_word(packet, i));
    let memory = &mut packet[BUFFER..];
    let eax = match rva {
        ADD_FLOOR => add_floor(memory, dst, left, right, &mut mxcsr),
        COMPOSE => compose(memory, dst, left, right, &mut mxcsr),
        COMPOSE_ALIGNED => compose_aligned(memory, dst, left, right, &mut mxcsr),
        _ => panic!("unknown composition RVA {rva:#x}"),
    };
    put_words(&mut packet[5 * 4..], &[eax, mxcsr]);
    eax
}

// (Vector index, final MXCSR, destination matrix.)
#[rustfmt::skip]
const CAPTURED: &[(usize, u32, [u32; 16])] = &[
    // Alignment dispatch and direct aligned entry.
    (0, 0x1fa0, [
        0xbfa12f4e, 0x3fe4e7e4, 0x3f859c12, 0xbf931480,
        0xbfd9e71b, 0x400d2788, 0x3f6877f6, 0xbfb6e58e,
        0xbe3b5bb8, 0xbf4d7652, 0xbfe91a02, 0x3def0f9c,
        0x3d6ca2d8, 0xbf80528c, 0x3d9d6e6c, 0xbe4a32a2,
    ]),
    (1, 0x1fa0, [
        0xbec403c2, 0x4009293f, 0x3fe09fe3, 0xbfb04c64,
        0xbd297620, 0x3fe09091, 0x3fdaedce, 0xbf955360,
        0x3fb27d4f, 0x3f1e1a0c, 0x401fc04d, 0x3c99ed90,
        0x3edc94c2, 0xc0082a30, 0xbfcc3a09, 0x3fcdb8a6,
    ]),
    // Unaligned right input.
    (2, 0x1fa0, [
        0x3f73f635, 0x3f609de9, 0x3f9b9510, 0xbdc01e78,
        0xbf6cbd5c, 0xbf516ef2, 0xbfa27274, 0xbd874a80,
        0xbf6e54a8, 0xbf8757b6, 0x3f9baa37, 0xbee13bde,
        0xbf6ff1bc, 0xbf22d2c4, 0xbf2f6412, 0x400d4bc1,
    ]),
    // The destination is the right matrix.
    (8, 0x1fa0, [
        0x3ebb1166, 0x3d1598e0, 0x3f5d8fee, 0xbf153a28,
        0xbea9a23f, 0xbd7bf200, 0xbf9ba814, 0x3ea708b2,
        0xbf58063d, 0xbf67bbe4, 0x3ea42ca6, 0x3fa311ea,
        0xbfa37ca0, 0xbfa86406, 0x3eff0dbc, 0x3fdc2906,
    ]),
    // Each destination row overwrites a word of the following left row.
    (12, 0x1fa0, [
        0x3fa673c4, 0x3e1843a0, 0xbeed13e1, 0x400fb7ee,
        0x400d8022, 0xc052a578, 0x404be92c, 0xbf6ebeaa,
        0x3fc3a31c, 0xbe7ceed0, 0xbce7ece0, 0x401a5875,
        0x3f2d04cc, 0x3e9a2f76, 0x3e81401b, 0xc003be75,
    ]),
    // Distinct NaN payloads and SSE exception flags on the unaligned path.
    (22, 0x1fbb, [
        0xffc05678, 0xffc05678, 0xffc05678, 0xffc05678,
        0xffc05678, 0xffc05678, 0xffc05678, 0xffc05678,
        0xff800000, 0xffc05678, 0xc07ffffd, 0x7fc00111,
        0xffc05678, 0xffc05678, 0xffc05678, 0xffc05678,
    ]),
    (35, 0x1fba, [
        0x7f800000, 0x7b9de74b, 0xd9754fd7, 0x5c7255bf,
        0x768495fd, 0xe46497b4, 0x712c4909, 0xe126f1c8,
        0xfc11bd93, 0xce103752, 0xf6bd60f3, 0x66b7820a,
        0xe291a48f, 0xdbf155d1, 0xb6db0ad2, 0xbcb9530c,
    ]),
];

#[test]
fn composition_matches_captured_matrices_and_mxcsr() {
    let inputs = vectors(0x1f80);
    assert_eq!(inputs.len(), 51);
    for &(index, mxcsr, matrix) in CAPTURED {
        let mut actual = inputs[index];
        let mut expected = actual;
        let dst = read_word(&expected, 0) as usize;
        let right = read_word(&expected, 2);
        put_words(&mut expected[5 * 4..], &[right, mxcsr]);
        put_words(&mut expected[BUFFER + dst..BUFFER + dst + 64], &matrix);
        assert_eq!(run(&mut actual), right, "vector {index}, EAX");
        assert_eq!(actual, expected, "vector {index}, packet");
    }
}

#[test]
fn product_preserves_float_bits_and_mxcsr() {
    let inputs = vectors(0x1f80);
    let (index, expected_mxcsr, expected_matrix) = CAPTURED[5];
    let packet = &inputs[index];
    let left_offset = BUFFER / 4 + (read_word(packet, 1) / 4) as usize;
    let right_offset = BUFFER / 4 + (read_word(packet, 2) / 4) as usize;
    let left = std::array::from_fn(|i| f32::from_bits(read_word(packet, left_offset + i)));
    let right = std::array::from_fn(|i| f32::from_bits(read_word(packet, right_offset + i)));
    let mut mxcsr = read_word(packet, 4);
    assert_eq!(
        product(&left, &right, &mut mxcsr).map(f32::to_bits),
        expected_matrix
    );
    assert_eq!(mxcsr, expected_mxcsr);
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn composition_matches_original() {
    let mut inputs = vectors(0x1f80);
    let ftz = vectors(0x9f80);
    // Cover FTZ on both entries, including overlapping addresses and NaNs.
    inputs.extend([0, 14, 18, 29, 35, 46].map(|i| ftz[i]));
    // Both MXCSR settings with addresses that are unaligned even within a word.
    for (mut packet, offsets) in [
        (inputs[2], [1, 2, 3]),
        (inputs[12], [3, 1, 0]),
        (ftz[22], [2, 1, 3]),
        (ftz[46], [1, 0, 2]),
    ] {
        let addresses = std::array::from_fn::<_, 3, _>(|i| read_word(&packet, i) + offsets[i]);
        put_words(&mut packet, &addresses);
        inputs.push(packet);
    }

    for entry in [COMPOSE, COMPOSE_ALIGNED] {
        let matching: Vec<_> = inputs
            .iter()
            .filter(|packet| read_word(packet.as_slice(), 3) == entry)
            .map(|packet| packet.to_vec())
            .collect();
        for batch in matching.chunks(10) {
            compare_abi("Ngi32.dll", entry, 0x3a0b4, "ngiproject", batch, run);
        }
    }
}

struct AddFloorCapture {
    dst: [u32; 4],
    left: [u32; 4],
    right: [u32; 4],
    result: [u32; 4],
    after: u32,
    ftz_result: [u32; 4],
    ftz_after: u32,
}

const ADD_FLOOR_CAPTURES: [AddFloorCapture; 4] = [
    // Terrain.dll+0x2ef57 in AutoDemo.
    AddFloorCapture {
        dst: [0x3e934fce, 0x3d569b95, 0x3b94bace, 0],
        left: [0, 0, 0, 0x3f800000],
        right: [0x3ed0d0d2, 0x3e64e4e6, 0x3ea8a8a9, 0],
        result: [0x3ed0d0d2, 0x3e64e4e6, 0x3ea8a8a9, 0x3f800000],
        after: 0x1f80,
        ftz_result: [0x3ed0d0d2, 0x3e64e4e6, 0x3ea8a8a9, 0x3f800000],
        ftz_after: 0x9f80,
    },
    // On equal zeros, MAXPS selects the sign from the floor.
    AddFloorCapture {
        dst: [0, 0x80000000, 0x80000000, 0],
        left: [0, 0x80000000, 0, 0x80000000],
        right: [0x80000000, 0, 0x80000000, 0],
        result: [0x80000000, 0, 0x80000000, 0],
        after: 0x1f80,
        ftz_result: [0x80000000, 0, 0x80000000, 0],
        ftz_after: 0x9f80,
    },
    // Unordered lanes select the floor, including its original NaN payload.
    AddFloorCapture {
        dst: [0x7fc01234, 0x7f807777, 0xff800000, 0x3f800000],
        left: [0x3f800000, 0x7fc08888, 0x7f800000, 0x3f800000],
        right: [0x3f800000, 0x40000000, 0xffc0ffff, 0x7f800123],
        result: [0x3f800000, 0x40000000, 0xffc0ffff, 0x7f800123],
        after: 0x1f81,
        ftz_result: [0x3f800000, 0x40000000, 0xffc0ffff, 0x7f800123],
        ftz_after: 0x9f81,
    },
    // Subnormal results with and without FTZ, overflow, and a rounding tie.
    AddFloorCapture {
        dst: [1, 0x807fffff, 0x7f7fffff, 0x3f800000],
        left: [1, 0x007ffffe, 0x7f7fffff, 0x33800000],
        right: [0xbf800000, 0xbf800000, 0, 0x3f000000],
        result: [2, 0x80000001, 0x7f800000, 0x3f800000],
        after: 0x1faa,
        ftz_result: [0, 0x80000000, 0x7f800000, 0x3f800000],
        ftz_after: 0x9fba,
    },
];

fn add_floor_vectors(mxcsr: u32) -> [(Packet, Packet); 4] {
    let [dst, left, right] = [0, 24, 44];
    ADD_FLOOR_CAPTURES.map(|capture| {
        let mut input = [0xa5; 288];
        put_words(
            &mut input[..BUFFER],
            &[dst, left, right, ADD_FLOOR, mxcsr, 0, 0, 0],
        );
        for (offset, words) in [
            (dst, capture.dst),
            (left, capture.left),
            (right, capture.right),
        ] {
            put_words(&mut input[BUFFER + offset as usize..], &words);
        }
        let (result, after) = if mxcsr == 0x9f80 {
            (capture.ftz_result, capture.ftz_after)
        } else {
            (capture.result, capture.after)
        };
        let mut expected = input;
        put_words(&mut expected[5 * 4..BUFFER], &[right, after]);
        put_words(&mut expected[BUFFER + dst as usize..], &result);
        (input, expected)
    })
}

#[test]
fn add_floor_matches_captured_vectors_and_mxcsr() {
    for mxcsr in [0x1f80, 0x9f80] {
        for (index, (mut actual, expected)) in add_floor_vectors(mxcsr).into_iter().enumerate() {
            let eax = run(&mut actual);
            assert_eq!(eax, read_word(&expected, 5), "vector {index}, EAX");
            assert_eq!(
                read_word(&actual, 6),
                read_word(&expected, 6),
                "vector {index}, MXCSR {mxcsr:#x}"
            );
            assert_eq!(actual, expected, "vector {index}, packet, MXCSR {mxcsr:#x}");
        }
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn add_floor_matches_original() {
    for mxcsr in [0x1f80, 0x9f80] {
        let mut inputs: Vec<_> = add_floor_vectors(mxcsr)
            .into_iter()
            .map(|(input, _)| input.to_vec())
            .collect();
        // Full and partial aliases, byte-unaligned sources, and the end of the buffer.
        for [dst, left, right] in [
            [48, 48, 48],
            [32, 32, 240],
            [32, 2, 32],
            [16, 1, 2],
            [32, 27, 39],
            [240, 240, 2],
        ] {
            let mut packet = [0; 288];
            // Preserve a divide-by-zero flag already set on entry.
            put_words(
                &mut packet[..BUFFER],
                &[dst, left, right, ADD_FLOOR, mxcsr | 4, 0, 0, 0],
            );
            for block in packet[BUFFER..].chunks_exact_mut(SPECIAL.len() * 4) {
                put_words(block, &SPECIAL);
            }
            inputs.push(packet.to_vec());
        }
        compare_abi("Ngi32.dll", ADD_FLOOR, 0x3a0b4, "ngiproject", &inputs, run);
    }
}
