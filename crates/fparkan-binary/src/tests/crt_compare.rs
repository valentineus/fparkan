use std::path::{Path, PathBuf};

use crate::{oracle, Cursor};

#[path = "crt_compare/decimal.rs"]
mod decimal;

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
    mask_highlow(&mut body, rva, &relocations(&image));
    body
}

fn mask_highlow(body: &mut [u8], rva: u32, fixups: &[u32]) {
    for &fixup in fixups {
        for byte in fixup..fixup + 4 {
            if byte >= rva && ((byte - rva) as usize) < body.len() {
                body[(byte - rva) as usize] = 0;
            }
        }
    }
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

fn check_eh_iterator_vectors(input: &str) -> (usize, Option<usize>) {
    use crate::crt::{
        eh_vector_constructor_iterator, eh_vector_destructor_iterator, unwind_vector_destructor,
    };
    use std::panic::{catch_unwind, panic_any, AssertUnwindSafe};

    #[derive(Debug, PartialEq, Eq)]
    struct IterFault {
        code: u32,
        op: u32,
        address: u32,
    }

    let (mut count, mut reported) = (0, None);
    for row in input.lines().filter(|row| !row.is_empty()) {
        let mut fields = row.split_whitespace();
        let kind = fields.next().unwrap();
        assert!(reported.is_none());
        if kind == "OK" {
            reported = Some(fields.next().unwrap().parse().unwrap());
            assert!(fields.next().is_none());
            continue;
        }
        assert_eq!(kind, "I");
        let mut words = fields.map(|word| u32::from_str_radix(word, 16).unwrap());
        let [kind, base, stride, elements, lost, thrown, calls] =
            std::array::from_fn(|_| words.next().unwrap());
        let expected: Vec<_> = words.collect();
        assert_eq!(expected.len(), calls as usize * 2, "{row}");
        let mut visits = Vec::new();
        let callback = |visits: &mut Vec<u32>, op, address| {
            visits.extend([op, address]);
            if visits.len() == lost as usize * 2 {
                panic_any(IterFault {
                    code: 0xe0730026,
                    op,
                    address,
                });
            }
        };
        let result = catch_unwind(AssertUnwindSafe(|| match kind {
            1 => eh_vector_constructor_iterator(
                base,
                stride,
                elements,
                &mut visits,
                |visits, address| callback(visits, 1, address),
                |visits, address| callback(visits, 2, address),
            ),
            2 => eh_vector_destructor_iterator(
                base,
                stride,
                elements,
                &mut visits,
                |visits, address| callback(visits, 2, address),
            ),
            3 => {
                unwind_vector_destructor(base, stride, elements, &mut visits, |visits, address| {
                    callback(visits, 2, address)
                })
            }
            _ => panic!("unknown iterator kind in {row}"),
        }));
        assert_eq!(u32::from(result.is_err()), thrown, "{row}");
        if let Err(fault) = result {
            let call = (lost - 1) as usize * 2;
            assert_eq!(
                fault.downcast_ref(),
                Some(&IterFault {
                    code: 0xe0730026,
                    op: expected[call],
                    address: expected[call + 1],
                }),
                "{row}"
            );
        }
        assert_eq!(visits, expected, "{row}");
        count += 1;
    }
    (count, reported)
}

#[test]
fn eh_vector_iterators_match_original_vectors() {
    assert_eq!(check_eh_iterator_vectors(EH_ITERATOR_VECTORS), (29, None));
}

#[test]
#[ignore = "requires the native s7m26-iter.log table"]
fn eh_vector_iterators_match_original_full() {
    let path = std::env::var_os("FPARKAN_S7M26_ITER").expect("set FPARKAN_S7M26_ITER");
    assert_eq!(
        check_eh_iterator_vectors(&std::fs::read_to_string(path).unwrap()),
        (217, Some(217))
    );
}

#[test]
#[ignore = "requires original GOG DLLs"]
fn eh_vector_iterator_copies_are_byte_identical() {
    const BASE: u32 = 0x10000000;
    const SIZES: [usize; 3] = [106, 104, 60];
    let copies = [
        (
            "Terrain.dll",
            [0x5848b, 0x57e20, 0x57ea0],
            0x59fc4,
            [0x66960, 0x66918, 0x66928],
        ),
        (
            "ArealMap.dll",
            [0x2e330, 0x2e252, 0x2e2d2],
            0x2fb50,
            [0x39c80, 0x39c60, 0x39c70],
        ),
        (
            "Behavior.dll",
            [0x4cbd2, 0x4c722, 0x4c7a2],
            0x4e590,
            [0x5a0c0, 0x5a0a0, 0x5a0b0],
        ),
        (
            "iron3d.dll",
            [0xb51b1, 0xb461c, 0xb469c],
            0xb8eb4,
            [0xe7208, 0xe71e8, 0xe71f8],
        ),
        (
            "MisLoad.dll",
            [0x7855, 0x7003, 0x7083],
            0x8154,
            [0xe4c8, 0xe4a8, 0xe4b8],
        ),
        (
            "World3D.dll",
            [0x17b46, 0x17230, 0x172b0],
            0x19f14,
            [0x20cb8, 0x20c98, 0x20ca8],
        ),
    ];
    let mut reference = None;
    for (module, routines, handler, scopes) in copies {
        let path = gog_root().join(module);
        let image =
            std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let pe = u32_at(&image, 0x3c) as usize;
        assert_eq!(u16_at(&image, pe + 24), 0x10b, "{module} PE32");
        assert_eq!(u32_at(&image, pe + 24 + 28), BASE, "{module} image base");
        let mut bodies: [Vec<u8>; 5] = Default::default();
        for (i, ((rva, size), scope)) in routines.into_iter().zip(SIZES).zip(scopes).enumerate() {
            assert_eq!(ledger_size(module, rva), size, "{module} RVA {rva:#x}");
            let offset = file_offset(&image, rva);
            let mut body = image[offset..offset + size].to_vec();
            let end = rva + size as u32;
            let table = file_offset(&image, scope);
            let entry = [
                u32_at(&image, table),
                u32_at(&image, table + 4),
                u32_at(&image, table + 8),
            ];
            let expected = if i == 2 {
                [u32::MAX, BASE + end, BASE + rva + 70]
            } else {
                [u32::MAX, 0, BASE + end]
            };
            assert_eq!(entry, expected, "{module} scope table for RVA {rva:#x}");

            assert_eq!(
                (body[5], body[10]),
                (0x68, 0x68),
                "{module} PUSH opcodes at RVA {rva:#x}"
            );
            assert_eq!(
                u32_at(&body, 6),
                BASE + scope,
                "{module} scope at RVA {rva:#x}"
            );
            assert_eq!(
                u32_at(&body, 11),
                BASE + handler,
                "{module} handler at RVA {rva:#x}"
            );
            body[6..10].fill(0);
            body[11..15].fill(0);
            bodies[i] = body;

            if i < 2 {
                let eh = file_offset(&image, end);
                assert_eq!(ledger_size(module, end), 24, "{module} EH at RVA {end:#x}");
                let mut cleanup = image[eh..eh + 24].to_vec();
                assert_eq!(cleanup[18], 0xe8, "{module} EH call opcode at RVA {end:#x}");
                let target = (end + 23).wrapping_add(u32_at(&cleanup, 19));
                assert_eq!(
                    target, routines[2],
                    "{module} EH call target at RVA {end:#x}"
                );
                cleanup[19..23].fill(0);
                bodies[3 + i] = cleanup;
            }
        }
        if let Some(reference) = &reference {
            for (i, (body, same)) in bodies.iter().zip(reference).enumerate() {
                assert_eq!(body, same, "{module} differs from Terrain.dll in block {i}");
            }
        } else {
            reference = Some(bodies);
        }
    }
}

#[test]
#[ignore = "requires original GOG DLLs"]
fn floor_copies_are_byte_identical() {
    const BASE: u32 = 0x10000000;
    // floor, __frnd, special type, set control word and NaN handler.
    let sizes = [207, 18, 90, 35, 83];
    let copies = [
        (
            "Terrain.dll",
            [0x583b3, 0x5ba3c, 0x5ba77, 0x5bbaf, 0x5b387],
            [0x6ead4, 0x64160, 0x71230, 0x73b9c, 0x5b3da],
        ),
        ("ArealMap.dll", [0, 0, 0, 0x36ded, 0], [0; 5]),
        ("Behavior.dll", [0, 0x5620f, 0x560f4, 0x56f81, 0], [0; 5]),
        (
            "Control.dll",
            [0x332bb, 0x34d21, 0x34d5c, 0x34e94, 0x3466c],
            [0x3ee78, 0x3d398, 0x41390, 0x4957c, 0x346bf],
        ),
        (
            "Effect.dll",
            [0x148b2, 0x15df3, 0x15e2e, 0x15f66, 0x1573e],
            [0x20590, 0x1f248, 0x22ab0, 0x26c7c, 0x15791],
        ),
        ("iron3d.dll", [0, 0, 0, 0xc0f26, 0], [0; 5]),
        ("Ngi32.dll", [0, 0, 0, 0x303a1, 0], [0; 5]),
        ("Wizard.dll", [0, 0, 0, 0xb265, 0], [0; 5]),
    ];
    let mut reference: [Vec<u8>; 5] = Default::default();
    let mut compared = 0;
    for (module, routines, [desired, one, matherr, errno, exception]) in copies {
        let path = gog_root().join(module);
        let image =
            std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let pe = u32_at(&image, 0x3c) as usize;
        assert_eq!(u16_at(&image, pe + 24), 0x10b, "{module} PE32");
        assert_eq!(u32_at(&image, pe + 24 + 28), BASE, "{module} image base");
        for (i, (rva, size)) in routines.into_iter().zip(sizes).enumerate() {
            if rva == 0 {
                continue;
            }
            assert_eq!(ledger_size(module, rva), size, "{module} RVA {rva:#x}");
            let offset = file_offset(&image, rva);
            let mut body = image[offset..offset + size].to_vec();
            if i == 0 {
                assert_eq!(
                    u32_at(&body, 15),
                    BASE + desired,
                    "{module} floor control word address"
                );
                assert_eq!(
                    u32_at(&image, file_offset(&image, desired)),
                    0x173f,
                    "{module} floor control word"
                );
                assert_eq!(
                    u32_at(&body, 110),
                    BASE + one,
                    "{module} floor FADD operand"
                );
                let one = file_offset(&image, one);
                assert_eq!(
                    &image[one..one + 8],
                    &0x3ff0000000000000u64.to_le_bytes(),
                    "{module} floor one"
                );
                body[15..19].fill(0);
                body[110..114].fill(0);
                for (call, target) in [
                    (0x583c6, routines[3]),
                    (0x583e4, routines[2]),
                    (0x58404, routines[4]),
                    (0x58410, routines[3]),
                    (0x58439, routines[1]),
                    (0x58450, routines[3]),
                    (0x58476, exception),
                ] {
                    let at = call - 0x583b3;
                    assert_eq!(body[at], 0xe8, "{module} floor call at +{at:#x}");
                    let actual = (rva + at as u32 + 5).wrapping_add(u32_at(&body, at + 1));
                    assert_eq!(actual, target, "{module} floor call at +{at:#x}");
                    body[at + 1..at + 5].fill(0);
                }
            } else if i == 4 {
                assert_eq!(
                    u32_at(&body, 5),
                    BASE + matherr,
                    "{module} matherr flag address"
                );
                assert_eq!(
                    u32_at(&image, file_offset(&image, matherr)),
                    0x2694,
                    "{module} matherr flag"
                );
                assert_eq!(u32_at(&body, 60), BASE + errno, "{module} errno address");
                body[5..9].fill(0);
                body[60..64].fill(0);
            }
            if module == "Terrain.dll" {
                reference[i] = body;
            } else {
                assert_eq!(
                    body, reference[i],
                    "{module} RVA {rva:#x} differs from Terrain.dll"
                );
            }
            compared += 1;
        }
    }
    assert_eq!(compared, 22);
}

// Rows from s7m26-iter.log, captured from GOG Terrain.dll RVAs 0x5848b, 0x57e20 and 0x57ea0.
const EH_ITERATOR_VECTORS: &str = r#"I 1 39001004 0 0 0 0 0
I 1 39001004 0 1 1 1 1 1 39001004
I 1 39001004 0 6 0 0 6 1 39001004 1 39001004 1 39001004 1 39001004 1 39001004 1 39001004
I 1 39001004 0 6 3 1 5 1 39001004 1 39001004 1 39001004 2 39001004 2 39001004
I 1 39001004 0 6 6 1 b 1 39001004 1 39001004 1 39001004 1 39001004 1 39001004 1 39001004 2 39001004 2 39001004 2 39001004 2 39001004 2 39001004
I 1 39001004 0 80000001 0 0 0
I 1 39001004 0 ffffffff 0 0 0
I 1 39001004 c 1 0 0 1 1 39001004
I 1 39001004 c 6 3 1 5 1 39001004 1 39001010 1 3900101c 2 39001010 2 39001004
I 1 39001004 c 6 6 1 b 1 39001004 1 39001010 1 3900101c 1 39001028 1 39001034 1 39001040 2 39001034 2 39001028 2 3900101c 2 39001010 2 39001004
I 1 fffffff8 c 2 2 1 3 1 fffffff8 1 4 2 fffffff8
I 1 fffffff8 c 6 6 1 b 1 fffffff8 1 4 1 10 1 1c 1 28 1 34 2 28 2 1c 2 10 2 4 2 fffffff8
I 1 fffffff8 fffffffc 2 2 1 3 1 fffffff8 1 fffffff4 2 fffffff8
I 1 fffffff8 fffffffc 6 0 0 6 1 fffffff8 1 fffffff4 1 fffffff0 1 ffffffec 1 ffffffe8 1 ffffffe4
I 1 fffffff8 fffffffc 6 3 1 5 1 fffffff8 1 fffffff4 1 fffffff0 2 fffffff4 2 fffffff8
I 1 fffffff8 fffffffc 6 6 1 b 1 fffffff8 1 fffffff4 1 fffffff0 1 ffffffec 1 ffffffe8 1 ffffffe4 2 ffffffe8 2 ffffffec 2 fffffff0 2 fffffff4 2 fffffff8
I 2 39001004 0 0 0 0 0
I 2 39001004 0 2 1 1 2 2 39001004 2 39001004
I 2 39001004 0 80000001 0 0 0
I 2 fffffff8 0 6 6 1 6 2 fffffff8 2 fffffff8 2 fffffff8 2 fffffff8 2 fffffff8 2 fffffff8
I 2 fffffff8 c 2 0 0 2 2 4 2 fffffff8
I 2 fffffff8 c 6 1 1 6 2 34 2 28 2 1c 2 10 2 4 2 fffffff8
I 2 fffffff8 c 6 3 1 6 2 34 2 28 2 1c 2 10 2 4 2 fffffff8
I 2 fffffff8 c 6 6 1 6 2 34 2 28 2 1c 2 10 2 4 2 fffffff8
I 2 fffffff8 fffffffc ffffffff 0 0 0
I 3 39001004 0 0 0 0 0
I 3 39001004 fffffffc ffffffff 0 0 0
I 3 fffffff8 c 6 0 0 6 2 ffffffec 2 ffffffe0 2 ffffffd4 2 ffffffc8 2 ffffffbc 2 ffffffb0
I 1 3a879000 c 80000000 0 0 0
"#;
