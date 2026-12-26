use crate::cockpit_indicators::{camouflage_indicator, repair_indicator};
use crate::control::{
    category_word, command_property, device_category, device_count, device_state, device_tag,
    find_device_tag, search_devices,
};
use crate::strategic_view::command_link;
use crate::tests::synthetic_effective_control_device;
use crate::EffectiveControlDevice;

use crate::oracle;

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

// Control.dll RVA 0x2c3a0 results for tags 0 through 47.
const CATEGORY_WORDS: [u32; 48] = [
    0, 4, 4, 0, 2, 3, 0, 0, 2, 5, 5, 0, 0, 0, 1, 0, 3, 2, 0, 1, 3, 5, 4, 0, 4, 0, 3, 5, 0, 0, 4, 0,
    1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024, 2048, 4096, 8192, 16384, 32768,
];
const WRAPPED_TAG_CATEGORIES: [(u32, u32); 4] = [
    (u32::MAX, 0x305),
    (0x4000_0001, 4),
    (0x8000_0023, 8),
    (0xc000_002f, 0x8000),
];

fn device(tag: u32) -> EffectiveControlDevice {
    synthetic_effective_control_device(9, tag, 0, None, None)
}

#[test]
fn device_table_matches_original_vectors() {
    assert_eq!(device_count(&[]), 0);
    assert_eq!(find_device_tag(&[], 1, 0), u32::MAX);
    assert_eq!(search_devices(&[], 0, 1), u32::MAX);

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
        assert_eq!(
            search_devices(&devices, start, tag),
            expected,
            "tag {tag:#010x}, start {start}"
        );
    }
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

#[test]
#[ignore = "requires the original 32-bit GOG Control.dll"]
fn generated_device_search_matches_both_interfaces() {
    use crate::property;
    use proptest::prelude::*;

    let tag = || {
        prop_oneof![
            2 => any::<u32>(),
            3 => proptest::sample::select(vec![0_u32, 1, 2, 4, 19, 26, 0x8000_0002, u32::MAX]),
        ]
    };
    for entry in [0x2c3c0, 0x2ea80] {
        let label = format!("Control.dll RVA {entry:#x}");
        property::compare(
            &label,
            property::seed(u64::from(entry)),
            512,
            (
                proptest::collection::vec((tag(), any::<bool>()), 0..=24),
                tag(),
                0_u8..6,
                any::<u32>(),
            ),
            |(rows, wanted, boundary, cursor)| {
                let count = rows.len() as u32;
                let start = match boundary {
                    0 => 0,
                    1 => count.saturating_sub(1),
                    2 => count,
                    3 => count + 1,
                    4 => u32::MAX,
                    _ => cursor % count.max(1),
                };
                let tags: Vec<_> = rows
                    .into_iter()
                    .map(|(value, hit)| if hit { wanted } else { value })
                    .collect();
                packet(&tags, wanted, start)
            },
            |inputs| {
                oracle::original_results("Control.dll", entry, 0x3ccc8, "controldevices", inputs)
            },
            |bytes| {
                let devices = decode_devices(bytes);
                let wanted = read_word(bytes, 0);
                let start = read_word(bytes, 4);
                if entry == 0x2c3c0 {
                    find_device_tag(&devices, wanted, start)
                } else {
                    search_devices(&devices, start, wanted)
                }
            },
        );
    }
}

fn category_vectors() -> Vec<(Vec<u8>, u32)> {
    let tags: Vec<_> = (0..CATEGORY_WORDS.len() as u32).collect();
    let mut vectors: Vec<_> = tags
        .iter()
        .zip(CATEGORY_WORDS)
        .map(|(&index, expected)| (packet(&tags, index, 0), expected))
        .collect();
    for (tag, expected) in WRAPPED_TAG_CATEGORIES {
        let tags = [0x101, tag];
        for index in [1, 0xc000_0001] {
            vectors.push((packet(&tags, index, 0), expected));
        }
    }
    vectors
}

#[test]
fn device_table_categories_match_original_vectors() {
    for (input, expected) in category_vectors() {
        let devices = decode_devices(&input);
        let index = read_word(&input, 0);
        assert_eq!(
            device_category(&devices, index, category_word),
            Some(expected),
            "device index {index:#010x}"
        );
    }
}

#[test]
fn device_table_category_reads_past_the_backed_words() {
    let category = device_category(&[device(48)], 0, |rva| {
        assert_eq!(rva, 0x3cd88);
        Some(0x7654_3210)
    });
    assert_eq!(category, Some(0x7654_3210));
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
    oracle::compare_abi(
        "Control.dll",
        0x2ea80,
        0x3ccc8,
        "controldevices",
        &searches,
        |bytes| {
            search_devices(
                &decode_devices(bytes),
                read_word(bytes, 4),
                read_word(bytes, 0),
            )
        },
    );

    let categories: Vec<_> = category_vectors()
        .into_iter()
        .map(|(input, _)| input)
        .collect();
    oracle::compare_abi(
        "Control.dll",
        0x2c3a0,
        0x3ccc8,
        "controldevices",
        &categories,
        |bytes| {
            device_category(&decode_devices(bytes), read_word(bytes, 0), category_word)
                .expect("mapped category word")
        },
    );
}

