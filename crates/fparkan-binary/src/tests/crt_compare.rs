use std::path::{Path, PathBuf};

use crate::{oracle, Cursor};

type Compare = fn(&[u8], &[u8], u32) -> i32;
type Copy = (&'static str, u32);
type Vector = (u32, u32, u32, &'static [u8], &'static [u8], i32);

const HEADER_SIZE: usize = 16;
const BUFFER_SIZE: usize = 32;
const PACKET_SIZE: usize = HEADER_SIZE + 2 * BUFFER_SIZE;
const GUARD: u32 = 0xaabb_ccdd;

// The reference copy whose body crate::crt reproduces is the services.dll entry.
const MEMCMP: &[Copy] = &[("iron3d.dll", 0xb5af0), ("services.dll", 0x30a30)];

const STRCMP: &[Copy] = &[
    ("ai.dll", 0x22150),
    ("ArealMap.dll", 0x2fa60),
    ("Behavior.dll", 0x4e4a0),
    ("iron3d.dll", 0xb8d60),
    ("MisLoad.dll", 0xafa0),
    ("services.dll", 0x14100),
    ("Terrain.dll", 0x5a980),
    ("Wizard.dll", 0x54f0),
    ("World3D.dll", 0x1d8e0),
];

const STRNCMP: &[Copy] = &[
    ("ai.dll", 0x2fda0),
    ("AniMesh.dll", 0x1dbb0),
    ("ArealMap.dll", 0x357d0),
    ("Behavior.dll", 0x54620),
    ("Control.dll", 0x38ea0),
    ("Effect.dll", 0x1b510),
    ("iron3d.dll", 0xbd0b0),
    ("Net.dll", 0xc5e0),
    ("Ngi32.dll", 0x2eb80),
    ("services.dll", 0x17330),
    ("Terrain.dll", 0x5ffe0),
    ("Wizard.dll", 0x9980),
    ("World3D.dll", 0x1e450),
];

fn crt_strcmp(left: &[u8], right: &[u8], _: u32) -> i32 {
    crate::crt::strcmp(left, right)
}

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

fn check_vectors(compare: Compare, vectors: &[Vector]) {
    for (index, vector) in vectors.iter().enumerate() {
        let actual = compare_packet(&packet(vector), compare);
        assert_eq!(actual, vector.5, "vector {index}: {vector:?}");
    }
}

fn check_originals(abi: &str, copies: &[Copy], compare: Compare, vectors: &[Vector]) {
    let inputs: Vec<_> = vectors
        .iter()
        .map(|vector| packet(vector).to_vec())
        .collect();
    for &(module, entry) in copies {
        oracle::compare_abi(module, entry, 0, abi, &inputs, |packet| {
            compare_packet(packet, compare) as u32
        });
    }
}

fn gog_root() -> PathBuf {
    std::env::var_os("FPARKAN_GOG_ROOT")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into())
        .into()
}

fn u16_at(bytes: &[u8], offset: usize) -> usize {
    u16::from_le_bytes(bytes[offset..offset + 2].try_into().unwrap()) as usize
}

fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

/// File offset of `rva` through the section table of a PE32 image.
fn file_offset(image: &[u8], rva: u32) -> usize {
    let pe = u32_at(image, 0x3c) as usize;
    assert_eq!(&image[pe..pe + 4], b"PE\0\0");
    let sections = u16_at(image, pe + 6);
    let table = pe + 24 + u16_at(image, pe + 20);
    for index in 0..sections {
        let header = table + index * 40;
        let virtual_size = u32_at(image, header + 8);
        let virtual_address = u32_at(image, header + 12);
        let raw_size = u32_at(image, header + 16);
        let raw_pointer = u32_at(image, header + 20);
        if rva >= virtual_address && rva - virtual_address < virtual_size.max(raw_size) {
            return (raw_pointer + rva - virtual_address) as usize;
        }
    }
    panic!("RVA {rva:#x} outside every section");
}

