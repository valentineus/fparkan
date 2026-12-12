use crate::control::{device_count, device_tag, find_device_tag};
use crate::tests::synthetic_effective_control_device;
use crate::{control_budget_category, EffectiveControlDevice};

#[path = "../../../tools/oracle/compare.rs"]
mod oracle;

const TAGS: [u32; 7] = [1, 30, 1, 0x8000_0001, u32::MAX, 1, 0];
const SEARCHES: [(u32, u32, u32); 13] = [
    (1, 0, 0),
    (1, 1, 2),
    (1, 2, 2),
    (1, 3, 5),
    (1, 6, u32::MAX),
    (30, 0, 1),
    (0, 2, 6),
    (0x8000_0001, 1, 3),
    (u32::MAX, 4, 4),
    (0, 7, u32::MAX),
    (1, 8, u32::MAX),
    (1, u32::MAX, u32::MAX),
    (99, 0, u32::MAX),
];

fn device(tag: u32) -> EffectiveControlDevice {
    synthetic_effective_control_device(9, tag, 0, None, None)
}

#[test]
fn device_table_matches_original_vectors() {
    assert_eq!(device_count(&[]), 0);
    assert_eq!(find_device_tag(&[], 1, 0), u32::MAX);

    let devices: Vec<_> = TAGS.into_iter().map(device).collect();
    assert_eq!(device_count(&devices), 7);
    for (index, tag) in TAGS.into_iter().enumerate() {
        assert_eq!(device_tag(&devices, index as u32), tag, "device {index}");
    }
    for (tag, start, expected) in SEARCHES {
        assert_eq!(
            find_device_tag(&devices, tag, start),
            expected,
            "tag {tag:#010x}, start {start}"
        );
    }

    let category_devices: Vec<_> = (0..=35).map(device).collect();
    assert_eq!(device_count(&category_devices), 36);
}

const TABLE_PTR: usize = 0x5bc;
const COUNT: usize = 0x5c0;
const TABLE: usize = 0x5c4;
const ROW_SIZE: usize = 0x50;
const DESCRIPTOR_PTR: usize = 0x48;
const DESCRIPTOR: usize = 0x4c;

fn write_word(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn read_word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().expect("DWORD"))
}

fn packet(tags: &[u32], edx: u32, start: u32) -> Vec<u8> {
    let count = tags.len();
    let rows = TABLE + 4 * count;
    let mut bytes = vec![0xa5; rows + ROW_SIZE * count];
    write_word(&mut bytes, 0, edx);
    write_word(&mut bytes, 4, start);
    write_word(&mut bytes, TABLE_PTR, TABLE as u32);
    write_word(&mut bytes, COUNT, count as u32);
    for (index, &tag) in tags.iter().enumerate() {
        let row = rows + ROW_SIZE * (count - 1 - index);
        write_word(&mut bytes, TABLE + 4 * index, row as u32);
        write_word(&mut bytes, row + DESCRIPTOR_PTR, (row + DESCRIPTOR) as u32);
        write_word(&mut bytes, row + DESCRIPTOR, tag);
    }
    bytes
}

fn decode_devices(bytes: &[u8]) -> Vec<EffectiveControlDevice> {
    let table = read_word(bytes, TABLE_PTR) as usize;
    let count = read_word(bytes, COUNT) as usize;
    (0..count)
        .map(|index| {
            let row = read_word(bytes, table + 4 * index) as usize;
            let descriptor = read_word(bytes, row + DESCRIPTOR_PTR) as usize;
            device(read_word(bytes, descriptor))
        })
        .collect()
}

// SHA-256 bcb86318089028548a178b03a21accdce15df0cc85ddd91674cf3c2f55012c6e
#[test]
#[ignore = "requires the original 32-bit GOG Control.dll"]
fn device_table_matches_control_dll() {
    let category_tags: Vec<_> = (0..=35).collect();
    let counts = [
        packet(&[], 0, 0),
        packet(&TAGS, 0, 0),
        packet(&category_tags, 0, 0),
    ];
    oracle::compare_abi(
        "Control.dll",
        0x8830,
        0x3ccc8,
        "controldevices",
        &counts,
        |bytes| device_count(&decode_devices(bytes)),
    );

    let tags: Vec<_> = (0..TAGS.len() as u32)
        .map(|index| packet(&TAGS, index, 0))
        .collect();
    oracle::compare_abi(
        "Control.dll",
        0x2c390,
        0x3ccc8,
        "controldevices",
        &tags,
        |bytes| device_tag(&decode_devices(bytes), read_word(bytes, 0)),
    );

    let mut searches = vec![packet(&[], 1, 0)];
    searches.extend(SEARCHES.map(|(tag, start, _)| packet(&TAGS, tag, start)));
    oracle::compare_abi(
        "Control.dll",
        0x2c3c0,
        0x3ccc8,
        "controldevices",
        &searches,
        |bytes| {
            find_device_tag(
                &decode_devices(bytes),
                read_word(bytes, 0),
                read_word(bytes, 4),
            )
        },
    );

    let categories: Vec<_> = (0..35)
        .map(|index| packet(&category_tags, index, 0))
        .collect();
    oracle::compare_abi(
        "Control.dll",
        0x2c3a0,
        0x3ccc8,
        "controldevices",
        &categories,
        |bytes| {
            let devices = decode_devices(bytes);
            let current_tag = device_tag(&devices, read_word(bytes, 0));
            control_budget_category(current_tag).expect("supported current descriptor tag") as u32
        },
    );

    // Tag 35 is a DLL-only observation. The Rust category mapping rejects this tag.
    oracle::compare_abi(
        "Control.dll",
        0x2c3a0,
        0x3ccc8,
        "controldevices",
        &[packet(&category_tags, 35, 0)],
        |_| 8,
    );
}
