use crate::ngi32::{rs_find, rs_get_info, rs_get_pack_method, rs_lib_num};
use crate::{decode, EntryId, ReadProfile};
use std::path::PathBuf;

#[path = "../../../tools/oracle/compare.rs"]
mod oracle;

const FIND: u32 = 0x19bc0;
const INFO: u32 = 0x19d60;
const METHOD: u32 = 0x19db0;
const COUNT: u32 = 0x19df0;
const BASE: usize = 64;
const MISSING: u32 = u32::MAX;
const NAMES: [&[u8]; 7] = [
    b"ZULU",
    b"ALPHA",
    b"FOO",
    b"B",
    b"FOO",
    b"_",
    b"0123456789AB",
];
const ORDER: [u32; 7] = [6, 1, 3, 4, 2, 0, 5];
const FLAGS: [i32; 7] = [0, 0x20, 0x40, 0x60, 0x80, 0xa0, -1];

#[test]
fn recorded_rsli_vectors() {
    synthetic_vectors(false);
}

#[test]
#[ignore = "requires the original GOG Ngi32.dll and the native oracle"]
fn gog_rsli_vectors() {
    synthetic_vectors(true);
}

#[test]
#[ignore = "requires gamefont.rlb, sprites.lib, Ngi32.dll, and the native oracle"]
fn gog_rsli_directories() {
    let root = PathBuf::from(std::env::var_os("FPARKAN_GOG_ROOT").expect("FPARKAN_GOG_ROOT"));
    let mut inputs = Vec::new();
    for archive in ["gamefont.rlb", "sprites.lib"] {
        let bytes =
            std::fs::read(root.join(archive)).unwrap_or_else(|error| panic!("{archive}: {error}"));
        let doc = decode(bytes.into(), ReadProfile::Compatible)
            .unwrap_or_else(|error| panic!("{archive}: {error}"));
        for (index, entry) in doc.entries().iter().enumerate() {
            let mut name = entry.name_raw;
            name.make_ascii_lowercase();
            let packet = packet(&doc.directory, index as i32, &name);
            let actual = rs_find(&packet, BASE as u32, &name).expect("valid RsLi directory");
            assert_eq!(
                doc.find_bytes(&name),
                Some(EntryId(actual)),
                "{archive}: {name:?}"
            );
            inputs.push(packet);
        }
    }
    assert_eq!(inputs.len(), 26);
    for rva in [FIND, INFO, METHOD, COUNT] {
        compare_original(rva, &inputs);
    }
}

fn synthetic_vectors(live: bool) {
    let standard = directory(&NAMES, &ORDER);
    let empty = directory(&[], &[]);
    let single = directory(&[b"A"], &[0]);
    let unsorted = directory(&[b"B", b"A", b"C"], &[0, 1, 2]);
    let reversed = directory(&[b"A", b"B"], &[1, 0]);
    let long = directory(&[b"ABCDEFGHIJKLMNO"], &[0]);
    let skipped = directory(&[b"A", b"BB", b"C"], &[0, 0, 2]);
    let lower = directory(&[b"aa"], &[0]);
    let duplicate = directory(&[b"A", b"A"], &[0, 1]);
    let high = directory(&[b"\xe0A"], &[0]);
    let skipped_short = directory(&[b"A", b"B", b"C"], &[0, 0, 2]);
    let mut bad = standard.clone();
    bad[..4].copy_from_slice(b"BAD!");

    let queries: [(&[u8], u32); 13] = [
        (b"foo", 4),
        (b"fOo\0x", 4),
        (b"Alpha", 1),
        (b"b", 3),
        (b"Zulu", 0),
        (b"_", 5),
        (b"0123456789ab", 6),
        (b"0123456789ablongname", MISSING),
        (b"A", MISSING),
        (b"AB", MISSING),
        (b"FOO1", MISSING),
        (b"", MISSING),
        (b"\xff", MISSING),
    ];
    let mut find = Vec::new();
    for (dir, name, eax) in queries
        .map(|(name, eax)| (&standard, name, eax))
        .into_iter()
        .chain([
            (&empty, &b""[..], MISSING),
            (&single, &b"a"[..], 0),
            (&single, &b"x"[..], MISSING),
            (&unsorted, &b"b"[..], 0),
            (&reversed, &b"a"[..], MISSING),
            (&long, &b"abcdefghijklmnoP"[..], 0),
            (&skipped, &b"bb"[..], 1),
            (&lower, &b"aa"[..], MISSING),
            (&duplicate, &b"A"[..], 0),
            (&high, &b"\xe0a"[..], 0),
            (&skipped_short, &b"B"[..], 1),
        ])
    {
        find.push(check_recorded(FIND, packet(dir, 0, name), eax, 0, &[]));
    }
    find.push(check_recorded(
        FIND,
        packet(&bad, 0, b"foo"),
        0,
        4,
        &5u32.to_le_bytes(),
    ));

    let indexed: [(i32, u32, u32, &[u8]); 8] = [
        (-1, 0x180, 0xffff_fffd, b"\xff\xff\xff\xffLEFT\0"),
        (0, 0, 0x3d, b"\0\0\xad\xdeZULU\0"),
        (1, 0, 0x7e, b"\x01\0\xad\xdeALPHA\0"),
        (2, 0x40, 0xbc, b"\x02\0\xad\xdeFOO\0"),
        (3, 0x40, 0xfa, b"\x03\0\xad\xdeB\0"),
        (4, 0x80, 0x13c, b"\x04\0\xad\xdeFOO\0"),
        (5, 0x80, 0x17a, b"\x05\0\xad\xde_\0"),
        (6, 0x1c0, 0x1c5, b"\x06\0\xad\xde0123456789AB\0"),
    ];
    let mut info = Vec::new();
    let mut method = Vec::new();
    for (index, pack_flags, info_eax, written) in indexed {
        let packet = packet(&standard, index, b"");
        info.push(check_recorded(INFO, packet.clone(), info_eax, 32, written));
        method.push(check_recorded(METHOD, packet, pack_flags, 0, &[]));
    }
    for (dir, index, error) in [
        (&standard, 7, 3u32),
        (&standard, 99, 3),
        (&bad, 0, 5),
        (&empty, 0, 3),
    ] {
        let packet = packet(dir, index, b"");
        let error = error.to_le_bytes();
        info.push(check_recorded(INFO, packet.clone(), 0, 4, &error));
        method.push(check_recorded(METHOD, packet, 0, 4, &error));
    }

    let count = [(&standard, 7), (&empty, 0), (&bad, 7)]
        .map(|(dir, eax)| check_recorded(COUNT, packet(dir, 0, b""), eax, 0, &[]));
    if live {
        for (rva, inputs) in [
            (FIND, find.as_slice()),
            (INFO, &info),
            (METHOD, &method),
            (COUNT, &count),
        ] {
            compare_original(rva, inputs);
        }
    }
}