/// RVAs of the HIGHLOW fixups listed in the base relocation directory.
fn relocations(image: &[u8]) -> Vec<u32> {
    let pe = u32_at(image, 0x3c) as usize;
    let directory = pe + 24 + 96 + 5 * 8;
    let (rva, size) = (u32_at(image, directory), u32_at(image, directory + 4));
    let mut fixups = Vec::new();
    if rva == 0 {
        return fixups;
    }
    let start = file_offset(image, rva);
    let mut block = start;
    while block < start + size as usize {
        let page = u32_at(image, block);
        let block_size = u32_at(image, block + 4) as usize;
        if block_size == 0 {
            break;
        }
        for entry in (block + 8..block + block_size).step_by(2) {
            let entry = u16_at(image, entry) as u32;
            if entry >> 12 == 3 {
                fixups.push(page + (entry & 0xfff));
            }
        }
        block += block_size;
    }
    fixups
}

/// The size column of the module ledger for `rva`.
fn ledger_size(module: &str, rva: u32) -> usize {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/reference/ledger")
        .join(format!("{module}.tsv"));
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let mut lines = text.lines();
    let header: Vec<_> = lines.next().unwrap().split('\t').collect();
    let column = |name| header.iter().position(|&field| field == name).unwrap();
    let (rva_column, size_column) = (column("rva"), column("size"));
    let key = format!("{rva:#010x}");
    lines
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .find(|fields| fields[rva_column] == key)
        .unwrap_or_else(|| panic!("{module} ledger has no row {key}"))[size_column]
        .parse()
        .unwrap()
}

/// Body bytes of one copy with every relocated 32-bit field zeroed.
fn masked_body(module: &str, rva: u32, size: usize) -> Vec<u8> {
    let path = gog_root().join(module);
    let image = std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let offset = file_offset(&image, rva);
    let mut body = image[offset..offset + size].to_vec();
    for fixup in relocations(&image) {
        for byte in fixup..fixup + 4 {
            if byte >= rva && ((byte - rva) as usize) < size {
                body[(byte - rva) as usize] = 0;
            }
        }
    }
    body
}

// Every copy must be the same machine code as the services.dll copy that crate::crt
// reproduces. Fields named by the base relocation table would hold image-specific absolute
// addresses, so they are zeroed in both bodies before the comparison; in the GOG build no
// fixup falls inside these three routines, so the whole body is compared as is.
fn check_copies(routine: &str, copies: &[Copy], size: usize) {
    let &(_, reference_rva) = copies
        .iter()
        .find(|&&(module, _)| module == "services.dll")
        .unwrap();
    assert_eq!(ledger_size("services.dll", reference_rva), size);
    let reference = masked_body("services.dll", reference_rva, size);
    for &(module, rva) in copies {
        assert_eq!(
            ledger_size(module, rva),
            size,
            "{routine}: {module} RVA {rva:#010x} ledger size"
        );
        let body = masked_body(module, rva, size);
        assert!(
            body == reference,
            "{routine}: {module} RVA {rva:#010x} differs from services.dll RVA {reference_rva:#010x}"
        );
        println!("{routine}: {module} RVA {rva:#010x}: {size} bytes identical");
    }
}

#[test]
fn memcmp_matches_recorded_vectors() {
    check_vectors(crate::crt::memcmp, MEMCMP_VECTORS);
}

#[test]
fn strcmp_matches_recorded_vectors() {
    check_vectors(crt_strcmp, STRCMP_VECTORS);
}

#[test]
fn strncmp_matches_recorded_vectors() {
    check_vectors(crate::crt::strncmp, STRNCMP_VECTORS);
}

#[test]
#[ignore = "requires original GOG DLLs and the Windows x86 oracle"]
fn memcmp_matches_originals() {
    check_originals("crtmemcmp", MEMCMP, crate::crt::memcmp, MEMCMP_VECTORS);
}