const COMMAND_PROPERTIES: [([u32; 4], Option<u32>); 7] = [
    ([0, 0, 1, 0x0800_0000], None),
    ([1, 2, 0, 0x0800_0000], Some(0)),
    ([1, 2, 1, 0x0800_0000], Some(1)),
    ([0, 2, 1, 0x0400_0000], Some(0)),
    ([2, 2, 1, 0x0800_0000], None),
    ([u32::MAX, 2, 1, 0x0800_0000], None),
    ([0, 2, 1, u32::MAX], Some(1)),
];

const DEVICE_STATES: [([u32; 3], u32); 5] = [
    ([0, 0x20, 1], 0x20),
    ([1, 0x1000, 0], 0),
    ([u32::MAX, u32::MAX, 0x100], 0),
    ([2, 0x1234_5678, 0x80], 0x1234_5678),
    ([7, 0x8000_0000, u32::MAX], 0x8000_0000),
];

// The third entry records the index passed to the query, or no query.
const COMMAND_LINKS: [([u32; 5], u32, Option<u32>); 9] = [
    ([1, 0, 1, 1, 1], 0, None),
    ([0, 1, 1, 1, 0], 1, Some(1)),
    ([0, 2, 1, 0, 1], 0, Some(2)),
    ([1, 3, 1, 0x101, 1], 0, Some(3)),
    ([1, u32::MAX, 0, 0, 0], 1, Some(u32::MAX)),
    ([2, u32::MAX, 0, 1, 0], 0, Some(u32::MAX)),
    ([1, 0x8000_0000, 1, 2, u32::MAX], 0, Some(0x8000_0000)),
    ([0, u32::MAX, 1, 1, 0], 1, Some(u32::MAX)),
    ([0, 1, 1, u32::MAX, 1], 0, Some(1)),
];

// Index, repair state, camouflage state, return, and index passed to the read.
const INDICATORS: [(u32, u32, u32, u32, Option<u32>); 6] = [
    (0, 0x20, 0x1000, 1, Some(0)),
    (1, 0, 0, 0, Some(1)),
    (2, 0x21, 0x1001, 0, Some(2)),
    (0x8000_0000, 0x1_0020, 0x1_1000, 0, Some(0x8000_0000)),
    (u32::MAX, 0x20, 0x1000, 0, None),
    (3, 0x20, 0x1000, 1, Some(3)),
];

const NO_CALL: [u32; 3] = [0, 7, 7];
const INITIAL_PROPERTY: u32 = 0x1234_5678;

