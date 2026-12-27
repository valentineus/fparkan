use super::{call, fill, packet, put_words, run, x87_state, Lcg, BUFFER, CELL, MXCSRS};
use crate::{oracle, property, X87Stack};

const RVA: u32 = 0x14330;
const LAYOUTS: [(u32, u32); 6] = [(0, 64), (1, 65), (64, 64), (68, 64), (56, 64), (0, 4)];
const DIAGONALS: [[u32; 3]; 8] = [
    [0x3f80_0000; 3],
    [0x3f80_0000, 0xbf80_0000, 0xbf80_0000],
    [0xbf80_0000, 0x3f80_0000, 0xbf80_0000],
    [0xbf80_0000, 0xbf80_0000, 0x3f80_0000],
    [0; 3],
    [0xbf80_0000; 3],
    [0x7fc0_1234, 0, 0],
    [0, 0x7f80_0111, 0],
];

fn fixed_matrix(diagonal: [u32; 3]) -> [u32; 16] {
    let mut matrix = [0; 16];
    matrix[0] = diagonal[0];
    matrix[5] = diagonal[1];
    matrix[10] = diagonal[2];
    matrix[15] = 0x3f80_0000;
    matrix
}

fn fixed() -> Vec<Vec<u8>> {
    let mut rng = Lcg(RVA);
    let mut cases = Vec::new();
    for diagonal in DIAGONALS {
        for (destination, source) in LAYOUTS {
            for occupied in [0, 2, 4] {
                let mut memory = fill(&mut rng, 2);
                put_words(&mut memory[source as usize..], &fixed_matrix(diagonal));
                let stack = x87_state(&mut rng, occupied);
                cases.push(packet(
                    RVA,
                    call(destination, source, [0; 4]),
                    0x1f80,
                    rng.next(),
                    &stack,
                    &memory,
                ));
            }
        }
    }
    cases
}

#[test]
fn half_turns_select_each_diagonal() {
    for axis in 0..3 {
        let mut diagonal = [0xbf80_0000; 3];
        diagonal[axis] = 0x3f80_0000;
        let mut memory = [0; 512];
        put_words(&mut memory[64..], &fixed_matrix(diagonal));
        let mut bytes = packet(
            RVA,
            call(0, 64, [0; 4]),
            0x1f80,
            0,
            &X87Stack::EMPTY,
            &memory,
        );
        run(&mut bytes);
        let mut expected = [0; 4];
        expected[axis + 1] = 0x3f80_0000;
        let mut actual = [0; 4];
        for (word, bytes) in actual.iter_mut().zip(bytes[BUFFER..].chunks_exact(4)) {
            *word = u32::from_le_bytes(bytes.try_into().unwrap());
        }
        assert_eq!(actual, expected, "axis {axis}");
    }
}

#[test]
fn disjoint_words_preserve_stack_and_scratch() {
    use crate::ngi32::matrix_quaternion::{matrix_quaternion_14330, matrix_quaternion_words_14330};

    let mut rng = Lcg(RVA);
    for diagonal in DIAGONALS {
        for pattern in 0..5 {
            let mut matrix = std::array::from_fn(|_| rng.word(pattern));
            matrix[0] = diagonal[0];
            matrix[5] = diagonal[1];
            matrix[10] = diagonal[2];
            for occupied in [0, 2, 4] {
                let mut memory = [0u8; 80];
                put_words(&mut memory[16..], &matrix);
                let mut raw_stack = x87_state(&mut rng, occupied);
                let mut words_stack = raw_stack;
                let mut raw_scratch = rng.next();
                let mut words_scratch = raw_scratch;
                let mut output = [0xa5a5_a5a5; 4];
                matrix_quaternion_14330(
                    &mut memory,
                    0,
                    16,
                    &mut raw_stack,
                    &mut raw_scratch,
                    &super::super::normal::TABLE,
                );
                matrix_quaternion_words_14330(
                    &mut output,
                    &matrix,
                    &mut words_stack,
                    &mut words_scratch,
                    &super::super::normal::TABLE,
                );
                let raw: [u32; 4] = std::array::from_fn(|i| {
                    u32::from_le_bytes(memory[i * 4..i * 4 + 4].try_into().unwrap())
                });
                assert_eq!(output, raw);
                assert_eq!(words_stack, raw_stack);
                assert_eq!(words_scratch, raw_scratch);
            }
        }
    }
}

#[test]
#[ignore = "requires GOG Ngi32.dll and the x86 oracle"]
fn fixed_matches_original() {
    let inputs = fixed();
    for batch in inputs.chunks(64) {
        oracle::compare_abi("Ngi32.dll", RVA, CELL, "ngifast", batch, run);
    }
}

#[test]
#[ignore = "requires GOG Ngi32.dll and the x86 oracle"]
fn generated_matches_original() {
    use proptest::prelude::*;
    property::compare(
        "Ngi32.dll RVA 0x14330",
        property::seed(u64::from(RVA)),
        1024,
        (
            any::<u32>(),
            0_usize..LAYOUTS.len(),
            0_usize..DIAGONALS.len(),
            0_usize..=4,
            0_usize..MXCSRS.len(),
            0_u32..5,
        ),
        |(seed, layout, diagonal, occupied, mode, pattern)| {
            let mut rng = Lcg(seed);
            let mut memory = fill(&mut rng, pattern);
            let (dst, src) = LAYOUTS[layout];
            let mut matrix = std::array::from_fn::<_, 16, _>(|_| rng.word(pattern));
            if pattern != 2 {
                let diagonal = DIAGONALS[diagonal];
                matrix[0] = diagonal[0];
                matrix[5] = diagonal[1];
                matrix[10] = diagonal[2];
            }
            put_words(&mut memory[src as usize..], &matrix);
            let stack = x87_state(&mut rng, occupied);
            packet(
                RVA,
                call(dst, src, [0; 4]),
                MXCSRS[mode],
                rng.next(),
                &stack,
                &memory,
            )
        },
        |inputs| oracle::original_results("Ngi32.dll", RVA, CELL, "ngifast", inputs),
        run,
    );
}
