use super::{get_ig_object, object_flags, object_player, pack_object_id, set_object_flags};

const PACK_ID: u32 = 0x7820;
const GET_OBJECT: u32 = 0x7860;
const GET_FLAGS: u32 = 0x78e0;
const GET_PLAYER: u32 = 0x7990;
const SET_FLAGS: u32 = 0x7920;
const GROUP_RVAS: [u32; 4] = [GET_OBJECT, GET_FLAGS, GET_PLAYER, SET_FLAGS];
const DIAGNOSTIC_OFFSET: usize = 28;
const DIAGNOSTIC_LEN: usize = 128;
const PACKET_LEN: usize = DIAGNOSTIC_OFFSET + DIAGNOSTIC_LEN;

// World3D.dll (GOG), SHA-256 17e4a3089b2583a8cf2356c9db0390b1aba138356a09130d79b4e7e4791da61e.
#[rustfmt::skip]
const PACK_VECTORS: [([u32; 4], u32); 7] = [
    ([0, 0, 0, 0], 0),
    ([1, 1, 0, 0], 0x1100_0000),
    ([1, 0xb, 0, 1], 0x1b00_0001),
    ([1, 4, 0, 8], 0x1400_0008),
    ([1, 9, 0, 0x10], 0x1900_0010),
    ([0x21, 0x32, 0x0107, 0x0001_000b], 0x1207_000b),
    ([u32::MAX; 4], u32::MAX),
];

// Input: id, bound, pointer, flags, new flags, owner byte and stored id.
// Output: EAX for each GROUP_RVAS entry, then the stored flags after SET_FLAGS.
#[rustfmt::skip]
const GROUP_VECTORS: [([u32; 7], [u32; 5]); 10] = [
    ([0,           1,      0x1234_5678, 0xabcd_4321, 0,           0xff, 0x1100_0000],
     [0,           0xabcd_4321, 0xff, 0,           0]),
    ([0x1100_0000, 1,      0x1985_0a5c, 1,           0,           0x80, 0x1100_0000],
     [0x1985_0a5c, 1,           0x80, 0,           0]),
    ([0xe300_0000, 1,      0x1985_0a5c, 0,           0xdead_beef, 1,    0x1100_0000],
     [0x1985_0a5c, 0,           1,    0,           0xdead_beef]),
    ([0x1b00_0001, 1,      0x0376_36b0, 0x8000_0000, 1,           0x7f, 0x1b00_0001],
     [0,           0x8000_0000, 0x7f, 1,           1]),
    ([0x1500_000c, 0xe,    0x0bde_c30c, 0,           u32::MAX,    0,    0x1500_000c],
     [0x0bde_c30c, 0,           0,    0xc,         u32::MAX]),
    ([0x1400_000e, 0x10,   0x0dbd_fec8, 1,           1,           0x1f, 0x1400_000e],
     [0x0dbd_fec8, 1,           0x1f, 0xe,         1]),
    ([0x9902_0bb7, 0x0bb8, 0,           0x55aa_55aa, 0xaa55_aa55, 0xf2, 0x1902_0bb7],
     [0,           0x55aa_55aa, 0xf2, 0x0006_4b7d, 0xaa55_aa55]),
    ([0x7707_0bb7, 0x0bb8, u32::MAX,    0x1122_3344, 0x9988_7766, 0xff, 0x1707_0bb7],
     [u32::MAX,    0x1122_3344, 0xff, 0x0015_eaec, 0x9988_7766]),
    ([0x1301_0001, 0,      0xabcd_1234, 0xfe00_0000, 0x8000_0000, 4,    0x1301_0001],
     [0,           0xfe00_0000, 4,    0x0003_1fe4, 0x8000_0000]),
    ([0x0003_0004, u32::MAX, 0x1111_aaaa, 1,         0x1234_5678, 2,    0x0003_0004],
     [0x1111_aaaa, 1,           2,    0x0009_5fad, 0x1234_5678]),
];

const BAD_VECTORS: [(u32, &[u8]); 3] = [
    (
        0x1208_0001,
        b"GetIGObject: Illegal player number : ObjID = 0x12080001, PlayerN = 0x00000008, Index = 0x00000001\n\0",
    ),
    (
        u32::MAX,
        b"GetIGObject: Illegal player number : ObjID = 0xffffffff, PlayerN = 0x000000ff, Index = 0x0000ffff\n\0",
    ),
    (
        0xefff_abcd,
        b"GetIGObject: Illegal player number : ObjID = 0xefffabcd, PlayerN = 0x000000ff, Index = 0x0000abcd\n\0",
    ),
];

fn read_word(packet: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(packet[offset..offset + 4].try_into().unwrap())
}

