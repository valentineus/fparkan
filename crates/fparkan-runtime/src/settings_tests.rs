use std::cell::RefCell;

use crate::control;
use fparkan_fx::effect;

#[path = "../../../tools/oracle/compare.rs"]
mod oracle;

const CONTROL_RVA: u32 = 0x42474;
const EFFECT_RVA: u32 = 0x255d4;
const MODULE: u32 = 0x81234567;
const TOKEN: u32 = 0x87654321;
const LENGTHS_OFFSET: usize = 16;
const EVENT_COUNT_OFFSET: usize = 44;
const EVENTS_OFFSET: usize = 48;
const BLOCK_OFFSET: usize = 532;

const RESOURCE_LENGTHS: [u8; 28] = [
    4, 5, 11, 7, 6, 6, 4, 5, 7, 6, 6, 5, 11, 7, 8, 6, 5, 7, 8, 6, 16, 16, 16, 16, 16, 16, 16, 16,
];
const FULL_LOADS: [(u32, u32); 28] = [
    (0, 0x84),
    (1, 0x104),
    (2, 0x184),
    (3, 0x204),
    (4, 0x284),
    (5, 0x304),
    (0x106, 0x384),
    (0x107, 0x404),
    (0x108, 0x484),
    (0x109, 0x504),
    (0x10a, 0x584),
    (0x20b, 0x604),
    (0x20c, 0x684),
    (0x20d, 0x704),
    (0x20e, 0x784),
    (0x10f, 0x804),
    (0x310, 0x884),
    (0x311, 0x904),
    (0x312, 0x984),
    (0x313, 0xa04),
    (0xf0, 0x1094),
    (0x1f0, 0x1114),
    (0x2f0, 0x1194),
    (0x3f0, 0x1214),
    (0xf1, 0x12a4),
    (0x1f1, 0x1324),
    (0x2f1, 0x13a4),
    (0x3f1, 0x1424),
];

#[derive(Clone, Copy, Debug)]
enum Entry {
    ControlCreate,
    ControlInitialize,
    EffectCreate,
    EffectInitialize,
    EffectLoad,
    LodDistributionName,
    HighQualityLodName,
}

impl Entry {
    fn block_layout(self) -> (u32, usize) {
        match self {
            Self::ControlCreate | Self::ControlInitialize => (CONTROL_RVA, 64),
            _ => (EFFECT_RVA, 0x14a4),
        }
    }
}

