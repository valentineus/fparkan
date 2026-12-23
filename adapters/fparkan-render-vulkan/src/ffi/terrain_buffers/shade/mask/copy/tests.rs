use super::*;

const SOURCE: u32 = 0x30000000;
const DESTINATION: u32 = 0x40000000;
const PLANES: usize = 0x1f4 / 4;
const FRUSTUM: usize = 0x568 / 4;
const PLANES_OFFSETS: [u32; 4] = [0, 0xc, 8, 4];
const FRUSTUM_OFFSETS: [[u32; 3]; 4] = [
    [0x10, 0x130, 0x320],
    [0xc, 0x12c, 0x32c],
    [8, 0x138, 0x328],
    [4, 0x134, 0x324],
];

fn input_words(words: &mut [u32]) {
    for (i, word) in words.iter_mut().enumerate() {
        *word = 0x9e3779b9u32.wrapping_mul(i as u32 + 1) ^ 0x7f812345;
    }
}

// s7l2-copy.cpp sigL, with the original logical offsets of pointer fields.
fn signature(words: &[u32], base: u32, pointer_fields: &[usize]) -> u32 {
    words
        .iter()
        .enumerate()
        .fold(0x811c9dc5, |hash, (i, &word)| {
            let word = if pointer_fields.contains(&i) {
                word.wrapping_sub(base)
            } else {
                word
            };
            (hash ^ word).wrapping_mul(0x01000193)
        })
}

#[test]
fn copy_planes_matches_all_native_alignments() {
    // s7l2-copy.txt, C 1c000. Rows are source alignments, columns destination.
    let input_signatures = [0x23fb6367, 0x17fb5083, 0x1bfb56cf, 0x1ffb5d1b];
    let output_signatures = [
        [0x4e887213, 0x5fa41237, 0xbceb1a63, 0x5c40cf57],
        [0x1ea4f333, 0xc3eb06df, 0x1f489803, 0xfd3513ff],
        [0xfe68274b, 0x98e0815f, 0xa96cc16b, 0x627f148f],
        [0xea1ee533, 0x7f2a2fff, 0x27d76303, 0x5a7925bf],
    ];
    for (a, source_offset) in PLANES_OFFSETS.into_iter().enumerate() {
        for (b, destination_offset) in PLANES_OFFSETS.into_iter().enumerate() {
            let source = SOURCE + a as u32 * 4;
            let destination = DESTINATION + b as u32 * 4;
            let s = 4 + a;
            let d = 4 + b;
            let mut src = [0xcccccccc; PLANES + 11];
            let mut dst = [0xbaadf00d; PLANES + 11];
            input_words(&mut src[s..s + PLANES]);
            src[s + 0x1f0 / 4] = source + source_offset;
            let before = src;
            let mut expected = dst;
            expected[d + 0x1f0 / 4] = destination + destination_offset;
            let from = s + source_offset as usize / 4;
            let to = d + destination_offset as usize / 4;
            expected[to..to + 24].copy_from_slice(&src[from..from + 24]);

            assert_eq!(
                copy_planes_1c000(
                    &mut dst[d..d + PLANES],
                    destination,
                    &src[s..s + PLANES],
                    source
                ),
                destination
            );
            assert_eq!(dst, expected, "{a} -> {b}");
            assert_eq!(src, before, "{a} -> {b}");
            assert_eq!(
                signature(&src[s..s + PLANES], source, &[0x1f0 / 4]),
                input_signatures[a]
            );
            assert_eq!(
                signature(&dst[d..d + PLANES], destination, &[0x1f0 / 4]),
                output_signatures[a][b],
                "{a} -> {b}"
            );
        }
    }
}

fn prepare_frustum(words: &mut [u32], source: u32, offsets: [u32; 3]) {
    input_words(words);
    for (slot, offset) in [0, 0x31c / 4, 0x510 / 4].into_iter().zip(offsets) {
        words[slot] = source + offset;
    }
}