fn write_word(packet: &mut [u8], offset: usize, word: u32) {
    packet[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
}

fn pack_packet(words: [u32; 4]) -> [u8; 16] {
    let mut packet = [0; 16];
    for (index, word) in words.into_iter().enumerate() {
        write_word(&mut packet, index * 4, word);
    }
    packet
}

fn group_packet(words: [u32; 7]) -> [u8; PACKET_LEN] {
    let mut packet = [0xa5; PACKET_LEN];
    for (index, word) in words.into_iter().enumerate() {
        write_word(&mut packet, index * 4, word);
    }
    packet
}

fn bad_packet(id: u32) -> [u8; PACKET_LEN] {
    group_packet([id, 0, 0, 0, 0, 0, 0])
}

fn run_pack(packet: &mut [u8]) -> u32 {
    pack_object_id(
        read_word(packet, 0),
        read_word(packet, 4),
        read_word(packet, 8),
        read_word(packet, 12),
    )
}

fn run_group(rva: u32, packet: &mut [u8]) -> u32 {
    let id = read_word(packet, 0);
    let group = ((id >> 16) & 0xff) as usize;
    if group >= 8 {
        assert_eq!(rva, GET_OBJECT);
        return get_ig_object(
            &[],
            id,
            packet[DIAGNOSTIC_OFFSET..].as_mut().try_into().unwrap(),
        );
    }

    let base = group * 0x31fe3;
    let slot = (id & 0xffff) as usize;
    let bound = base + 0xc738 / 4;
    let flags = base + 0x5dc0 / 4 + slot;
    let owner = 0xbb80 + slot;
    let owner_word = base + owner / 4;
    let mut groups = vec![0x9ea3_bfc1_u32; bound + 1];
    groups[bound] = read_word(packet, 4);
    groups[base + slot] = read_word(packet, 8);
    groups[base + 0x2ee0 / 4 + slot] = read_word(packet, 24);
    groups[flags] = read_word(packet, 12);
    let mut owners = groups[owner_word].to_le_bytes();
    owners[owner % 4] = packet[20];
    groups[owner_word] = u32::from_le_bytes(owners);

    let mut expected = groups.clone();
    let eax = match rva {
        GET_OBJECT => get_ig_object(
            &groups,
            id,
            packet[DIAGNOSTIC_OFFSET..].as_mut().try_into().unwrap(),
        ),
        GET_FLAGS => object_flags(&groups, id),
        GET_PLAYER => object_player(&groups, id),
        SET_FLAGS => {
            let new_flags = read_word(packet, 16);
            let eax = set_object_flags(&mut groups, id, new_flags);
            expected[flags] = new_flags;
            write_word(packet, 12, groups[flags]);
            eax
        }
        _ => unreachable!("unexpected World3D.dll RVA {rva:#x}"),
    };
    let changed_word = groups
        .iter()
        .zip(expected)
        .position(|(actual, expected)| *actual != expected);
    assert_eq!(
        changed_word, None,
        "RVA {rva:#x}, id {id:#010x}: registry word mismatch"
    );
    eax
}

#[test]
fn registry_matches_saved_original_vectors() {
    for (words, expected_eax) in PACK_VECTORS {
        let before = pack_packet(words);
        let mut packet = before;
        assert_eq!(
            run_pack(&mut packet),
            expected_eax,
            "pack input {words:08x?}"
        );
        assert_eq!(packet, before);
    }

    for (words, expected) in GROUP_VECTORS {
        for (rva, expected_eax) in GROUP_RVAS.into_iter().zip(expected) {
            let mut packet = group_packet(words);
            let mut expected_packet = packet;
            if rva == SET_FLAGS {
                write_word(&mut expected_packet, 12, expected[4]);
            }
            let id = words[0];
            assert_eq!(
                run_group(rva, &mut packet),
                expected_eax,
                "RVA {rva:#x}, id {id:#010x}: EAX"
            );
            assert_eq!(
                packet, expected_packet,
                "RVA {rva:#x}, id {id:#010x}: memory"
            );
        }
    }

    for (id, diagnostic) in BAD_VECTORS {
        let mut packet = bad_packet(id);
        let mut expected = packet;
        expected[DIAGNOSTIC_OFFSET..DIAGNOSTIC_OFFSET + diagnostic.len()]
            .copy_from_slice(diagnostic);
        assert_eq!(run_group(GET_OBJECT, &mut packet), 0, "id {id:#010x}: EAX");
        assert_eq!(packet, expected, "id {id:#010x}: memory");
    }
}

#[test]
#[ignore = "requires GOG World3D.dll and the x86 oracle"]
fn registry_matches_original_dll() {
    let packed: Vec<_> = PACK_VECTORS
        .map(|(words, _)| pack_packet(words).to_vec())
        .into();
    crate::oracle::compare_abi(
        "World3D.dll",
        PACK_ID,
        0x13d520,
        "worldregistry",
        &packed,
        run_pack,
    );

    let mut groups: Vec<_> = GROUP_VECTORS
        .map(|(words, _)| group_packet(words).to_vec())
        .into();
    for rva in GROUP_RVAS {
        if rva == GET_OBJECT {
            groups.extend(BAD_VECTORS.map(|(id, _)| bad_packet(id).to_vec()));
        }
        crate::oracle::compare_abi(
            "World3D.dll",
            rva,
            0x13d520,
            "worldregistry",
            &groups,
            |packet| run_group(rva, packet),
        );
        groups.truncate(GROUP_VECTORS.len());
    }
}
