use crate::{
    oracle::compare_abi,
    terrain::hemisphere::{cap, initialize, quad, HEAP_START, IMAGE_SIZE},
};

// Terrain.dll (GOG), SHA-256
// af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
const ALLOCATOR_IMPORT: u32 = 0x64090;
const STREAMS: [usize; 3] = [16, 24, 32];
const PATCH_SIZE: usize = 144;
const PATCH_HEAP: usize = 48;
const FILL: u8 = 0xa5;
const SECTOR_RING_COUNTS: [(i32, i32); 12] = [
    (8, 3),
    (6, 3),
    (5, 2),
    (4, 1),
    (16, 6),
    (12, 5),
    (10, 4),
    (8, 3),
    (24, 9),
    (20, 8),
    (16, 6),
    (10, 4),
];

fn patch_input(args: [i32; 4], fill: u8) -> Vec<u8> {
    let mut packet = vec![fill; PATCH_SIZE];
    for (word, arg) in packet.chunks_exact_mut(4).zip(args) {
        word.copy_from_slice(&arg.to_le_bytes());
    }
    packet
}

fn allocate(cursor: &mut usize, size: usize) -> usize {
    let offset = *cursor;
    *cursor += size.max(1).next_multiple_of(16);
    offset
}

fn apply_patch(packet: &mut [u8], quadrilateral: bool) -> u32 {
    let [sectors, rings, sector, ring] =
        std::array::from_fn(|i| i32::from_le_bytes(packet[4 * i..][..4].try_into().unwrap()));
    let mut cursor = PATCH_HEAP;
    let mut alloc = |size| allocate(&mut cursor, size);
    let eax = if quadrilateral {
        quad(packet, &mut alloc, sectors, rings, sector, ring, STREAMS)
    } else {
        cap(packet, &mut alloc, sectors, rings, sector, STREAMS)
    };
    assert_eq!(cursor, packet.len(), "final patch allocation");
    eax
}

fn apply_init(packet: &mut [u8]) -> u32 {
    let mut cursor = HEAP_START;
    let eax = initialize(packet, &mut |size| allocate(&mut cursor, size));
    assert_eq!(cursor, packet.len(), "final initialization allocation");
    eax
}

fn patch_inputs(quadrilateral: bool) -> Vec<Vec<u8>> {
    let mut inputs = Vec::new();
    for (sectors, rings) in SECTOR_RING_COUNTS {
        for sector in 0..sectors {
            if quadrilateral {
                for ring in 1..rings {
                    inputs.push(patch_input([sectors, rings, sector, ring], FILL));
                }
            } else {
                inputs.push(patch_input([sectors, rings, sector, 0], FILL));
            }
        }
    }
    assert_eq!(inputs.len(), if quadrilateral { 649 } else { 139 });
    inputs.push(patch_input([0; 4], 0x5a));
    inputs.push(patch_input([-3, 7, i32::MAX, i32::MAX], 0x37));
    inputs
}

fn assert_words(packet: &[u8], offset: usize, expected: &[u32]) {
    for (i, &word) in expected.iter().enumerate() {
        let address = offset + 4 * i;
        let actual = u32::from_le_bytes(packet[address..][..4].try_into().unwrap());
        assert_eq!(actual, word, "word at {address:#06x}");
    }
}

#[test]
#[rustfmt::skip]
fn cap_matches_recorded_seam() {
    let mut packet = patch_input([8, 3, 7, 0], FILL);
    assert_eq!(apply_patch(&mut packet, false), 48);
    assert_words(&packet, 16, &[48, 12, 96, 0, 112, 8]);
    assert_words(&packet, 48, &[
        0, 0, 0x3f80_0000,
        0x33bb_bd2e, 0x3f00_0000, 0x3f5d_b3d7,
        0xbeb5_04ef, 0x3eb5_04f7, 0x3f5d_b3d7,
    ]);
    assert_words(&packet, 96, &[0xa57f_0000]);
    assert_words(&packet, 112, &[
        0x3f00_0000, 0x3f00_0000,
        0x3f00_0001, 0x3f40_0000,
        0x3ea5_7d88, 0x3f2d_413e,
    ]);
}

