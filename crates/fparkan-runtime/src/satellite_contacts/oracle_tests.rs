use super::markers::{
    building_icon, contact_color, mode_three, mode_zero, relation_one, relation_two, relation_zero,
};

#[path = "../../../../tools/oracle/compare.rs"]
mod oracle;

// GOG iron3d.dll SHA-256 d1dc4ea8535e2069b0a05c9e8be2724dd438ba44cca7a83007d8b2e50f9e35fa.
const ICON_CASES: [(u32, u32); 26] = [
    (0x0000_0000, u32::MAX),
    (0x0000_0001, u32::MAX),
    (0x7fff_ffff, u32::MAX),
    (0xffff_ffff, u32::MAX),
    (0x8000_0000, u32::MAX),
    (0x8000_0001, u32::MAX),
    (0x8000_0002, 0),
    (0x8000_0003, u32::MAX),
    (0x8000_0004, 1),
    (0x8000_0008, 2),
    (0x8000_0010, 3),
    (0x8000_0011, u32::MAX),
    (0x8000_0020, u32::MAX),
    (0x8000_0040, 5),
    (0x8000_0200, 9),
    (0x8000_0201, u32::MAX),
    (0x8000_0400, 7),
    (0x8000_0401, u32::MAX),
    (0x8001_0000, 4),
    (0x8002_0000, 4),
    (0x8003_0000, u32::MAX),
    (0x8004_0000, 4),
    (0x8004_0001, u32::MAX),
    (0x8010_0000, 8),
    (0x8020_0000, 8),
    (0x8030_0000, u32::MAX),
];

// Observer, target, mode, then the three successive replies from the relation query.
const CONTACT_INPUTS: [[u32; 6]; 12] = [
    [1, 1, 3, 0, 0, 0],
    [5, 3, 0, 1, 1, 1],
    [0, 7, 3, 1, 1, 1],
    [0, 2, 1, 1, 2, 0],
    [7, 0, 2, 0, 2, 1],
    [1, 4, 4, 0, 0, 0],
    [2, 5, u32::MAX, u32::MAX, u32::MAX, u32::MAX],
    [u32::MAX, 6, 0x100, 0x101, 0x102, 0x100],
    [3, 1, 1, 2, 1, 2],
    [4, 2, 2, 2, 2, 2],
    [6, 7, 0x103, 3, u32::MAX, 0],
    [0, 0, 0, 1, 1, 1],
];

const NO_QUERIES: [&[u32]; CONTACT_INPUTS.len()] = [&[]; CONTACT_INPUTS.len()];
const RELATION_QUERIES: [&[u32]; CONTACT_INPUTS.len()] = [
    &[1],
    &[5],
    &[0],
    &[0],
    &[7],
    &[1],
    &[2],
    &[u32::MAX],
    &[3],
    &[4],
    &[6],
    &[0],
];
const COLOR_RESULTS: [(u32, &[u32]); CONTACT_INPUTS.len()] = [
    (0xff80_80ff, &[]),
    (0xffff_ff00, &[]),
    (0xffa0_a0a0, &[]),
    (0xffff_00ff, &[0]),
    (0xff00_ffff, &[7, 7]),
    (0xffff_0000, &[1, 1, 1]),
    (0xffff_ff00, &[2, 2, 2]),
    (0xffff_ff00, &[u32::MAX, u32::MAX, u32::MAX]),
    (0xffff_ff00, &[3, 3, 3]),
    (0xff00_ffff, &[4, 4]),
    (0xffff_0000, &[6, 6, 6]),
    (0xff80_80ff, &[]),
];

fn contact_packet(fields: [u32; 6], queries: &[u32]) -> Vec<u8> {
    let mut log = [0xfeed_face; 3];
    log[..queries.len()].copy_from_slice(queries);
    fields
        .into_iter()
        .chain([queries.len() as u32])
        .chain(log)
        .flat_map(u32::to_le_bytes)
        .collect()
}

fn word(packet: &[u8], index: usize) -> u32 {
    let offset = index * 4;
    u32::from_le_bytes(packet[offset..offset + 4].try_into().unwrap())
}