struct Vector {
    input: Vec<u8>,
    output: Vec<u8>,
    eax: u32,
}

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn set_word(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn record_events(bytes: &mut [u8], events: &[[u32; 4]]) {
    assert!(events.len() <= 30);
    set_word(bytes, EVENT_COUNT_OFFSET, events.len() as u32);
    for (index, event) in events.iter().enumerate() {
        for (field, value) in event.iter().enumerate() {
            set_word(bytes, EVENTS_OFFSET + 16 * index + 4 * field, *value);
        }
    }
}

fn invoke(entry: Entry, packet: &mut [u8]) -> u32 {
    let (memory_rva, block_len) = entry.block_layout();
    let (header, guarded_block) = packet.split_at_mut(BLOCK_OFFSET);
    let module = word(header, 0);
    let id = word(header, 4);
    let token = word(header, 8);
    let register_result = word(header, 12);
    let lengths = &header[LENGTHS_OFFSET..EVENT_COUNT_OFFSET];
    let block = &mut guarded_block[..block_len];
    let block_addr = block.as_ptr() as usize;
    let events = RefCell::new(Vec::new());
    let mut load_index = 0;
    let create = || {
        events.borrow_mut().push([1, 0, 0, 0]);
        token
    };
    let mut load = |module, id: u32, destination: &mut [u8; 128]| {
        let address = destination.as_ptr() as usize;
        let offset = address
            .checked_sub(block_addr)
            .expect("buffer precedes block");
        assert!(offset + destination.len() <= block_len);
        events.borrow_mut().push([2, module, id, offset as u32]);
        let len = usize::from(lengths[load_index]);
        load_index += 1;
        if len == 255 {
            return 0;
        }
        for (j, byte) in destination[..len].iter_mut().enumerate() {
            *byte = (1 + (id + j as u32) % 255) as u8;
        }
        destination[len] = 0;
        len as u32
    };
    let register = |token, code, reported_block: &mut [u8]| {
        assert_eq!(reported_block.as_ptr() as usize, block_addr);
        assert_eq!(reported_block.len(), block_len);
        events.borrow_mut().push([3, token, code, memory_rva + 4]);
        register_result
    };
    let eax = match entry {
        Entry::ControlCreate => control::create_game_settings(create),
        Entry::ControlInitialize => control::initialize_settings(block, create, register),
        Entry::EffectCreate => effect::create_game_settings(create),
        Entry::EffectInitialize => {
            effect::initialize_settings(block, module, create, load, register)
        }
        Entry::EffectLoad => effect::load_settings_strings(block, module, &mut load),
        Entry::LodDistributionName => {
            effect::load_lod_distribution_name(block, module, id, &mut load)
        }
        Entry::HighQualityLodName => {
            effect::load_high_quality_lod_name(block, module, id, &mut load)
        }
    };
    record_events(header, &events.into_inner());
    eax
}

fn vector(
    entry: Entry,
    token: u32,
    register_result: u32,
    loads: &[(u32, u32)],
    lengths: [u8; 28],
) -> Vector {
    let (_, block_len) = entry.block_layout();
    let mut input = vec![0xa5; BLOCK_OFFSET + block_len + 4];
    set_word(&mut input, 0, MODULE);
    let direct_load = matches!(
        entry,
        Entry::LodDistributionName | Entry::HighQualityLodName
    );
    set_word(&mut input, 4, if direct_load { loads[0].0 } else { 0 });
    set_word(&mut input, 8, token);
    set_word(&mut input, 12, register_result);
    input[LENGTHS_OFFSET..EVENT_COUNT_OFFSET].copy_from_slice(&lengths);

    let mut output = input.clone();
    let mut events = Vec::new();
    match entry {
        Entry::ControlCreate
        | Entry::ControlInitialize
        | Entry::EffectCreate
        | Entry::EffectInitialize => {
            events.push([1, 0, 0, 0]);
        }
        _ => {}
    }
    let mut load_result = 0;
    for (&(resource_id, offset), len) in loads.iter().zip(lengths) {
        events.push([2, MODULE, resource_id, offset]);
        load_result = 0;
        if len != 255 {
            load_result = u32::from(len);
            let start = BLOCK_OFFSET + offset as usize;
            let end = start + usize::from(len);
            let content = (resource_id..).map(|value| (value % 255 + 1) as u8);
            for (byte, value) in output[start..end].iter_mut().zip(content) {
                *byte = value;
            }
            output[end] = 0;
        }
    }
    let eax = match entry {
        Entry::ControlCreate | Entry::EffectCreate => token,
        Entry::ControlInitialize => {
            events.push([3, token, 0x15, 0x42478]);
            register_result
        }
        Entry::EffectInitialize => {
            events.push([3, token, 0x14, 0x255d8]);
            register_result
        }
        _ => load_result,
    };
    record_events(&mut output, &events);
    Vector { input, output, eax }
}

fn vectors(entry: Entry) -> Vec<Vector> {
    match entry {
        Entry::ControlCreate | Entry::EffectCreate => [0, TOKEN]
            .into_iter()
            .map(|token| vector(entry, token, 0, &[], [255; 28]))
            .collect(),
        Entry::ControlInitialize => [0, 1, 127, 0xdeadbeef]
            .into_iter()
            .map(|result| vector(entry, TOKEN, result, &[], [255; 28]))
            .collect(),
        Entry::EffectInitialize | Entry::EffectLoad => {
            let mut mixed = std::array::from_fn(|index| ((index * 13 + 1) & 127) as u8);
            mixed[12] = 255;
            mixed[27] = 127;
            let mut last_fails = mixed;
            last_fails[27] = 255;
            // One successful empty resource distinguishes it from a failed load with EAX = 0.
            last_fails[0] = 0;
            [
                (0, RESOURCE_LENGTHS),
                (1, [255; 28]),
                (127, mixed),
                (0xdeadbeef, last_fails),
            ]
            .into_iter()
            .map(|(result, lengths)| vector(entry, TOKEN, result, &FULL_LOADS, lengths))
            .collect()
        }
        Entry::LodDistributionName | Entry::HighQualityLodName => {
            let offsets = match entry {
                Entry::LodDistributionName => [0x1094, 0x1114, 0x1194, 0x1214],
                _ => [0x12a4, 0x1324, 0x13a4, 0x1424],
            };
            let mut cases = Vec::new();
            for (group, offset) in offsets.into_iter().enumerate() {
                for low_byte in [0, 0xf0, 0xf1, 0xff] {
                    for len in [1, 255] {
                        let resource_id = ((group as u32) << 8) | low_byte;
                        let mut lengths = [255; 28];
                        lengths[0] = len;
                        cases.push(vector(entry, TOKEN, 0, &[(resource_id, offset)], lengths));
                    }
                }
            }
            cases
        }
    }
}

#[test]
fn settings_match_expected_eax_calls_and_memory() {
    for entry in [
        Entry::ControlCreate,
        Entry::ControlInitialize,
        Entry::EffectCreate,
        Entry::EffectInitialize,
        Entry::EffectLoad,
        Entry::LodDistributionName,
        Entry::HighQualityLodName,
    ] {
        for (index, case) in vectors(entry).into_iter().enumerate() {
            let mut packet = case.input;
            assert_eq!(
                invoke(entry, &mut packet),
                case.eax,
                "{entry:?}, vector {index}, EAX"
            );
            for (offset, (actual, expected)) in packet.into_iter().zip(case.output).enumerate() {
                assert_eq!(
                    actual, expected,
                    "{entry:?}, vector {index}, byte {offset:#x}"
                );
            }
        }
    }
}

fn compare_original(module: &str, abi: &str, entries: &[(Entry, u32)]) {
    for &(entry, rva) in entries {
        let (memory_rva, _) = entry.block_layout();
        let inputs: Vec<_> = vectors(entry).into_iter().map(|case| case.input).collect();
        oracle::compare_abi(module, rva, memory_rva, abi, &inputs, |packet| {
            invoke(entry, packet)
        });
    }
}

// SHA-256 bcb86318089028548a178b03a21accdce15df0cc85ddd91674cf3c2f55012c6e
#[test]
#[ignore = "requires the original 32-bit GOG Control.dll"]
fn settings_match_control_dll() {
    compare_original(
        "Control.dll",
        "controlsettings",
        &[
            (Entry::ControlCreate, 0x32d74),
            (Entry::ControlInitialize, 0x32260),
        ],
    );
}

// SHA-256 386a3e8db1ce23f61957825d633c7dae1ed40c25cab0cf10a534385fd7cee789
#[test]
#[ignore = "requires the original 32-bit GOG Effect.dll"]
fn settings_match_effect_dll() {
    compare_original(
        "Effect.dll",
        "effectsettings",
        &[
            (Entry::EffectCreate, 0x14816),
            (Entry::EffectInitialize, 0x14090),
            (Entry::EffectLoad, 0xe9c0),
            (Entry::LodDistributionName, 0xecc0),
            (Entry::HighQualityLodName, 0xecf0),
        ],
    );
}