fn words(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

fn log_call(bytes: &mut [u8], first: u32, second: u32) {
    let calls = read_word(bytes, 0);
    write_word(bytes, 0, calls + 1);
    write_word(bytes, 4, first);
    write_word(bytes, 8, second);
}

fn property_packet(input: [u32; 4], output: Option<u32>) -> Vec<u8> {
    let [index, count, has_cache, flags] = input;
    words(&[
        index,
        count,
        has_cache,
        flags,
        u32::from(output.is_some()),
        output.unwrap_or(INITIAL_PROPERTY),
    ])
}

fn state_packet(input: [u32; 3], read: [u32; 3]) -> Vec<u8> {
    let [index, value, status] = input;
    let [calls, index_log, selector_log] = read;
    words(&[index, value, status, calls, index_log, selector_log])
}

fn link_packet(input: [u32; 5], find: [u32; 3], read: [u32; 3]) -> Vec<u8> {
    words(&[input.as_slice(), &find, &read].concat())
}

fn run_property(bytes: &mut [u8]) -> u32 {
    let flags = (read_word(bytes, 8) != 0).then(|| read_word(bytes, 12));
    let output = command_property(read_word(bytes, 0), read_word(bytes, 4), flags);
    match output {
        Some(value) => {
            write_word(bytes, 16, 1);
            write_word(bytes, 20, value);
            value
        }
        None => 0,
    }
}

fn run_state(bytes: &mut [u8]) -> u32 {
    let index = read_word(bytes, 0);
    let value = read_word(bytes, 4);
    let status = read_word(bytes, 8);
    device_state(index, |index, selector| {
        log_call(&mut bytes[12..], index, selector);
        (status, value)
    })
}

fn link_callbacks(
    bytes: &mut [u8],
) -> (
    impl FnOnce(u32, u32) -> u32 + '_,
    impl FnOnce(u32, u32) -> u32 + '_,
) {
    let index = read_word(bytes, 4);
    let value = read_word(bytes, 12);
    let (find_log, read_log) = bytes[20..].split_at_mut(12);
    let find = move |start, tag| {
        log_call(find_log, start, tag);
        index
    };
    let read = move |index, selector| {
        log_call(read_log, index, selector);
        value
    };
    (find, read)
}

fn run_command_link(bytes: &mut [u8]) -> u32 {
    let unit_word = read_word(bytes, 0);
    let writes = read_word(bytes, 8) != 0;
    let (find, read) = link_callbacks(bytes);
    u32::from(command_link(unit_word, find, |index, selector| {
        let value = read(index, selector);
        writes.then_some(value)
    }))
}

fn run_repair(bytes: &mut [u8]) -> u32 {
    let (find, read) = link_callbacks(bytes);
    u32::from(repair_indicator(find, |index| read(index, 0x14)))
}

fn run_camouflage(bytes: &mut [u8]) -> u32 {
    let (find, read) = link_callbacks(bytes);
    u32::from(camouflage_indicator(find, |index| read(index, 0x14)))
}

fn assert_vector(
    mut input: Vec<u8>,
    expected_memory: Vec<u8>,
    expected_result: u32,
    run: impl FnOnce(&mut [u8]) -> u32,
) {
    let result = run(&mut input);
    assert_eq!(result, expected_result, "packet {input:02x?}");
    assert_eq!(input, expected_memory);
}

#[test]
fn control_queries_match_original_vectors() {
    for (input, output) in COMMAND_PROPERTIES {
        assert_vector(
            property_packet(input, None),
            property_packet(input, output),
            output.unwrap_or(0),
            run_property,
        );
    }
    for (input, result) in DEVICE_STATES {
        assert_vector(
            state_packet(input, NO_CALL),
            state_packet(input, [1, input[0], 0x600]),
            result,
            run_state,
        );
    }
}

#[test]
fn command_link_matches_original_vectors() {
    for (input, result, read) in COMMAND_LINKS {
        assert_vector(
            link_packet(input, NO_CALL, NO_CALL),
            link_packet(
                input,
                [1, 0, 1],
                read.map_or(NO_CALL, |index| [1, index, 0x75]),
            ),
            result,
            run_command_link,
        );
    }
}

#[test]
fn indicators_match_original_vectors() {
    for (index, repair, camouflage, result, read) in INDICATORS {
        let read = read.map_or(NO_CALL, |index| [1, index, 0x14]);
        let repair = [0, index, 0, repair, 0];
        assert_vector(
            link_packet(repair, NO_CALL, NO_CALL),
            link_packet(repair, [1, 0, 15], read),
            result,
            run_repair,
        );
        let camouflage = [0, index, 0, camouflage, 0];
        assert_vector(
            link_packet(camouflage, NO_CALL, NO_CALL),
            link_packet(camouflage, [1, 0, 10], read),
            result,
            run_camouflage,
        );
    }
}

// SHA-256 bcb86318089028548a178b03a21accdce15df0cc85ddd91674cf3c2f55012c6e
#[test]
#[ignore = "requires the original 32-bit GOG Control.dll"]
fn control_queries_match_control_dll() {
    oracle::compare_abi(
        "Control.dll",
        0x2e580,
        0x48a30,
        "commandlink",
        &COMMAND_PROPERTIES.map(|(input, _)| property_packet(input, None)),
        run_property,
    );
    oracle::compare_abi(
        "Control.dll",
        0x2ed60,
        0x48a30,
        "commandlink",
        &DEVICE_STATES.map(|(input, _)| state_packet(input, NO_CALL)),
        run_state,
    );
}

// SHA-256 d1dc4ea8535e2069b0a05c9e8be2724dd438ba44cca7a83007d8b2e50f9e35fa
#[test]
#[ignore = "requires the original 32-bit GOG iron3d.dll"]
fn command_link_and_indicators_match_iron3d_dll() {
    oracle::compare_abi(
        "iron3d.dll",
        0x773a0,
        0xe64d0,
        "commandlink",
        &COMMAND_LINKS.map(|(input, ..)| link_packet(input, NO_CALL, NO_CALL)),
        run_command_link,
    );
    oracle::compare_abi(
        "iron3d.dll",
        0x77260,
        0xe64d0,
        "commandlink",
        &INDICATORS
            .map(|(index, repair, ..)| link_packet([0, index, 0, repair, 0], NO_CALL, NO_CALL)),
        run_repair,
    );
    oracle::compare_abi(
        "iron3d.dll",
        0x77290,
        0xe64d0,
        "commandlink",
        &INDICATORS.map(|(index, _, camouflage, ..)| {
            link_packet([0, index, 0, camouflage, 0], NO_CALL, NO_CALL)
        }),
        run_camouflage,
    );
}