#[test]
#[ignore = "requires original GOG DLLs and the Windows x86 oracle"]
fn strcmp_matches_originals() {
    check_originals("crtstrcmp", STRCMP, crt_strcmp, STRCMP_VECTORS);
}

#[test]
#[ignore = "requires original GOG DLLs and the Windows x86 oracle"]
fn strncmp_matches_originals() {
    check_originals("crtstrncmp", STRNCMP, crate::crt::strncmp, STRNCMP_VECTORS);
}

#[test]
#[ignore = "requires original GOG DLLs"]
fn crt_copies_are_byte_identical() {
    check_copies("memcmp", MEMCMP, 172);
    check_copies("strcmp", STRCMP, 129);
    check_copies("strncmp", STRNCMP, 56);
}

#[test]
#[ignore = "requires original GOG DLLs"]
fn control87_copies_match_gog() {
    let copies = [
        ("AniMesh.dll", 0x1cc31, 0x1cc7c, 0x1cd0e),
        ("ArealMap.dll", 0x33d7c, 0x33dc7, 0x33e59),
        ("Behavior.dll", 0x51f33, 0x51f7e, 0x52010),
        ("Control.dll", 0x35cb8, 0x35d03, 0x35d95),
        ("Effect.dll", 0x1909c, 0x190e7, 0x19179),
        ("iron3d.dll", 0xbe66c, 0xbe6b7, 0xbe749),
        ("MisLoad.dll", 0xb10a, 0xb155, 0xb1e7),
        ("Ngi32.dll", 0x2dab7, 0x2db02, 0x2db94),
        ("services.dll", 0x161a5, 0x161f0, 0x16282),
        ("Terrain.dll", 0x5f230, 0x5f27b, 0x5f30d),
        ("Wizard.dll", 0x87c6, 0x8811, 0x88a3),
        ("World3D.dll", 0x1781f, 0x1786a, 0x178fc),
    ];
    check_copies("_control87", &copies.map(|v| (v.0, v.1)), 53);
    check_copies("_abstract_cw", &copies.map(|v| (v.0, v.2)), 146);
    check_copies("_hw_cw", &copies.map(|v| (v.0, v.3)), 137);
}

#[test]
#[ignore = "requires original GOG DLLs"]
fn fgets_copies_match_gog() {
    // У fgets отличается только операнд CALL _filbuf. Сначала сверяем его
    // цель, затем приводим адреса обеих процедур к общей базе.
    let pair = |module, rva: u32, filbuf: u32| {
        assert_eq!(ledger_size(module, rva), 87);
        assert_eq!(ledger_size(module, filbuf), 217);
        let mut read = masked_body(module, rva, 87);
        assert_eq!(read[0x2d], 0xe8);
        let rel = u32::from_le_bytes(read[0x2e..0x32].try_into().unwrap());
        assert_eq!((rva + 0x32).wrapping_add(rel), filbuf);
        read[0x2e..0x32].fill(0);
        let mut fill = masked_body(module, filbuf, 217);
        for at in [0x33, 0x49] {
            assert_eq!(fill[at - 1], 0xe8);
            fill[at..at + 4].fill(0);
        }
        (read, fill)
    };
    let reference = pair("World3D.dll", 0x17a24, 0x1a053);
    for (module, rva, filbuf) in [
        ("Behavior.dll", 0x4d847, 0x4fdd4),
        ("iron3d.dll", 0xb507b, 0xb90a2),
        ("Net.dll", 0x808d, 0xa7fc),
        ("Terrain.dll", 0x58a9a, 0x5dd6d),
    ] {
        assert_eq!(pair(module, rva, filbuf), reference, "{module}");
    }
}