fn packet(directory: &[u8], index: i32, query: &[u8]) -> Vec<u8> {
    let mut packet = vec![0xa5; BASE + directory.len()];
    packet[..4].copy_from_slice(&index.to_le_bytes());
    packet[4..32].fill(0);
    packet[8..8 + query.len()].copy_from_slice(query);
    packet[56..64].copy_from_slice(b"LEFT\0\0\0\0");
    packet[BASE..].copy_from_slice(directory);
    packet
}

fn directory(names: &[&[u8]], mapping: &[u32]) -> Vec<u8> {
    assert_eq!(names.len(), mapping.len());
    let mut bytes = vec![0xa5; 56 + 64 * names.len()];
    bytes[..4].copy_from_slice(b"RsLi");
    bytes[4..8].copy_from_slice(&(names.len() as u32).to_le_bytes());
    bytes[8..12].copy_from_slice(&0x1a0u32.to_le_bytes());
    bytes[12..16].fill(0);
    bytes[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
    for (index, row) in bytes[56..].chunks_exact_mut(64).enumerate() {
        let name = names[index];
        row[..16].fill(0);
        row[..name.len()].copy_from_slice(name);
        row[16..20].copy_from_slice(&FLAGS[index].to_le_bytes());
        row[20..24].copy_from_slice(&mapping[index].to_le_bytes());
        row[24..28].copy_from_slice(&(0xdead_0000 + index as u32).to_le_bytes());
    }
    bytes
}

fn check_recorded(rva: u32, input: Vec<u8>, eax: u32, offset: usize, written: &[u8]) -> Vec<u8> {
    let mut expected = input.clone();
    expected[offset..offset + written.len()].copy_from_slice(written);
    let mut actual = input.clone();
    assert_eq!(
        run(rva, &mut actual),
        eax,
        "Ngi32.dll RVA {rva:#x}, arguments {:02x?}",
        &input[..32]
    );
    assert_eq!(
        actual,
        expected,
        "Ngi32.dll RVA {rva:#x}, arguments {:02x?}",
        &input[..32]
    );
    input
}

fn compare_original(rva: u32, inputs: &[Vec<u8>]) {
    oracle::compare_abi("Ngi32.dll", rva, 0x31154, "rsli", inputs, |packet| {
        run(rva, packet)
    });
}

fn run(rva: u32, packet: &mut [u8]) -> u32 {
    let base = BASE as u32;
    let index = i32::from_le_bytes(packet[..4].try_into().unwrap());
    let result = match rva {
        FIND => rs_find(packet, base, &packet[8..32]),
        INFO => {
            let mut out: [u8; 20] = packet[32..52].try_into().unwrap();
            let result = rs_get_info(packet, base, index, &mut out);
            packet[32..52].copy_from_slice(&out);
            result
        }
        METHOD => rs_get_pack_method(packet, base, index),
        COUNT => return rs_lib_num(packet, base),
        _ => unreachable!(),
    };
    match result {
        Ok(eax) => eax,
        Err(code) => {
            packet[4..8].copy_from_slice(&code.to_le_bytes());
            0
        }
    }
}
