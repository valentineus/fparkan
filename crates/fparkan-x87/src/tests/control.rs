use crate::{
    control::{frnd, set_control_word},
    oracle::compare_abi,
    Real,
};

// GOG Control.dll SHA-256 bcb86318089028548a178b03a21accdce15df0cc85ddd91674cf3c2f55012c6e
// RVA 0x34e94: start CW, [ECX, desired, mask], (EAX, updated mask, post CW, SW).
const CONTROL_WORD_VECTORS: [(u16, [u32; 3], (u32, u32, u16, u16)); 8] = [
    (
        0x007f,
        [0xabcd1234, 0x00001b3f, 0x0000ffff],
        (0x0000007f, 0xabcd1b3f, 0x1b7f, 0x0000),
    ),
    (
        0x1b7f,
        [0x1357abcd, 0x0000007f, 0x0000ffff],
        (0x00001b7f, 0x1357007f, 0x007f, 0x0000),
    ),
    (
        0x007f,
        [0xace0fdee, 0x0000173f, 0x0000ffff],
        (0x0000007f, 0xace0173f, 0x177f, 0x0000),
    ),
    (
        0x177f,
        [0x5a5a5678, 0xff000c00, 0x00000c00],
        (0x0000177f, 0x5a5a1f7f, 0x1f7f, 0x0000),
    ),
    (
        0x0f7f,
        [0xfeed1234, 0x77770000, 0x00000000],
        (0x00000f7f, 0xfeed0f7f, 0x0f7f, 0x0000),
    ),
    (
        0x037f,
        [0x00001357, 0xffffffff, 0xffffffff],
        (0x0000037f, 0xffffffff, 0x1f7f, 0x0000),
    ),
    (
        0x1b7f,
        [0xff123456, 0x1234007f, 0xf0f00300],
        (0x00001b7f, 0x1f32187f, 0x187f, 0x0000),
    ),
    (
        0x007f,
        [0xffff0000, 0x00000000, 0x0000ffff],
        (0x0000007f, 0xffff0000, 0x0040, 0x0000),
    ),
];

// RVA 0x34d21: start CW, binary64 bits, post CW, SW, binary80 ST(0) bits.
#[rustfmt::skip]
const FRND_VECTORS: [(u16, u64, u16, u16, u128); 44] = [
    (0x007f, 0x0000_0000_0000_0000, 0x007f, 0x3800, 0x0000_0000_0000_0000_0000),
    (0x007f, 0x8000_0000_0000_0000, 0x007f, 0x3800, 0x8000_0000_0000_0000_0000),
    (0x007f, 0x4004_0000_0000_0000, 0x007f, 0x3820, 0x4000_8000_0000_0000_0000),
    (0x007f, 0xc004_0000_0000_0000, 0x007f, 0x3820, 0xc000_8000_0000_0000_0000),
    (0x007f, 0x400c_0000_0000_0000, 0x007f, 0x3820, 0x4001_8000_0000_0000_0000),
    (0x007f, 0xbfd0_0000_0000_0000, 0x007f, 0x3820, 0x8000_0000_0000_0000_0000),
    (0x007f, 0x0000_0000_0000_0001, 0x007f, 0x3822, 0x0000_0000_0000_0000_0000),
    (0x007f, 0x4330_0000_0000_0001, 0x007f, 0x3800, 0x4033_8000_0000_0000_0800),
    (0x007f, 0x7ff0_0000_0000_0000, 0x007f, 0x3800, 0x7fff_8000_0000_0000_0000),
    (0x007f, 0xfff8_0000_1234_5678, 0x007f, 0x3800, 0xffff_c000_0091_a2b3_c000),
    (0x007f, 0x7ff0_0000_0000_0001, 0x007f, 0x3801, 0x7fff_c000_0000_0000_0800),
    (0x177f, 0x0000_0000_0000_0000, 0x177f, 0x3800, 0x0000_0000_0000_0000_0000),
    (0x177f, 0x8000_0000_0000_0000, 0x177f, 0x3800, 0x8000_0000_0000_0000_0000),
    (0x177f, 0x4004_0000_0000_0000, 0x177f, 0x3820, 0x4000_8000_0000_0000_0000),
    (0x177f, 0xc004_0000_0000_0000, 0x177f, 0x3820, 0xc000_c000_0000_0000_0000),
    (0x177f, 0x400c_0000_0000_0000, 0x177f, 0x3820, 0x4000_c000_0000_0000_0000),
    (0x177f, 0xbfd0_0000_0000_0000, 0x177f, 0x3820, 0xbfff_8000_0000_0000_0000),
    (0x177f, 0x0000_0000_0000_0001, 0x177f, 0x3822, 0x0000_0000_0000_0000_0000),
    (0x177f, 0x4330_0000_0000_0001, 0x177f, 0x3800, 0x4033_8000_0000_0000_0800),
    (0x177f, 0x7ff0_0000_0000_0000, 0x177f, 0x3800, 0x7fff_8000_0000_0000_0000),
    (0x177f, 0xfff8_0000_1234_5678, 0x177f, 0x3800, 0xffff_c000_0091_a2b3_c000),
    (0x177f, 0x7ff0_0000_0000_0001, 0x177f, 0x3801, 0x7fff_c000_0000_0000_0800),
    (0x1b7f, 0x0000_0000_0000_0000, 0x1b7f, 0x3800, 0x0000_0000_0000_0000_0000),
    (0x1b7f, 0x8000_0000_0000_0000, 0x1b7f, 0x3800, 0x8000_0000_0000_0000_0000),
    (0x1b7f, 0x4004_0000_0000_0000, 0x1b7f, 0x3820, 0x4000_c000_0000_0000_0000),
    (0x1b7f, 0xc004_0000_0000_0000, 0x1b7f, 0x3820, 0xc000_8000_0000_0000_0000),
    (0x1b7f, 0x400c_0000_0000_0000, 0x1b7f, 0x3820, 0x4001_8000_0000_0000_0000),
    (0x1b7f, 0xbfd0_0000_0000_0000, 0x1b7f, 0x3820, 0x8000_0000_0000_0000_0000),
    (0x1b7f, 0x0000_0000_0000_0001, 0x1b7f, 0x3822, 0x3fff_8000_0000_0000_0000),
    (0x1b7f, 0x4330_0000_0000_0001, 0x1b7f, 0x3800, 0x4033_8000_0000_0000_0800),
    (0x1b7f, 0x7ff0_0000_0000_0000, 0x1b7f, 0x3800, 0x7fff_8000_0000_0000_0000),
    (0x1b7f, 0xfff8_0000_1234_5678, 0x1b7f, 0x3800, 0xffff_c000_0091_a2b3_c000),
    (0x1b7f, 0x7ff0_0000_0000_0001, 0x1b7f, 0x3801, 0x7fff_c000_0000_0000_0800),
    (0x0f7f, 0x0000_0000_0000_0000, 0x0f7f, 0x3800, 0x0000_0000_0000_0000_0000),
    (0x0f7f, 0x8000_0000_0000_0000, 0x0f7f, 0x3800, 0x8000_0000_0000_0000_0000),
    (0x0f7f, 0x4004_0000_0000_0000, 0x0f7f, 0x3820, 0x4000_8000_0000_0000_0000),
    (0x0f7f, 0xc004_0000_0000_0000, 0x0f7f, 0x3820, 0xc000_8000_0000_0000_0000),
    (0x0f7f, 0x400c_0000_0000_0000, 0x0f7f, 0x3820, 0x4000_c000_0000_0000_0000),
    (0x0f7f, 0xbfd0_0000_0000_0000, 0x0f7f, 0x3820, 0x8000_0000_0000_0000_0000),
    (0x0f7f, 0x0000_0000_0000_0001, 0x0f7f, 0x3822, 0x0000_0000_0000_0000_0000),
    (0x0f7f, 0x4330_0000_0000_0001, 0x0f7f, 0x3800, 0x4033_8000_0000_0000_0800),
    (0x0f7f, 0x7ff0_0000_0000_0000, 0x0f7f, 0x3800, 0x7fff_8000_0000_0000_0000),
    (0x0f7f, 0xfff8_0000_1234_5678, 0x0f7f, 0x3800, 0xffff_c000_0091_a2b3_c000),
    (0x0f7f, 0x7ff0_0000_0000_0001, 0x0f7f, 0x3801, 0x7fff_c000_0000_0000_0800),
];

