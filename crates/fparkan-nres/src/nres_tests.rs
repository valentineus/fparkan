use super::{decode, oracle, push_u32, touch_pages, EntryId, NresDocument, ReadProfile};
use std::path::PathBuf;

mod compatible_corpus;

const MISSING: u32 = u32::MAX;
const PACKET_HEADER_LEN: usize = 52;

#[test]
fn recorded_nres_vectors() {
    nres_vectors(false);
}

#[test]
#[ignore = "requires the original GOG Ngi32.dll and the native oracle"]
fn gog_nres_vectors() {
    nres_vectors(true);
}

#[test]
#[ignore = "requires ui/font.lib, Ngi32.dll, and the native oracle"]
fn gog_font_page_reads() {
    let root = PathBuf::from(std::env::var_os("FPARKAN_GOG_ROOT").expect("FPARKAN_GOG_ROOT"));
    let bytes = std::fs::read(root.join("ui/font.lib")).expect("ui/font.lib");
    let offsets = [
        0x10, 0x11448, 0x22880, 0x33cb8, 0x390f0, 0x3e528, 0x4f960, 0x54d98, 0x5a1d0,
    ];
    check(
        true,
        0x11f80,
        (0..9).map(|id| packet(&bytes, [id, 1, 0], None)).collect(),
        &offsets,
        |input| {
            let fonts = document(input);
            assert_eq!(fonts.entry_count(), offsets.len());
            let id = EntryId(word(input, 0));
            let data = fonts.payload_with_touch(id, word(input, 4)).unwrap();
            assert_eq!(&data[..4], b"Tfnt");
            (data.as_ptr() as usize - fonts.bytes.as_ptr() as usize) as u32
        },
    );
    check(
        true,
        0x197d0,
        [21556, 70708]
            .map(|size| packet(&bytes, [size, 0, 0], None))
            .into(),
        &[0x10000, 0x12000],
        |input| {
            let start = PACKET_HEADER_LEN + 16;
            touch_pages(&input[start..start + word(input, 0) as usize])
        },
    );
}

#[test]
#[ignore = "requires material.lib, Ngi32.dll, and the native oracle"]
fn gog_material_directory() {
    let root = PathBuf::from(std::env::var_os("FPARKAN_GOG_ROOT").expect("FPARKAN_GOG_ROOT"));
    let bytes = std::fs::read(root.join("material.lib")).expect("material.lib");
    check(
        true,
        0xdf80,
        vec![packet(&bytes, [0; 3], None)],
        &[0x241f8],
        |input| {
            let doc = document(input);
            let rows = doc.directory_rows();
            assert_eq!(rows.len(), 905);
            assert_eq!(rows.as_flattened(), &bytes[0x241f8..]);
            for (index, attr1) in [(0, 2), (452, 0), (904, 8)] {
                assert_eq!(word(&rows[index], 4), attr1);
                assert_eq!(word(&rows[index], 8), 6);
            }
            doc.directory_offset()
        },
    );
}

#[test]
#[ignore = "requires animals.rlb, Ngi32.dll, and the native oracle"]
fn gog_animals_model_lookup() {
    let root = PathBuf::from(std::env::var_os("FPARKAN_GOG_ROOT").expect("FPARKAN_GOG_ROOT"));
    let bytes = std::fs::read(root.join("animals.rlb")).expect("animals.rlb");
    let animals = decode(bytes.into(), ReadProfile::Strict).expect("decode animals.rlb");
    let model = animals.find_bytes(b"A_L_01.msh").expect("A_L_01.msh");
    let model_bytes = animals.payload(model).expect("A_L_01.msh payload");
    let model = decode(model_bytes.into(), ReadProfile::Strict).expect("decode A_L_01.msh");
    assert_eq!(model.entry_count(), 14);
    assert_eq!(model.find_bytes(b"A_L_01"), Some(EntryId(6)));

    check(
        true,
        0x11e60,
        vec![packet(model_bytes, [0; 3], Some(b"A_L_01"))],
        &[6],
        lookup,
    );
}

