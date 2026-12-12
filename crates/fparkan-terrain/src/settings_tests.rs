use crate::settings::*;
use crate::settings_host::*;
use std::cell::RefCell;
use std::ffi::CStr;
use std::ptr;

const IMAGE_BASE: u32 = 0x1000_0000;
const SELF_VA: u32 = 0x1007_2c30;
const DESCRIPTOR_SIZE: usize = 36;
const SETTINGS_SIZE: usize = 184;
const SETTINGS_OFFSET: usize = 16;
const SETTINGS_PACKET_SIZE: usize = SETTINGS_OFFSET + SETTINGS_SIZE + 4;
const HOST_PACKET_SIZE: usize = 376;
const HOST_SETTINGS_OFFSET: usize = 136;
const HOST_NAME_OFFSET: usize = 324;
const EVENT_COUNT_OFFSET: usize = 32;
const EVENTS_OFFSET: usize = 36;

// GOG Terrain.dll, SHA-256 af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
// FNV-1a по всем выходным пакетам данного RVA, после каждого пакета идут 4 байта EAX (LE).
const SAVED_VECTORS: [(u32, u64); 18] = [
    (0x37f60, 0x49f7_44ec_3d0e_2d99),
    (0x382d0, 0x426a_bc10_c945_6b51),
    (0x38320, 0xfdb1_c16f_b869_4b69),
    (0x383e0, 0x7c51_ade0_93a3_2e89),
    (0x38620, 0x1a0c_cefe_fc98_b31d),
    (0x38640, 0xf627_7071_3d86_4ec6),
    (0x38670, 0xeab0_0afc_b085_0199),
    (0x38690, 0x4634_6412_11cf_a301),
    (0x386b0, 0x8ca1_9053_5ba9_087b),
    (0x386e0, 0x8965_98fc_9b5b_406d),
    (0x38700, 0xcd7b_5af7_25fa_a009),
    (0x38890, 0x2b5c_2d33_88d8_6c6d),
    (0x38960, 0x55f7_d411_76fd_7ac5),
    (0x38970, 0x764f_8ffd_4a92_20dd),
    (0x54848, 0xf67b_522f_3169_faaf),
    (0x54872, 0x45bd_a39c_2f59_f5d3),
    (0x54890, 0x2ba0_1c01_7d0d_461f),
    (0x55270, 0xf52e_dfe1_0a09_55d5),
];