#[test]
fn control_word_matches_captured_results() {
    for (index, (start, [seed_ecx, desired, mut mask], expected)) in
        CONTROL_WORD_VECTORS.into_iter().enumerate()
    {
        let (eax, post_cw, sw) = set_control_word(start, seed_ecx, desired, &mut mask);
        assert_eq!((eax, mask, post_cw, sw), expected, "vector {}", index + 1);
    }
}

#[test]
fn frnd_matches_captured_results() {
    for (start, bits, post_cw, sw, st0) in FRND_VECTORS {
        let expected: Real = st0.to_le_bytes()[..10].try_into().unwrap();
        assert_eq!(
            frnd(start, f64::from_bits(bits)),
            (expected, post_cw, sw),
            "CW {start:#06x}, binary64 {bits:#018x}",
        );
    }
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn control_word_matches_original_on_captured_vectors() {
    let inputs = CONTROL_WORD_VECTORS.map(|(start, words, _)| {
        let mut bytes = vec![0xa5; 18];
        bytes[..2].copy_from_slice(&start.to_le_bytes());
        for (field, word) in bytes[6..].chunks_exact_mut(4).zip(words) {
            field.copy_from_slice(&word.to_le_bytes());
        }
        bytes
    });
    compare_abi("Control.dll", 0x34e94, 0, "controlword", &inputs, |bytes| {
        let start = u16::from_le_bytes(bytes[..2].try_into().unwrap());
        let word = |offset| u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
        let (seed_ecx, desired, mut mask) = (word(6), word(10), word(14));
        let (eax, post_cw, sw) = set_control_word(start, seed_ecx, desired, &mut mask);
        bytes[2..4].copy_from_slice(&sw.to_le_bytes());
        bytes[4..6].copy_from_slice(&post_cw.to_le_bytes());
        bytes[14..18].copy_from_slice(&mask.to_le_bytes());
        eax
    });
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn frnd_matches_original_on_captured_vectors() {
    let inputs = FRND_VECTORS.map(|(start, bits, _, _, _)| {
        let mut bytes = vec![0xa5; 24];
        bytes[..2].copy_from_slice(&start.to_le_bytes());
        bytes[6..14].copy_from_slice(&bits.to_le_bytes());
        bytes
    });
    compare_abi("Control.dll", 0x34d21, 0, "frnd", &inputs, |bytes| {
        let start = u16::from_le_bytes(bytes[..2].try_into().unwrap());
        let value = f64::from_le_bytes(bytes[6..14].try_into().unwrap());
        let (st0, post_cw, sw) = frnd(start, value);
        bytes[2..4].copy_from_slice(&sw.to_le_bytes());
        bytes[4..6].copy_from_slice(&post_cw.to_le_bytes());
        bytes[14..24].copy_from_slice(&st0);
        0
    });
}