fn nres_vectors(live: bool) {
    let empty = archive(&[], &[]);
    let single = archive(&[(b"x", 1, 2)], &[0]);
    let paged = archive(&[(b"p", 42, 0x11001)], &[0]);
    let multiple = archive(
        &[
            (b"Zulu", 33, 3),
            (b"alpha", 0x8000_0001, 2),
            (b"foo", 33, 4),
            (b"B", 44, 0),
            (b"fOo", 55, 5),
            (b"_", 66, 1),
            (b"~", 77, 1),
        ],
        &[5, 1, 3, 4, 2, 0, 6],
    );

    let mut names = vec![
        packet(&empty, [0; 3], Some(b"a")),
        packet(&single, [0; 3], Some(b"X")),
        packet(&single, [0; 3], Some(b"Z")),
    ];
    let queries: [Option<&[u8]>; 14] = [
        None,
        Some(b""),
        Some(b"_"),
        Some(b"A"),
        Some(b"AlPHA"),
        Some(b"B"),
        Some(b"car"),
        Some(b"Foo"),
        Some(b"FOO\0ignored"),
        Some(b"fool"),
        Some(b"ZULU"),
        Some(b"~"),
        Some(b"\xff"),
        Some(&[b'A'; 35]),
    ];
    names.extend(queries.map(|name| packet(&multiple, [0; 3], name)));
    check(
        live,
        0x11e60,
        names,
        &[
            MISSING, 0, MISSING, MISSING, MISSING, 5, MISSING, 1, 3, MISSING, 4, 4, MISSING, 0, 6,
            MISSING, MISSING,
        ],
        lookup,
    );

    let mut types = vec![packet(&empty, [1, 0, 0], None)];
    types.extend(
        [33, 0x8000_0001, 77, 100, MISSING].map(|arg| packet(&multiple, [arg, 0, 0], None)),
    );
    check(
        live,
        0x11f20,
        types,
        &[MISSING, 0, 1, 6, MISSING, MISSING],
        |bytes| {
            document(bytes)
                .find_type(word(bytes, 0))
                .map_or(MISSING, |id| id.0)
        },
    );

    let mut sizes = vec![packet(&empty, [0; 3], None)];
    sizes.extend(
        [MISSING, 0x8000_0000, 0, 3, 6, 7, 8].map(|arg| packet(&multiple, [arg, 0, 0], None)),
    );
    check(
        live,
        0x11f50,
        sizes,
        &[MISSING, MISSING, MISSING, 3, 0, 1, MISSING, MISSING],
        |bytes| document(bytes).entry_size(EntryId(word(bytes, 0))),
    );

    let metadata = [&empty, &single, &multiple].map(|bytes| packet(bytes, [0; 3], None));
    check(live, 0x19df0, metadata.to_vec(), &[0, 1, 7], |bytes| {
        u32::try_from(document(bytes).entry_count()).unwrap()
    });
    check(
        live,
        0xdf80,
        Vec::from(metadata),
        &[0x10, 0x12, 0x20],
        |bytes| document(bytes).directory_offset(),
    );

    // Mode 3 passes raw +0x0c bits for each table that uses the same getter.
    let values = [0, 1, 0x0964_41f8, 0x8000_0000, u32::MAX];
    let mut fields = Vec::new();
    for table in [0x316f0, 0x318bc, 0x318e4] {
        for value in values {
            let mut input = packet(&empty, [value, table, 0], None);
            input[12] = 3;
            fields.push(input);
        }
    }
    check(live, 0xdf80, fields, &values.repeat(3), |input| {
        let mut doc = document(input);
        doc.header.directory_offset = word(input, 0);
        doc.directory_offset()
    });

    let mut offsets = vec![packet(&empty, [0, 0, 1], None)];
    offsets.extend(
        [
            [MISSING, 0, 1],
            [0x8000_0000, 1, 1],
            [7, 1, 1],
            [0, 0, 0],
            [1, 0, 1],
            [2, 1, 0],
            [3, 1, 1],
            [4, 0x100, 0x80],
            [6, 0, 0x100],
        ]
        .map(|args| packet(&multiple, args, None)),
    );
    offsets.push(packet(&paged, [0, 1, 1], None));
    check(
        live,
        0x11f80,
        offsets.clone(),
        &[0, 0, 0, 0, 0x10, 0x13, 0x15, 0x19, 0x19, 0x1f, 0x10],
        |bytes| {
            document(bytes)
                .payload_offset(EntryId(word(bytes, 0)), word(bytes, 4))
                .unwrap_or(0)
        },
    );
    check(
        live,
        0x11fc0,
        offsets,
        &[0, 0, 0, 0, 0, 0x13, 0, 0x19, 0x19, 0, 0x10],
        |bytes| {
            document(bytes)
                .writable_payload_offset(EntryId(word(bytes, 0)), word(bytes, 4), bytes[8])
                .unwrap_or(0)
        },
    );

    let mut pages = vec![
        packet(&empty, [0; 3], None),
        packet(&single, [2, 0, 0], None),
    ];
    pages.extend([0x10000, 0x10001, 0x11000, 0x11001].map(|arg| packet(&paged, [arg, 0, 0], None)));
    check(
        live,
        0x197d0,
        pages,
        &[0x10000, 0x10000, 0x10000, 0x11000, 0x11000, 0x12000],
        |bytes| {
            let start = PACKET_HEADER_LEN + 16;
            let len = usize::try_from(word(bytes, 0)).unwrap();
            touch_pages(&bytes[start..start + len])
        },
    );
}