fn write_word(packet: &mut [u8], index: usize, value: u32) {
    let offset = index * 4;
    packet[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn record_queries(packet: &mut [u8]) -> impl FnMut(u32) -> i32 + '_ {
    move |observer| {
        let count = word(packet, 6);
        assert!(count < 3, "unexpected fourth relation query");
        write_word(packet, 7 + count as usize, observer);
        write_word(packet, 6, count + 1);
        word(packet, 3 + count as usize) as i32
    }
}

fn icon_packet(packet: &mut [u8]) -> u32 {
    building_icon(word(packet, 0))
}

fn mode_three_packet(packet: &mut [u8]) -> u32 {
    mode_three(word(packet, 2))
}

fn mode_zero_packet(packet: &mut [u8]) -> u32 {
    mode_zero(word(packet, 2))
}

fn relation_zero_packet(packet: &mut [u8]) -> u32 {
    relation_zero(word(packet, 0), &mut record_queries(packet))
}

fn relation_one_packet(packet: &mut [u8]) -> u32 {
    relation_one(word(packet, 0), &mut record_queries(packet))
}

fn relation_two_packet(packet: &mut [u8]) -> u32 {
    relation_two(word(packet, 0), &mut record_queries(packet))
}

fn color_packet(packet: &mut [u8]) -> u32 {
    contact_color(
        word(packet, 0),
        word(packet, 1),
        word(packet, 2),
        &mut record_queries(packet),
    )
}

fn check_recorded(
    rva: u32,
    expected_returns: [u32; CONTACT_INPUTS.len()],
    expected_queries: [&[u32]; CONTACT_INPUTS.len()],
    rust: impl Fn(&mut [u8]) -> u32,
) {
    for ((input, expected_return), queries) in CONTACT_INPUTS
        .into_iter()
        .zip(expected_returns)
        .zip(expected_queries)
    {
        let mut packet = contact_packet(input, &[]);
        let result = rust(&mut packet);
        assert_eq!(result, expected_return, "RVA {rva:#x}, input {input:x?}");
        assert_eq!(
            packet,
            contact_packet(input, queries),
            "RVA {rva:#x}, input {input:x?}: packet memory"
        );
    }
}

#[test]
fn markers_match_recorded_gog_vectors() {
    for (class, expected_icon) in ICON_CASES {
        let mut packet = class.to_le_bytes();
        assert_eq!(icon_packet(&mut packet), expected_icon, "class {class:#x}");
        assert_eq!(
            packet,
            class.to_le_bytes(),
            "class {class:#x}: packet memory"
        );
    }
    check_recorded(
        0x39610,
        [1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        NO_QUERIES,
        mode_three_packet,
    );
    check_recorded(
        0x39620,
        [0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
        NO_QUERIES,
        mode_zero_packet,
    );
    check_recorded(
        0x395b0,
        [1, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0, 0],
        RELATION_QUERIES,
        relation_zero_packet,
    );
    check_recorded(
        0x395d0,
        [0, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 1],
        RELATION_QUERIES,
        relation_one_packet,
    );
    check_recorded(
        0x395f0,
        [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 0, 0],
        RELATION_QUERIES,
        relation_two_packet,
    );
    check_recorded(
        0x658a0,
        COLOR_RESULTS.map(|(color, _)| color),
        COLOR_RESULTS.map(|(_, queries)| queries),
        color_packet,
    );
}

#[test]
#[ignore = "requires the original 32-bit GOG DLL"]
fn markers_match_gog_dll() {
    let inputs = ICON_CASES.map(|(class, _)| class.to_le_bytes().to_vec());
    oracle::compare_abi(
        "iron3d.dll",
        0x9f460,
        0x10a5f8,
        "satellite",
        &inputs,
        icon_packet,
    );

    let inputs = CONTACT_INPUTS.map(|input| contact_packet(input, &[]));
    oracle::compare_abi(
        "iron3d.dll",
        0x39610,
        0x10a5f8,
        "satellite",
        &inputs,
        mode_three_packet,
    );
    oracle::compare_abi(
        "iron3d.dll",
        0x39620,
        0x10a5f8,
        "satellite",
        &inputs,
        mode_zero_packet,
    );
    oracle::compare_abi(
        "iron3d.dll",
        0x395b0,
        0x10a5f8,
        "satellite",
        &inputs,
        relation_zero_packet,
    );
    oracle::compare_abi(
        "iron3d.dll",
        0x395d0,
        0x10a5f8,
        "satellite",
        &inputs,
        relation_one_packet,
    );
    oracle::compare_abi(
        "iron3d.dll",
        0x395f0,
        0x10a5f8,
        "satellite",
        &inputs,
        relation_two_packet,
    );
    oracle::compare_abi(
        "iron3d.dll",
        0x658a0,
        0x10a5f8,
        "satellite",
        &inputs,
        color_packet,
    );
}
