use super::*;
use crate::oracle;
use proptest::prelude::*;
use std::cell::RefCell;
use std::path::PathBuf;
use std::process::Command;

const REQUEST: usize = 6 * 4;
const RESPONSE: usize = 8 * 4;

fn packet(words: [u32; 6]) -> Vec<u8> {
    let mut packet = Vec::with_capacity(REQUEST + RESPONSE);
    for word in words {
        packet.extend_from_slice(&word.to_le_bytes());
    }
    packet.resize(REQUEST + RESPONSE, 0);
    packet
}

fn run(packet: &mut [u8]) -> u32 {
    assert_eq!(packet.len(), REQUEST + RESPONSE);
    let words: [u32; 6] =
        std::array::from_fn(|i| u32::from_le_bytes(packet[i * 4..i * 4 + 4].try_into().unwrap()));
    let events = RefCell::new(Vec::new());
    let eax = load_building_32490(
        words[2..].try_into().unwrap(),
        |size, site| {
            assert_eq!(site, 0x32495);
            events.borrow_mut().push((size, 0, [0; 4]));
            words[0]
        },
        |allocation, args, site| {
            assert_eq!(site, 0x324b7);
            events.borrow_mut().push((0, allocation, args));
            words[1]
        },
    );
    let events = events.into_inner();
    assert!((1..=2).contains(&events.len()));
    let mut response = [0; 8];
    response[0] = eax;
    response[1] = events.len() as u32;
    response[2] = events[0].0;
    if let Some((_, allocation, args)) = events.get(1) {
        response[3] = *allocation;
        response[4..].copy_from_slice(args);
    }
    for (i, word) in response.into_iter().enumerate() {
        packet[REQUEST + i * 4..REQUEST + i * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let exe = std::env::var_os("FPARKAN_TERRAIN_BUILDING_LOAD_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/terrain-building-load.exe")
        });
    let mut command = Command::new(exe);
    command.arg(root.join("Terrain.dll")).arg("--stdio");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn allocation_and_constructor_results_control_the_scene() {
    let args = [0, u32::MAX, 0x8000_0000, 0x1234_5678];
    for (allocation, constructor, result, calls) in [
        (0, 0x1000, 0, 1),
        (0x1234, 0, 0, 2),
        (0x1234, 0x5678, 0x5680, 2),
        (0x1234, 0xffff_fff8, 0, 2),
        (0x1234, 0xffff_fffc, 4, 2),
    ] {
        let mut p = packet([allocation, constructor, args[0], args[1], args[2], args[3]]);
        run(&mut p);
        let output: [u32; 8] = std::array::from_fn(|i| {
            u32::from_le_bytes(p[REQUEST + i * 4..REQUEST + i * 4 + 4].try_into().unwrap())
        });
        assert_eq!((output[0], output[1], output[2]), (result, calls, 0x118));
        assert_eq!(output[3], if calls == 2 { allocation } else { 0 });
        assert_eq!(&output[4..], if calls == 2 { &args } else { &[0; 4] });
    }
}

#[test]
#[ignore = "requires GOG Terrain.dll and the x86 loader oracle"]
fn fixed_vectors_match_original() {
    let mut inputs = Vec::new();
    for allocation in [0, 1, 0x1234_0000, u32::MAX] {
        for result in [0, 1, 0xffff_fff7, 0xffff_fff8, 0xffff_fffc, u32::MAX] {
            inputs.push(packet([allocation, result, 0, 1, 0x8000_0000, u32::MAX]));
        }
    }
    for (mut input, (eax, expected)) in inputs.iter().cloned().zip(original(&inputs)) {
        assert_eq!(run(&mut input), eax);
        assert_eq!(input, expected);
    }
}

#[test]
#[ignore = "requires GOG Terrain.dll and the x86 loader oracle"]
fn generated_vectors_match_original() {
    let word = prop_oneof![Just(0), Just(0xffff_fff8), Just(u32::MAX), any::<u32>()];
    property::compare(
        "Terrain.dll RVA 0x32490",
        property::seed(0x32490),
        1024,
        (word.clone(), word, prop::array::uniform4(any::<u32>())),
        |(allocation, result, args)| {
            packet([allocation, result, args[0], args[1], args[2], args[3]])
        },
        original,
        run,
    );
}