fn expected_frustum(
    dst: &mut [u32],
    destination: u32,
    src: &[u32],
    source_offsets: [u32; 3],
    destination_offsets: [u32; 3],
) {
    // The byte ranges used by the independent C++ oracle comparison.
    for ((slot, count), (source_offset, destination_offset)) in
        [(0, 16), (0x31c / 4, 24), (0x510 / 4, 24)]
            .into_iter()
            .zip(source_offsets.into_iter().zip(destination_offsets))
    {
        dst[slot] = destination + destination_offset;
        let from = source_offset as usize / 4;
        let to = destination_offset as usize / 4;
        dst[to..to + count].copy_from_slice(&src[from..from + count]);
    }
    dst[0x50 / 4..0x12c / 4].copy_from_slice(&src[0x50 / 4..0x12c / 4]);
    dst[0x514 / 4..0x564 / 4].copy_from_slice(&src[0x514 / 4..0x564 / 4]);
    let mut last = dst[0x564 / 4].to_le_bytes();
    last[..3].copy_from_slice(&src[0x564 / 4].to_le_bytes()[..3]);
    dst[0x564 / 4] = u32::from_le_bytes(last);
}

#[test]
fn copy_frustum_matches_all_native_alignments() {
    // s7l2-copy.txt, C 4dee0.
    let input_signatures = [0x4ca2a487, 0xd4e8c93b, 0xeb7fed7f, 0x6a519763];
    let output_signatures = [
        [0xa9ea9c4a, 0xe362cda6, 0x5baa36a2, 0xc88f8b1e],
        [0xb70736b2, 0xc76dfd2e, 0x0bdb9b4a, 0x7ab6f756],
        [0xcbb56a1a, 0x03f51626, 0xc4dfb972, 0xce0ecb9e],
        [0xd6f53172, 0x7709268e, 0xbad3344a, 0xeade2966],
    ];
    for (a, source_offsets) in FRUSTUM_OFFSETS.into_iter().enumerate() {
        for (b, destination_offsets) in FRUSTUM_OFFSETS.into_iter().enumerate() {
            let source = SOURCE + a as u32 * 4;
            let destination = DESTINATION + b as u32 * 4;
            let s = 4 + a;
            let d = 4 + b;
            let mut src = [0xcccccccc; FRUSTUM + 11];
            let mut dst = [0xbaadf00d; FRUSTUM + 11];
            prepare_frustum(&mut src[s..s + FRUSTUM], source, source_offsets);
            let before = src;
            let mut expected = dst;
            expected_frustum(
                &mut expected[d..d + FRUSTUM],
                destination,
                &src[s..s + FRUSTUM],
                source_offsets,
                destination_offsets,
            );
            assert_eq!(
                copy_frustum_4dee0(
                    &mut dst[d..d + FRUSTUM],
                    destination,
                    &src[s..s + FRUSTUM],
                    source
                ),
                destination
            );
            assert_eq!(dst, expected, "{a} -> {b}");
            assert_eq!(src, before, "{a} -> {b}");
            assert_eq!(
                signature(&src[s..s + FRUSTUM], source, &[0, 0x31c / 4, 0x510 / 4]),
                input_signatures[a]
            );
            assert_eq!(
                signature(
                    &dst[d..d + FRUSTUM],
                    destination,
                    &[0, 0x31c / 4, 0x510 / 4]
                ),
                output_signatures[a][b],
                "{a} -> {b}"
            );
        }
    }
}

#[test]
fn assign_frustum_preserves_the_existing_matrix_pointer() {
    for (a, source_offsets) in FRUSTUM_OFFSETS.into_iter().enumerate() {
        for (b, constructor_offsets) in FRUSTUM_OFFSETS.into_iter().enumerate() {
            let source = SOURCE + a as u32 * 4;
            let destination = DESTINATION + b as u32 * 4;
            let s = 4 + a;
            let d = 4 + b;
            let mut src = [0xcccccccc; FRUSTUM + 11];
            prepare_frustum(&mut src[s..s + FRUSTUM], source, source_offsets);
            let before = src;
            // Supply an existing, distinct DWORD-aligned location for the matrix.
            let mut destination_offsets = constructor_offsets;
            destination_offsets[0] = 4 + b as u32 * 4;
            assert_ne!(destination_offsets[0], constructor_offsets[0]);
            let mut dst = [0xbaadf00d; FRUSTUM + 11];
            dst[d] = destination + destination_offsets[0];
            let mut expected = dst;
            expected_frustum(
                &mut expected[d..d + FRUSTUM],
                destination,
                &src[s..s + FRUSTUM],
                source_offsets,
                destination_offsets,
            );
            assign_2a172(
                &mut dst[d..d + FRUSTUM],
                destination,
                &src[s..s + FRUSTUM],
                source,
            );
            assert_eq!(dst[d], destination + destination_offsets[0]);
            assert_eq!(dst, expected, "{a} -> {b}");
            assert_eq!(src, before, "{a} -> {b}");
        }
    }
}