fn lookup(bytes: &[u8]) -> u32 {
    let name = (word(bytes, 12) != 0).then_some(&bytes[16..PACKET_HEADER_LEN]);
    document(bytes)
        .find_by_lookup(name)
        .map_or(MISSING, |id| id.0)
}

fn document(bytes: &[u8]) -> NresDocument {
    decode(bytes[PACKET_HEADER_LEN..].into(), ReadProfile::Strict).expect("decode NRes vector")
}

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn check(
    live: bool,
    rva: u32,
    inputs: Vec<Vec<u8>>,
    expected: &[u32],
    rust: impl Fn(&[u8]) -> u32,
) {
    assert_eq!(inputs.len(), expected.len(), "Ngi32.dll RVA {rva:#x}");
    for (index, (input, &result)) in inputs.iter().zip(expected).enumerate() {
        assert_eq!(
            rust(input),
            result,
            "Ngi32.dll RVA {rva:#x}, vector {index}"
        );
    }
    if live {
        oracle::compare_abi("Ngi32.dll", rva, 0x318bc, "nres", &inputs, |bytes| {
            rust(bytes)
        });
    }
}

fn packet(archive: &[u8], [arg, touch, flag]: [u32; 3], name: Option<&[u8]>) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(PACKET_HEADER_LEN + archive.len());
    for value in [arg, touch, flag, u32::from(name.is_some())] {
        push_u32(&mut bytes, value);
    }
    bytes.extend_from_slice(&name_field(name.unwrap_or_default()));
    bytes.extend_from_slice(archive);
    bytes
}

fn archive(entries: &[(&[u8], u32, u32)], order: &[u32]) -> Vec<u8> {
    assert_eq!(entries.len(), order.len());
    let mut bytes = b"NRes".to_vec();
    push_u32(&mut bytes, 0x100);
    push_u32(&mut bytes, u32::try_from(entries.len()).unwrap());
    push_u32(&mut bytes, 0);
    let mut offset = 16;
    let payload_len: u32 = entries.iter().map(|&(_, _, size)| size).sum();
    bytes.resize(usize::try_from(offset + payload_len).unwrap(), 0xa5);
    for (&(name, kind, size), &index) in entries.iter().zip(order) {
        for value in [kind, 0x1234, 0x5678, size, 0xaabb_ccdd] {
            push_u32(&mut bytes, value);
        }
        bytes.extend_from_slice(&name_field(name));
        push_u32(&mut bytes, offset);
        push_u32(&mut bytes, index);
        offset += size;
    }
    let total = u32::try_from(bytes.len()).unwrap();
    bytes[12..16].copy_from_slice(&total.to_le_bytes());
    bytes
}

