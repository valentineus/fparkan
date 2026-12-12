use crate::{oracle, Cursor};

type Compare = fn(&[u8], &[u8], u32) -> i32;
type Original = (&'static str, u32, Compare);
type Vector = (u32, u32, u32, &'static [u8], &'static [u8], i32);

const HEADER_SIZE: usize = 16;
const BUFFER_SIZE: usize = 32;
const PACKET_SIZE: usize = HEADER_SIZE + 2 * BUFFER_SIZE;
const GUARD: u32 = 0xaabb_ccdd;

const MEMCMP: &[Original] = &[
    ("iron3d.dll", 0xb5af0, crate::iron3d::memcmp),
    ("services.dll", 0x30a30, crate::services::memcmp),
];

const STRCMP: &[Original] = &[
    ("ai.dll", 0x22150, |left, right, _| {
        crate::ai::strcmp(left, right)
    }),
    ("ArealMap.dll", 0x2fa60, |left, right, _| {
        crate::arealmap::strcmp(left, right)
    }),
    ("Behavior.dll", 0x4e4a0, |left, right, _| {
        crate::behavior::strcmp(left, right)
    }),
    ("iron3d.dll", 0xb8d60, |left, right, _| {
        crate::iron3d::strcmp(left, right)
    }),
    ("MisLoad.dll", 0xafa0, |left, right, _| {
        crate::misload::strcmp(left, right)
    }),
    ("services.dll", 0x14100, |left, right, _| {
        crate::services::strcmp(left, right)
    }),
    ("Terrain.dll", 0x5a980, |left, right, _| {
        crate::terrain::strcmp(left, right)
    }),
    ("Wizard.dll", 0x54f0, |left, right, _| {
        crate::wizard::strcmp(left, right)
    }),
    ("World3D.dll", 0x1d8e0, |left, right, _| {
        crate::world3d::strcmp(left, right)
    }),
];

const STRNCMP: &[Original] = &[
    ("ai.dll", 0x2fda0, crate::ai::strncmp),
    ("AniMesh.dll", 0x1dbb0, crate::animesh::strncmp),
    ("ArealMap.dll", 0x357d0, crate::arealmap::strncmp),
    ("Behavior.dll", 0x54620, crate::behavior::strncmp),
    ("Control.dll", 0x38ea0, crate::control::strncmp),
    ("Effect.dll", 0x1b510, crate::effect::strncmp),
    ("iron3d.dll", 0xbd0b0, crate::iron3d::strncmp),
    ("Net.dll", 0xc5e0, crate::net::strncmp),
    ("Ngi32.dll", 0x2eb80, crate::ngi32::strncmp),
    ("services.dll", 0x17330, crate::services::strncmp),
    ("Terrain.dll", 0x5ffe0, crate::terrain::strncmp),
    ("Wizard.dll", 0x9980, crate::wizard::strncmp),
    ("World3D.dll", 0x1e450, crate::world3d::strncmp),
];

// Left and right offsets modulo four, count, payloads, and the original EAX as i32.
const MEMCMP_VECTORS: &[Vector] = &[
    (0, 0, 0, b"A", b"B", 0),
    (0, 3, 1, b"A", b"A", 0),
    (1, 0, 1, b"\xff", b"\x7f", 1),
    (2, 0, 2, b"aB", b"zA", -1),
    (0, 1, 2, b"a\xff", b"a\x80", 1),
    (1, 2, 5, b"hello", b"hello", 0),
    (1, 3, 5, b"a\0abc", b"a\0abd", -1),
    (3, 2, 6, b"ab\0XYZ", b"ab\0aBC", -1),
    (3, 1, 4, b"abcd", b"abcd", 0),
    (0, 0, 4, b"test", b"test", 0),
    (0, 0, 8, b"abcdefgh", b"abcdefgh", 0),
    (0, 0, 8, b"\0\xff", b"\xfe\0", -1),
    (0, 0, 8, b"a\x80\0", b"a\x7f\xff", 1),
    (0, 0, 8, b"ab\0\xff", b"ab\xfe\0", -1),
    (0, 0, 8, b"abc\x80\0", b"abc\x7f\xff", 1),
    (0, 0, 8, b"abcd\0\xff", b"abcd\xfe\0", -1),
    (0, 0, 8, b"abcde\x80\0", b"abcde\x7f\xff", 1),
    (0, 0, 8, b"abcdef\0\xff", b"abcdef\xfe\0", -1),
    (0, 0, 8, b"abcdefg\x80\0", b"abcdefg\x7f\xff", 1),
    (0, 0, 1, b"ab", b"ac", 0),
    (0, 0, 1, b"\x80\0", b"\x7f\xff", 1),
    (0, 0, 2, b"aab", b"aac", 0),
    (0, 0, 2, b"a\x80\0", b"a\x7f\xff", 1),
    (0, 0, 3, b"abab", b"abac", 0),
    (0, 0, 3, b"ab\x80\0", b"ab\x7f\xff", 1),
    (0, 0, 5, b"abcdab", b"abcdac", 0),
    (0, 0, 5, b"abcd\x80\0", b"abcd\x7f\xff", 1),
    (0, 0, 6, b"abcdeab", b"abcdeac", 0),
    (0, 0, 6, b"abcde\x80\0", b"abcde\x7f\xff", 1),
    (0, 0, 7, b"abcdefab", b"abcdefac", 0),
    (0, 0, 7, b"abcdef\x80\0", b"abcdef\x7f\xff", 1),
];

const STRCMP_VECTORS: &[Vector] = &[
    (0, 1, 0, b"\0A", b"\0B", 0),
    (0, 0, 0, b"\xff", b"\x01", 1),
    (0, 2, 0, b"A\0A", b"A\0B", 0),
    (0, 1, 0, b"A\x7f", b"A\x80", -1),
    (0, 3, 0, b"AB\0A", b"AB\0B", 0),
    (0, 2, 0, b"AB\xff", b"AB\x01", 1),
    (0, 0, 0, b"ABC\0A", b"ABC\0B", 0),
    (0, 3, 0, b"ABC\x7f", b"ABC\x80", -1),
    (0, 1, 0, b"ABCD\0A", b"ABCD\0B", 0),
    (0, 0, 0, b"ABCD\xff", b"ABCD\x01", 1),
    (0, 2, 0, b"ABCDE\0A", b"ABCDE\0B", 0),
    (0, 1, 0, b"ABCDE\x7f", b"ABCDE\x80", -1),
    (0, 3, 0, b"ABCDEF\0A", b"ABCDEF\0B", 0),
    (0, 2, 0, b"ABCDEF\xff", b"ABCDEF\x01", 1),
    (0, 0, 0, b"ABCDEFG\0A", b"ABCDEFG\0B", 0),
    (0, 3, 0, b"ABCDEFG\x7f", b"ABCDEFG\x80", -1),
    (1, 1, 0, b"\0A", b"\0B", 0),
    (1, 1, 0, b"\xff", b"\x01", 1),
    (1, 2, 0, b"A\0A", b"A\0B", 0),
    (1, 2, 0, b"A\x7f", b"A\x80", -1),
    (1, 3, 0, b"AB\0A", b"AB\0B", 0),
    (1, 3, 0, b"AB\xff", b"AB\x01", 1),
    (1, 0, 0, b"ABC\0A", b"ABC\0B", 0),
    (1, 0, 0, b"ABC\x7f", b"ABC\x80", -1),
    (2, 1, 0, b"\0A", b"\0B", 0),
    (2, 2, 0, b"\xff", b"\x01", 1),
    (2, 2, 0, b"A\0A", b"A\0B", 0),
    (2, 3, 0, b"A\x7f", b"A\x80", -1),
    (2, 3, 0, b"AB\0A", b"AB\0B", 0),
    (2, 0, 0, b"AB\xff", b"AB\x01", 1),
    (3, 1, 0, b"\0A", b"\0B", 0),
    (3, 3, 0, b"\xff", b"\x01", 1),
    (3, 2, 0, b"A\0A", b"A\0B", 0),
    (3, 0, 0, b"A\x7f", b"A\x80", -1),
    (1, 1, 0, b"abcdef", b"abc", 1),
    (3, 0, 0, b"abc", b"abcd", -1),
    (2, 1, 0, b"123456789", b"123456789", 0),
];

const STRNCMP_VECTORS: &[Vector] = &[
    (0, 0, 0, b"a", b"b", 0),
    (0, 0, 1, b"a", b"b", -1),
    (3, 1, 1, b"ab", b"ac", 0),
    (2, 0, 3, b"a\0b", b"a\0c", 0),
    (0, 1, 4, b"", b"", 0),
    (1, 1, 3, b"ab\xff", b"ab\x01", 1),
    (0, 0, 3, b"ab\x7f", b"ab\x80", -1),
    (0, 3, 5, b"abc", b"abcd", -1),
    (1, 2, 28, b"abcdefgh", b"abcdef", 1),
    (1, 2, 3, b"ab", b"ab", 0),
    (
        3,
        3,
        28,
        b"1234567890123456789012345678",
        b"1234567890123456789012345678",
        0,
    ),
];

fn packet(&(left_offset, right_offset, count, left, right, _): &Vector) -> [u8; PACKET_SIZE] {
    let mut packet = [0xa5; PACKET_SIZE];
    for (field, value) in
        packet[..HEADER_SIZE]
            .chunks_exact_mut(4)
            .zip([left_offset, right_offset, count, GUARD])
    {
        field.copy_from_slice(&value.to_le_bytes());
    }
    for (buffer, (offset, bytes)) in packet[HEADER_SIZE..]
        .chunks_exact_mut(BUFFER_SIZE)
        .zip([(left_offset, left), (right_offset, right)])
    {
        let offset = offset as usize;
        let end = offset + bytes.len();
        buffer[offset..end].copy_from_slice(bytes);
        buffer[end] = 0;
        buffer[BUFFER_SIZE - 1] = 0;
    }
    packet
}

fn compare_packet(packet: &[u8], compare: Compare) -> i32 {
    #[repr(align(4))]
    struct AlignedPacket([u8; PACKET_SIZE]);

    let aligned = AlignedPacket(packet.try_into().expect("80-byte CRT packet"));
    let mut cursor = Cursor::new(&aligned.0);
    let left_offset = cursor.read_u32_le().unwrap() as usize;
    let right_offset = cursor.read_u32_le().unwrap() as usize;
    let count = cursor.read_u32_le().unwrap();
    assert_eq!(cursor.read_u32_le().unwrap(), GUARD);
    let left = cursor.read_exact(BUFFER_SIZE).unwrap();
    let right = cursor.read_exact(BUFFER_SIZE).unwrap();
    compare(&left[left_offset..], &right[right_offset..], count)
}

fn check_vectors(originals: &[Original], vectors: &[Vector]) {
    for &(module, entry, compare) in originals {
        for (index, vector) in vectors.iter().enumerate() {
            let actual = compare_packet(&packet(vector), compare);
            assert_eq!(
                actual, vector.5,
                "{module} RVA {entry:#010x}, vector {index}: {vector:?}"
            );
        }
    }
}

fn check_originals(abi: &str, originals: &[Original], vectors: &[Vector]) {
    let inputs: Vec<_> = vectors
        .iter()
        .map(|vector| packet(vector).to_vec())
        .collect();
    for &(module, entry, compare) in originals {
        oracle::compare_abi(module, entry, 0, abi, &inputs, |packet| {
            compare_packet(packet, compare) as u32
        });
    }
}

#[test]
fn memcmp_matches_recorded_vectors() {
    check_vectors(MEMCMP, MEMCMP_VECTORS);
}

#[test]
fn strcmp_matches_recorded_vectors() {
    check_vectors(STRCMP, STRCMP_VECTORS);
}

#[test]
fn strncmp_matches_recorded_vectors() {
    check_vectors(STRNCMP, STRNCMP_VECTORS);
}

#[test]
#[ignore = "requires original GOG DLLs and the Windows x86 oracle"]
fn memcmp_matches_originals() {
    check_originals("crtmemcmp", MEMCMP, MEMCMP_VECTORS);
}

#[test]
#[ignore = "requires original GOG DLLs and the Windows x86 oracle"]
fn strcmp_matches_originals() {
    check_originals("crtstrcmp", STRCMP, STRCMP_VECTORS);
}

#[test]
#[ignore = "requires original GOG DLLs and the Windows x86 oracle"]
fn strncmp_matches_originals() {
    check_originals("crtstrncmp", STRNCMP, STRNCMP_VECTORS);
}