#[test]
#[ignore = "requires original GOG DLLs"]
fn ci_acos_copies_match_gog() {
    let body = |module, rva| {
        let mut bytes = masked_body(module, rva, 0xcb);
        for offset in [0x07, 0x19, 0x2d, 0x51, 0x61, 0x8b, 0xb5, 0xc5] {
            match offset {
                0x51 | 0xb5 => assert_eq!(&bytes[offset - 2..offset], &[0x0f, 0x85]),
                0x61 => assert_eq!(bytes[offset - 1], 0xe9),
                _ => assert_eq!(bytes[offset - 1], 0xe8),
            }
            bytes[offset..offset + 4].fill(0);
        }
        bytes
    };
    let reference = body("iron3d.dll", 0xb4fb0);
    for (module, rva) in [
        ("ai.dll", 0x215f0),
        ("ArealMap.dll", 0x2e4d0),
        ("Behavior.dll", 0x4cfd0),
        ("Control.dll", 0x33680),
        ("iron3d.dll", 0xb4fb0),
        ("Ngi32.dll", 0x2aa40),
        ("Terrain.dll", 0x59190),
        ("Wizard.dll", 0x4650),
    ] {
        assert_eq!(body(module, rva), reference, "{module} RVA {rva:#x}");
    }
}

#[test]
fn vector_constructor_matches_recorded_vectors() {
    // s7l1-arrayprobe.txt: all five native copies returned these same words.
    let vectors: &[(u32, u32, u32, &[u32], u32)] = &[
        (0x300000f8, 12, 0, &[], 0xffffffff),
        (0x300000f8, 12, 0x80000001, &[], 0x80000000),
        (0x300000f8, 12, 0xffffffff, &[], 0xfffffffe),
        (0x300000f8, 12, 1, &[0x300000f8], 0x22345680),
        (
            0x300000f8,
            12,
            6,
            &[
                0x300000f8, 0x30000104, 0x30000110, 0x3000011c, 0x30000128, 0x30000134,
            ],
            0x2234574c,
        ),
        (0x300000f8, 0, 6, &[0x300000f8; 6], 0x22345680),
        (
            0xfffffff8,
            12,
            6,
            &[0xfffffff8, 4, 0x10, 0x1c, 0x28, 0x34],
            0x1234564c,
        ),
        (
            0xfffffff8,
            0xfffffffc,
            6,
            &[
                0xfffffff8, 0xfffffff4, 0xfffffff0, 0xffffffec, 0xffffffe8, 0xffffffe4,
            ],
            0xedcba99c,
        ),
    ];
    for &(address, stride, count, expected, eax) in vectors {
        let mut calls = Vec::new();
        let actual = crate::crt::vector_constructor_iterator(address, stride, count, |this| {
            calls.push(this);
            this ^ 0x12345678
        });
        assert_eq!(actual, eax, "{address:08x} {stride:08x} {count:08x}");
        assert_eq!(calls, expected, "{address:08x} {stride:08x} {count:08x}");
    }
}

#[test]
#[should_panic(expected = "first constructor observed")]
fn vector_constructor_accepts_wrapped_signed_count() {
    // s7l1-arrayprobe.txt X: stop at the first call just as the native probe did.
    crate::crt::vector_constructor_iterator(0x10203040, 12, 0x80000000, |this| {
        assert_eq!(this, 0x10203040);
        panic!("first constructor observed");
    });
}

#[test]
#[ignore = "requires original GOG DLLs"]
fn vector_constructor_copies_are_byte_identical() {
    let copies = [
        ("ai.dll", 0x2b70),
        ("AniMesh.dll", 0x28b0),
        ("Control.dll", 0x1c60),
        ("Effect.dll", 0x2040),
        ("Terrain.dll", 0x1330),
    ];
    let body = |module, rva| {
        let size = ledger_size(module, rva);
        assert_eq!(size, 42, "{module} RVA {rva:#x}");
        let path = gog_root().join(module);
        let image =
            std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let offset = file_offset(&image, rva);
        image[offset..offset + size].to_vec()
    };
    let reference = body(copies[0].0, copies[0].1);
    for (module, rva) in copies {
        assert_eq!(body(module, rva), reference, "{module} RVA {rva:#x}");
        println!("vector constructor: {module} RVA {rva:#010x}: 42 bytes identical");
    }
}