fn read_word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn write_word(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn read_descriptor(bytes: &[u8]) -> Descriptor {
    Descriptor {
        name: bytes[..20].try_into().unwrap(),
        kind: read_word(bytes, 20),
        low: read_word(bytes, 24),
        high: read_word(bytes, 28),
        flags: read_word(bytes, 32),
    }
}

fn write_descriptor(bytes: &mut [u8], row: &Descriptor) {
    bytes[..20].copy_from_slice(&row.name);
    write_word(bytes, 20, row.kind);
    write_word(bytes, 24, row.low);
    write_word(bytes, 28, row.high);
    write_word(bytes, 32, row.flags);
}

fn read_settings(bytes: &[u8]) -> Settings {
    Settings {
        vtable: read_word(bytes, 0),
        values: std::array::from_fn(|i| read_word(bytes, 4 + i * 4)),
        enabled: bytes[148..].try_into().unwrap(),
    }
}

fn write_settings(bytes: &mut [u8], settings: &Settings) {
    write_word(bytes, 0, settings.vtable);
    for (i, &value) in settings.values.iter().enumerate() {
        write_word(bytes, 4 + i * 4, value);
    }
    bytes[148..].copy_from_slice(&settings.enabled);
}

fn patterned_bytes(len: usize, pattern: usize) -> Vec<u8> {
    (0..len)
        .map(|i| match pattern {
            0 => 0,
            1 => 0xff,
            2 => (17 + 73 * i) as u8,
            3 => (165 + 3 * i) as u8,
            _ => unreachable!(),
        })
        .collect()
}

fn inputs_for(rva: u32) -> Vec<Vec<u8>> {
    let indices: Vec<u32> = match rva {
        0x37f60 | 0x382d0 | 0x38320 => Vec::new(),
        0x383e0 | 0x386b0 | 0x54848 | 0x54872 | 0x54890 => return host_inputs_for(rva),
        0x38700 | 0x38960 | 0x55270 => vec![0],
        0x38890 => vec![1, 2, 3, 0, 4, u32::MAX, 65537],
        0x38970 => vec![0, 7, 1, u32::MAX, 65543],
        _ => (0..36).chain([0xffff_0000, 0xffff_0023, 65543]).collect(),
    };

    let mut inputs = Vec::new();
    for (pattern, name) in [c"", c"Z", c"1234567890123456789", c"UV"]
        .into_iter()
        .enumerate()
    {
        match rva {
            0x37f60 => inputs.push(patterned_bytes(36 * DESCRIPTOR_SIZE, pattern)),
            0x382d0 | 0x38320 => {
                let mut packet = patterned_bytes(2 * DESCRIPTOR_SIZE, pattern);
                let name = name.to_bytes_with_nul();
                packet[16..16 + name.len()].copy_from_slice(name);
                inputs.push(packet);
            }
            _ => {
                for &index in &indices {
                    let mut packet = patterned_bytes(SETTINGS_PACKET_SIZE, pattern);
                    write_word(&mut packet, 0, index);
                    inputs.push(packet);
                }
            }
        }
    }
    inputs
}

fn host_inputs_for(rva: u32) -> Vec<Vec<u8>> {
    let mut inputs = Vec::new();
    for pattern in [2, 3] {
        let registered = if pattern == 2 { 0 } else { 0xdead_beef };
        for j in 0..5 {
            let renderer = if j == 0 { 0 } else { 0x1234_5678 };
            let cap6 = if j == 2 || j == 4 { 0x8000_0000 } else { 0 };
            let cap10 = if j >= 3 { 7 } else { 0 };
            let manager = if j != 0 || rva == 0x383e0 {
                0x7654_3210
            } else {
                0
            };
            let index = [0, 35, 65543, u32::MAX, 42][j];
            let length = [0, 1, 49, 255, 255][j];
            let mut packet = patterned_bytes(HOST_PACKET_SIZE, pattern);
            let words = [
                renderer,
                cap6,
                cap10,
                manager,
                registered,
                0x5678_1234,
                index,
                length,
            ];
            for (i, word) in words.into_iter().enumerate() {
                write_word(&mut packet, i * 4, word);
            }
            inputs.push(packet);
        }
    }
    inputs
}

fn run_packet(rva: u32, packet: &mut [u8]) -> u32 {
    match rva {
        0x37f60 => {
            let mut chunks = packet.chunks_exact(DESCRIPTOR_SIZE);
            let mut rows = std::array::from_fn(|_| read_descriptor(chunks.next().unwrap()));
            let last = ptr::from_ref(&rows[35]);
            assert!(ptr::eq(init_descriptors(&mut rows), last));
            for (bytes, row) in packet.chunks_exact_mut(DESCRIPTOR_SIZE).zip(&rows) {
                write_descriptor(bytes, row);
            }
            0x1007_2c0c
        }
        0x382d0 | 0x38320 => {
            let kind = read_word(packet, 0);
            let low = read_word(packet, 4);
            let high = read_word(packet, 8);
            let flags = read_word(packet, 12);
            let name = CStr::from_bytes_until_nul(&packet[16..DESCRIPTOR_SIZE]).unwrap();
            let mut row = read_descriptor(&packet[DESCRIPTOR_SIZE..]);
            let address = ptr::from_ref(&row);
            let result = if rva == 0x382d0 {
                init_flag(&mut row, name, kind, flags)
            } else {
                init_range(&mut row, name, kind, low, high, flags)
            };
            assert!(ptr::eq(result, address));
            write_descriptor(&mut packet[DESCRIPTOR_SIZE..], &row);
            DESCRIPTOR_SIZE as u32
        }
        0x383e0 | 0x386b0 | 0x54848 | 0x54872 | 0x54890 => run_host_packet(rva, packet),
        _ => run_method_packet(rva, packet),
    }
}

fn run_method_packet(rva: u32, packet: &mut [u8]) -> u32 {
    let index = read_word(packet, 0);
    let value = read_word(packet, 4);
    let mut out = read_word(packet, 8);
    let range = SETTINGS_OFFSET..SETTINGS_OFFSET + SETTINGS_SIZE;
    let mut settings = read_settings(&packet[range.clone()]);
    let result = match rva {
        0x38620 => set_value(&mut settings, index, value),
        0x38640 => get_value(&settings, index, &mut out),
        0x38670 | 0x38690 | 0x386e0 => {
            let mut rows = [read_descriptor(&[0; DESCRIPTOR_SIZE]); 36];
            init_descriptors(&mut rows);
            match rva {
                0x38670 => get_low(&rows, index, &mut out),
                0x38690 => get_high(&rows, index, &mut out),
                0x386e0 => get_kind(&rows, index),
                _ => unreachable!(),
            }
        }
        0x38700 => defaults(&mut settings),
        0x38890 => apply_preset(&mut settings, index, SELF_VA),
        0x38960 => count(),
        0x38970 => query_interface(SELF_VA, index, &mut out),
        0x55270 => release(),
        _ => unreachable!(),
    };
    write_settings(&mut packet[range], &settings);
    write_word(packet, 8, out);
    result
}

fn run_host_packet(rva: u32, packet: &mut [u8]) -> u32 {
    let renderer = read_word(packet, 0);
    let cap6 = read_word(packet, 4);
    let cap10 = read_word(packet, 8);
    let manager = read_word(packet, 12);
    let registered = read_word(packet, 16);
    let instance = read_word(packet, 20);
    let index = read_word(packet, 24);
    let length = read_word(packet, 28) as usize;

    let events = RefCell::new(Vec::new());
    let log = |event| events.borrow_mut().push(event);
    let get = || {
        log([1, 0, 0, 0]);
        renderer
    };
    let message = |va: u32| log([4, va.wrapping_sub(IMAGE_BASE), 0, 0]);
    let create = || {
        log([5, 0, 0, 0]);
        manager
    };
    let result = match rva {
        0x383e0 => {
            let range = HOST_SETTINGS_OFFSET..HOST_SETTINGS_OFFSET + SETTINGS_SIZE;
            let mut settings = read_settings(&packet[range.clone()]);
            let address = ptr::from_ref(&settings);
            let eax = initialize_settings(
                &mut settings,
                IMAGE_BASE,
                get,
                |renderer, id| {
                    log([2, renderer, id, 0]);
                    match id {
                        6 => cap6,
                        10 => cap10,
                        _ => panic!("capability id {id}"),
                    }
                },
                |renderer| {
                    log([3, renderer, 0, 0]);
                    0
                },
                message,
                create,
                |manager, code, block| {
                    assert!(ptr::eq(block, address));
                    log([6, manager, code, SELF_VA - IMAGE_BASE]);
                    registered
                },
            );
            write_settings(&mut packet[range], &settings);
            eax
        }
        0x386b0 => {
            let buffer = (&mut packet[HOST_NAME_OFFSET..HOST_NAME_OFFSET + 50])
                .try_into()
                .unwrap();
            load_name(
                instance,
                index,
                IMAGE_BASE,
                buffer,
                |instance, id, bytes, capacity| {
                    log([7, instance, id, capacity as u32]);
                    if length == 255 {
                        return 0;
                    }
                    for (i, byte) in bytes[..length].iter_mut().enumerate() {
                        *byte = (1 + (id + i as u32) % 255) as u8;
                    }
                    bytes[length] = 0;
                    length as i32
                },
            )
        }
        0x54848 => get_renderer(get),
        0x54872 => {
            message_box(0x1006_ccb4, message);
            0
        }
        0x54890 => create_game_settings(create),
        _ => unreachable!(),
    };

    let events = events.into_inner();
    assert!(events.len() <= 6);
    write_word(packet, EVENT_COUNT_OFFSET, events.len() as u32);
    for (i, event) in events.into_iter().enumerate() {
        for (j, word) in event.into_iter().enumerate() {
            write_word(packet, EVENTS_OFFSET + i * 16 + j * 4, word);
        }
    }
    result
}

#[test]
fn settings_match_saved_gog_vectors() {
    assert_eq!(std::mem::size_of::<Descriptor>(), DESCRIPTOR_SIZE);
    assert_eq!(std::mem::size_of::<Settings>(), SETTINGS_SIZE);
    for (rva, expected) in SAVED_VECTORS {
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        for mut packet in inputs_for(rva) {
            let eax = run_packet(rva, &mut packet);
            for byte in packet.into_iter().chain(eax.to_le_bytes()) {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
            }
        }
        assert_eq!(hash, expected, "Terrain.dll RVA {rva:#x}");
    }
}

#[test]
fn descriptor_names_keep_tail_bytes_and_ranges_keep_order() {
    let mut rows = [read_descriptor(&[0xff; DESCRIPTOR_SIZE]); 36];
    init_descriptors(&mut rows);
    assert_eq!(&rows[0].name[..11], b"ForceSWFog\0");
    assert_eq!(&rows[0].name[11..], &[0xff; 9]);
    assert_eq!(&rows[35].name[..13], b"EMBMBumpMove\0");
    assert_eq!(&rows[35].name[13..], &[0xff; 7]);

    let mut out = u32::MAX;
    assert_eq!(get_kind(&rows, 11), 1);
    assert_eq!(get_low(&rows, 0xffff_000b, &mut out), 99);
    assert_eq!(out, 3);
    assert_eq!(get_high(&rows, 11, &mut out), 99);
    assert_eq!(out, 0);
}

#[test]
fn value_indices_use_low_word_and_interface_ids_use_full_word() {
    let mut packet = patterned_bytes(SETTINGS_PACKET_SIZE, 2);
    write_word(&mut packet, 0, 0x0001_0007);
    assert_eq!(run_packet(0x38640, &mut packet), 0xd4);
    assert_eq!(read_word(&packet, 8), 0x9c53_0ac1);
    assert_eq!(run_packet(0x38970, &mut packet), 0);
    assert_eq!(read_word(&packet, 8), 0x9c53_0ac1);
    write_word(&mut packet, 0, 7);
    assert_eq!(run_packet(0x38970, &mut packet), 1);
    assert_eq!(read_word(&packet, 8), SELF_VA);
}

#[test]
fn presets_preserve_enabled_and_preset_three_keeps_robot_shadow_settings() {
    let mut settings = Settings {
        vtable: 0x1234_5678,
        values: [u32::MAX; 36],
        enabled: std::array::from_fn(|i| i as u8),
    };
    let enabled = settings.enabled;

    assert_eq!(apply_preset(&mut settings, 2, SELF_VA), SELF_VA);
    assert_eq!(settings.values[10..14], [0x3f00_0000, 1, 2, 0]);
    assert_eq!(apply_preset(&mut settings, 3, SELF_VA), SELF_VA);
    assert_eq!(settings.values[7], 0x3f00_0000);
    assert_eq!(settings.values[10..14], [0x3f00_0000, 1, 2, 0]);
    assert_eq!(apply_preset(&mut settings, 1, SELF_VA), SELF_VA);
    assert_eq!(settings.values[10..14], [0x3f80_0000, 1, 1, 1]);
    assert_eq!(settings.enabled, enabled);
    assert_eq!(settings.vtable, 0x1234_5678);
}

#[test]
fn initialization_registers_without_renderer_and_checks_full_capability_result() {
    let range = HOST_SETTINGS_OFFSET..HOST_SETTINGS_OFFSET + SETTINGS_SIZE;
    let mut inputs = host_inputs_for(0x383e0).into_iter().skip(5);
    let mut no_renderer = inputs.next().unwrap();
    let before = read_settings(&no_renderer[range.clone()]);
    assert_eq!(run_packet(0x383e0, &mut no_renderer), 0xdead_beef);
    assert_eq!(read_settings(&no_renderer[range.clone()]), before);
    assert_eq!(read_word(&no_renderer, EVENT_COUNT_OFFSET), 4);
    for (i, kind) in [1, 4, 5, 6].into_iter().enumerate() {
        assert_eq!(read_word(&no_renderer, EVENTS_OFFSET + i * 16), kind);
    }

    let mut capability_six_has_high_bit = inputs.nth(1).unwrap();
    let mut expected = read_settings(&capability_six_has_high_bit[range.clone()]);
    expected.values[30] = 0;
    expected.enabled[30] = 0;
    assert_eq!(
        run_packet(0x383e0, &mut capability_six_has_high_bit),
        0xdead_beef
    );
    assert_eq!(read_settings(&capability_six_has_high_bit[range]), expected);
    assert_eq!(
        read_word(&capability_six_has_high_bit, EVENT_COUNT_OFFSET),
        6
    );
    for (i, kind) in [1, 2, 2, 3, 5, 6].into_iter().enumerate() {
        assert_eq!(
            read_word(&capability_six_has_high_bit, EVENTS_OFFSET + i * 16),
            kind
        );
    }
}

#[test]
fn name_loader_truncates_resource_id_and_preserves_buffer_on_failure() {
    let range = HOST_NAME_OFFSET..HOST_NAME_OFFSET + 50;
    let mut inputs = host_inputs_for(0x386b0).into_iter().skip(2);
    let mut longest_name = inputs.next().unwrap();
    assert_eq!(run_packet(0x386b0, &mut longest_name), 0x1007_26c8);
    assert_eq!(read_word(&longest_name, EVENTS_OFFSET + 8), 7);
    assert_eq!(
        &longest_name[range.start..range.end - 1],
        &(8..57).collect::<Vec<_>>()
    );
    assert_eq!(longest_name[range.end - 1], 0);

    let mut missing_name = inputs.next().unwrap();
    let before = missing_name[range.clone()].to_vec();
    assert_eq!(run_packet(0x386b0, &mut missing_name), 0x1007_26c8);
    assert_eq!(read_word(&missing_name, EVENTS_OFFSET + 8), 65535);
    assert_eq!(&missing_name[range], before);
}

#[test]
#[ignore = "requires GOG Terrain.dll"]
fn settings_match_live_gog_dll() {
    for (rva, _) in SAVED_VECTORS {
        let inputs = inputs_for(rva);
        crate::oracle::compare_abi(
            "Terrain.dll",
            rva,
            0x72720,
            "terrainsettings",
            &inputs,
            |packet| run_packet(rva, packet),
        );
    }
}
