use super::super::mask::{init_278e0_prefix, matrix_24d20};
use fparkan_x87::X87Stack;

// GOG Terrain.dll SHA-256 af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
// s7l1-init.txt, P rows observed on entry to 0x27aa0.
pub(super) fn expected_init(this: u32, background: u32) -> Vec<u32> {
    let mut words = vec![background; 0x1950 / 4];
    for (offset, value) in [
        (0x000, 0x100651c0),
        (0x004, 0x100651a0),
        (0x008, 0x10065190),
        (0x064, 0x3f800000),
        (0x068, 0x42c80000),
        (0x06c, 0x3f800000),
        (0x080, 0),
        (0x084, 0x3f7fff58),
        (0x088, 0),
        (0x08c, 0),
        (0x090, 0x00000280),
        (0x094, 0x000001e0),
        (0x098, 0),
        (0x09c, 0),
        (0x0a0, 0),
        (0x0a4, 0),
        (0x0a8, 0x3f400000),
        (0x0ac, 0x3f0bda7b),
        (0x528, 0),
        (0x52c, 4),
        (0x530, 1),
        (0x534, 0),
        (0x538, 1),
        (0x53c, 2),
        (0x540, 0),
        (0x544, 2),
        (0x548, 3),
        (0x54c, 0),
        (0x550, 3),
        (0x554, 4),
        (0x558, 4),
        (0x55c, 3),
        (0x560, 2),
        (0x564, 0),
        (0x568, 0),
        (0x56c, 0x3f800000),
        (0x570, 0x3f800000),
        (0x574, 0x3f800000),
        (0x578, background & 0xff000000),
    ] {
        words[offset / 4] = value;
    }
    // Six addresses normalized to offsets in the capture, by this % 16.
    let addresses = [
        [0x20, 0x140, 0x340, 0x580, 0x770, 0x970],
        [0x1c, 0x14c, 0x33c, 0x57c, 0x77c, 0x96c],
        [0x18, 0x148, 0x338, 0x588, 0x778, 0x968],
        [0x24, 0x144, 0x334, 0x584, 0x774, 0x964],
    ][(this % 16 / 4) as usize];
    for (field, relative) in [0x14, 0x330, 0x524, 0x76c, 0x960, 0xb54]
        .into_iter()
        .zip(addresses)
    {
        words[field / 4] = this.wrapping_add(relative);
    }
    let start = addresses[0] as usize / 4;
    words[start..start + 16].copy_from_slice(&[
        0x3f800000, 0, 0, 0, 0, 0x3f800000, 0, 0, 0, 0, 0x3f800000, 0, 0, 0, 0, 0x3f800000,
    ]);
    words
}

#[test]
fn terrain_shade_matrix_constructor_matches_native_vectors() {
    // s7l1-arrayprobe.txt, A, all four starting address alignments.
    let values = [
        0x7f800001, 0xff812345, 0x80000000, 0, 0xffffffff, 1, 0x00800000, 0x007fffff, 0x3f800000,
        0xbf800000, 0x7f800000, 0xff800000, 0x12345678, 0x9abcdef0, 0xcdcdcdcd, 0xbaadf00d,
    ];
    for (offset, matrix_offset) in [(0u32, 16), (4, 12), (8, 8), (12, 4)] {
        let this = 0x30000000u32.wrapping_add(offset);
        let mut words = [0xcccccccc; 0x50 / 4];
        let mut expected = words;
        expected[0] = this.wrapping_add(matrix_offset);
        let index = matrix_offset as usize / 4;
        expected[index..index + 16].copy_from_slice(&values);
        assert_eq!(
            matrix_24d20(&mut words, this, values),
            this,
            "A {offset:x} EAX"
        );
        assert_eq!(words, expected, "A {offset:x} block");
    }
}

#[test]
fn terrain_shade_mask_prefix_matches_native_vectors() {
    let one = [0, 0, 0, 0, 0, 0, 0, 0x80, 0xff, 0x3f];
    let tangent = [0x19, 0x52, 0x3a, 0x9a, 0xdf, 0x7a, 0xda, 0x8b, 0xfe, 0x3f];
    for offset in [0u32, 4, 8, 12] {
        for fill in [0xbaadf00d, 0xcccccccc] {
            for depth in [0, 1] {
                let this = 0x30000000u32.wrapping_add(offset);
                let mut words = vec![fill; 0x1950 / 4];
                let mut stack = X87Stack::EMPTY;
                if depth == 1 {
                    stack.fld_m32(0x3f800000);
                }
                init_278e0_prefix(&mut words, this, &mut stack);
                let mut expected = X87Stack::EMPTY;
                expected.status = if depth == 0 { 0x0220 } else { 0x3a20 };
                expected.tags = if depth == 0 { 0xffff } else { 0x3fff };
                if depth == 1 {
                    expected.st[0] = one;
                }
                expected.st[6] = one;
                expected.st[7] = tangent;
                assert_eq!(
                    words,
                    expected_init(this, fill),
                    "P {offset:x} {fill:08x} {depth} block"
                );
                assert_eq!(stack, expected, "P {offset:x} {fill:08x} {depth} x87");
            }
        }
    }
}