#[test]
#[rustfmt::skip]
fn quad_matches_recorded_seam_and_equator() {
    let mut packet = patch_input([8, 3, 7, 2], FILL);
    assert_eq!(apply_patch(&mut packet, true), 48);
    assert_words(&packet, 16, &[48, 12, 96, 0, 112, 8]);
    assert_words(&packet, 48, &[
        0x3422_9634, 0x3f5d_b3d8, 0x3eff_ffff,
        0x343b_bd2e, 0x3f80_0000, 0xb33b_bd2e,
        0xbf35_04ef, 0x3f35_04f7, 0xb33b_bd2e,
        0xbf1c_c46d, 0x3f1c_c474, 0x3eff_ffff,
    ]);
    assert_words(&packet, 96, &[0xa57f_0000]);
    assert_words(&packet, 112, &[
        0x3f00_0001, 0x3f6e_d9ec,
        0x3f00_0001, 0x3f80_0000,
        0x3e15_f622, 0x3f5a_827c,
        0x3e46_7726, 0x3f4e_623a,
    ]);
}

#[test]
#[rustfmt::skip]
fn initialize_matches_recorded_static_mesh_and_single_ring() {
    let mut packet = vec![FILL; IMAGE_SIZE];
    assert_eq!(apply_init(&mut packet), 0);
    assert_words(&packet, 0x1672, &[0x3f00_0000, 0x3f7d_70a4, 0, 0, 0x3f7d_70a4, 0]);
    assert_words(&packet, 0x16dc, &[0xa57f_0000, 0xffff_ffff, 0xff00_0000]);
    assert_words(&packet, 0x16e8, &[0x0001_0000, 0x0002_0002, 3]);
    assert_words(&packet, 0x16f4, &[
        0x1672, 8, 0x168c, 12, 0x16dc, 0, 0x16bc, 8, 0x16e0, 0, 0x16e4, 0,
    ]);
    assert_words(&packet, 0x1730, &[16, 12, 5, 0, 80, 48, 30, 16, 192, 140, 80, 30]);
    assert_words(&packet, 0x1760, &[8, 6, 5, 4, 16, 12, 10, 8, 24, 20, 16, 10]);

    // The fourth mesh has one ring. Its three empty quad arrays each reserve 16 bytes.
    for (column, pointer) in [0x3140, 0x3150, 0x3160, 0x3170, 0x3190, 0x31b0]
        .into_iter()
        .enumerate()
    {
        assert_words(&packet, 0x179c + 0x30 * column, &[pointer]);
    }
    assert_eq!(packet[0x3140..0x3170], [FILL; 0x30]);
    assert_words(&packet, 0x3170, &[0x31d0, 12, 0x3230, 12, 0x3290, 12, 0x32f0, 12]);
    assert_words(&packet, 0x32f0, &[
        0, 0, 0x3f80_0000,
        0x343b_bd2e, 0x3f80_0000, 0xb33b_bd2e,
        0xbf80_0000, 0x324c_de2e, 0xb33b_bd2e,
    ]);
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn caps_match_original() {
    compare_abi(
        "Terrain.dll",
        0x18190,
        ALLOCATOR_IMPORT,
        "op9cap",
        &patch_inputs(false),
        |packet| apply_patch(packet, false),
    );
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn quads_match_original() {
    compare_abi(
        "Terrain.dll",
        0x18310,
        ALLOCATOR_IMPORT,
        "op9quad",
        &patch_inputs(true),
        |packet| apply_patch(packet, true),
    );
}

#[test]
#[ignore = "requires GOG and the x86 oracle"]
fn initialization_matches_original() {
    let inputs = [FILL, 0x5a].map(|fill| vec![fill; IMAGE_SIZE]);
    compare_abi(
        "Terrain.dll",
        0x18520,
        ALLOCATOR_IMPORT,
        "op9init",
        &inputs,
        apply_init,
    );
}