fn name_field(name: &[u8]) -> [u8; 36] {
    assert!(name.len() < 36);
    let mut field = [0; 36];
    field[..name.len()].copy_from_slice(name);
    field
}

#[test]
fn recorded_directory_comparators() {
    directory_comparators(false);
}

#[test]
#[ignore = "requires the original GOG Ngi32.dll and the 32-bit native oracle"]
fn gog_directory_comparators() {
    directory_comparators(true);
}

fn directory_comparators(live: bool) {
    use super::ngi32::*;

    let mut vectors = vec![directory_row_pair(b"Aa", b"aA")];
    for offset in [0, 4, 8] {
        for (mut rows, left, right) in [
            (
                directory_row_pair(b"Z", b"A"),
                0x7fff_ffffu32,
                0x8000_0000u32,
            ),
            (directory_row_pair(b"A", b"Z"), u32::MAX, 0),
        ] {
            rows[offset..offset + 4].copy_from_slice(&left.to_le_bytes());
            rows[64 + offset..68 + offset].copy_from_slice(&right.to_le_bytes());
            vectors.push(rows);
        }
    }
    vectors.extend([
        directory_row_pair(b"A", b"Z"),
        directory_row_pair(b"Z", b"A"),
        directory_row_pair(b"\x80", b"\xff"),
        directory_row_pair(b"a\0Z", b"A\0A"),
        directory_row_pair(b"a", b"ab"),
    ]);

    // GOG Ngi32.dll SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
    // The name-only comparator overwrites AL and retains the upper bits of EAX.
    let less_eax = 0xffff_ff01;
    type Compare = fn(&[u8; 64], &[u8; 64]) -> u32;
    let comparators: [(&[u32], u32, Compare, [u32; 12]); 10] = [
        (
            &[1],
            0x12690,
            by_attr1,
            [1, 1, 1, 1, 0, 1, 1, 1, 1, 1, 1, 1],
        ),
        (
            &[2],
            0x126d0,
            by_attr2,
            [1, 1, 1, 1, 1, 1, 0, 1, 1, 1, 1, 1],
        ),
        (
            &[3],
            0x126e0,
            by_attr1_attr2,
            [1, 1, 1, 1, 0, 1, 0, 1, 1, 1, 1, 1],
        ),
        (&[4], 0x126a0, by_type, [1, 1, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1]),
        (
            &[5, 6],
            0x12790,
            by_type_attr1,
            [1, 1, 0, 1, 0, 1, 1, 1, 1, 1, 1, 1],
        ),
        (
            &[7],
            0x127b0,
            by_type_attr1_attr2,
            [1, 1, 0, 1, 0, 1, 0, 1, 1, 1, 1, 1],
        ),
        (
            &[8],
            0x126b0,
            by_name,
            [
                1, 0, less_eax, 0, less_eax, 0, less_eax, less_eax, 0, less_eax, 1, less_eax,
            ],
        ),
        (
            &[9],
            0x12700,
            by_type_name,
            [1, 1, 0, 0, 1, 0, 1, 1, 0, 1, 1, 1],
        ),
        (
            &[10],
            0x12730,
            by_attr1_name,
            [1, 0, 1, 1, 0, 0, 1, 1, 0, 1, 1, 1],
        ),
        (
            &[11],
            0x12760,
            by_attr2_name,
            [1, 0, 1, 0, 1, 1, 0, 1, 0, 1, 1, 1],
        ),
    ];
    for (modes, rva, compare, expected) in comparators {
        for &mode in modes {
            let inputs = vectors
                .iter()
                .map(|rows| packet(rows, [mode, 0, 0], None))
                .collect();
            check(live, rva, inputs, &expected, |bytes| {
                let (left, right) = bytes[PACKET_HEADER_LEN..].split_at(64);
                compare(left.try_into().unwrap(), right.try_into().unwrap())
            });
        }
    }
}

fn directory_row_pair(left_name: &[u8], right_name: &[u8]) -> [u8; 128] {
    let mut rows = [0; 128];
    rows[20..56].copy_from_slice(&name_field(left_name));
    rows[84..120].copy_from_slice(&name_field(right_name));
    rows
}
