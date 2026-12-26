use super::PairModeFields;
use crate::{oracle, property, tests::synthetic_effective_control_device};
use proptest::prelude::*;
use std::path::PathBuf;
use std::process::Command;

const IMAGE_BYTES: usize = 0xa4 + 16;
const MAX_STEPS: usize = 6;
const REQUEST_BYTES: usize = IMAGE_BYTES + 4 + MAX_STEPS * 4;
const STEP_BYTES: usize = IMAGE_BYTES + 4;
const REPLY_BYTES: usize = MAX_STEPS * STEP_BYTES;
const VTABLE_RVA: u32 = 0x3c448;

#[derive(Clone, Debug)]
struct Scenario {
    pattern: u32,
    mode: u32,
    flags: u32,
    activation: u32,
    step: u32,
    requests: Vec<u32>,
}

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn store(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn encode(scenario: Scenario) -> Vec<u8> {
    assert!((1..=MAX_STEPS).contains(&scenario.requests.len()));
    let mut packet = vec![0; REQUEST_BYTES + REPLY_BYTES];
    for (index, byte) in packet[..IMAGE_BYTES].iter_mut().enumerate() {
        *byte = scenario
            .pattern
            .wrapping_add((index as u32).wrapping_mul(0x9e37_79b9))
            .rotate_left((index % 32) as u32) as u8;
    }
    store(&mut packet, 0, VTABLE_RVA);
    store(&mut packet, 0x34, scenario.flags);
    store(&mut packet, 0x50, scenario.mode);
    store(&mut packet, 0x9c, scenario.activation);
    store(&mut packet, 0xa0, scenario.step);
    store(&mut packet, IMAGE_BYTES, scenario.requests.len() as u32);
    for (index, request) in scenario.requests.into_iter().enumerate() {
        store(&mut packet, IMAGE_BYTES + 4 + index * 4, request);
    }
    packet
}

fn execute(packet: &mut [u8]) -> u32 {
    let (input, output) = packet.split_at_mut(REQUEST_BYTES);
    let mut image = input[..IMAGE_BYTES].to_vec();
    assert_eq!(word(&image, 0), VTABLE_RVA);
    let count = word(input, IMAGE_BYTES) as usize;
    assert!((1..=MAX_STEPS).contains(&count));
    let mut device = synthetic_effective_control_device(24, 19, 0, None, None);
    device.native_word_50_bits = Some(word(&image, 0x50));
    let original_device = device.clone();
    let mut fields = PairModeFields {
        flags: word(&image, 0x34),
        activation_state: word(&image, 0x9c),
        step_word: word(&image, 0xa0),
    };
    output.fill(0);
    for index in 0..count {
        let request = word(input, IMAGE_BYTES + 4 + index * 4);
        let eax = fields
            .set_mode_raw(&mut device.native_word_50_bits, request)
            .unwrap();
        let mut expected_device = original_device.clone();
        expected_device.native_word_50_bits = device.native_word_50_bits;
        assert_eq!(device, expected_device, "unrelated device fields changed");
        store(&mut image, 0x34, fields.flags);
        store(&mut image, 0x50, device.native_word_50_bits.unwrap());
        store(&mut image, 0x9c, fields.activation_state);
        store(&mut image, 0xa0, fields.step_word);
        let start = index * STEP_BYTES;
        output[start..start + IMAGE_BYTES].copy_from_slice(&image);
        store(output, start + IMAGE_BYTES, eax);
    }
    0
}

fn oracle_results(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_WEAPON_PAIR_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control_weapon_pair.exe")
        });
    let dll = std::env::var_os("FPARKAN_ORIGINAL_CONTROL_DLL")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy\Control.dll".into());
    let mut command = Command::new(exe);
    command.arg(dll).arg("--batch");
    oracle::standalone_results(command, REQUEST_BYTES, REPLY_BYTES, inputs)
}

fn mode() -> impl Strategy<Value = u32> {
    prop_oneof![
        3 => prop::sample::select(vec![0, 1, 2, 0x21, 0x1000, 0x7fff_ffff, 0x8000_0000, u32::MAX]),
        1 => any::<u32>(),
    ]
}

#[test]
#[ignore = "requires target/oracle/control_weapon_pair.exe and the original 32-bit GOG Control.dll"]
fn native_pair_mode_branch_vectors() {
    let scenarios = [
        (1, 0x8020_0084, vec![1, 2, 2, 0x21, 0x1000, 0]),
        (2, 0x0001_0000, vec![2, 2, 1, 1, 0x21]),
        (0x21, 0xffff_ffff, vec![0x21, 0, 0x1000, u32::MAX]),
        (0, 0, vec![0, 0, 0x8000_0000, 0x7fff_ffff, 0]),
        (u32::MAX, 0x1234_5678, vec![u32::MAX, 0, u32::MAX]),
    ];
    let inputs: Vec<_> = scenarios
        .into_iter()
        .enumerate()
        .map(|(index, (mode, flags, requests))| {
            encode(Scenario {
                pattern: index as u32 ^ 0x8123_4567,
                mode,
                flags,
                activation: 0x1357_9bdf,
                step: 0x2468_ace0,
                requests,
            })
        })
        .collect();
    let results = oracle_results(&inputs);
    for (input, (eax, expected)) in inputs.iter().zip(results) {
        let mut actual = input.clone();
        assert_eq!(execute(&mut actual), eax);
        assert_eq!(actual, expected);
    }
}

#[test]
#[ignore = "requires target/oracle/control_weapon_pair.exe and the original 32-bit GOG Control.dll"]
fn native_pair_mode_matches_full_image_and_guard() {
    let flags = prop_oneof![
        2 => prop::sample::select(vec![0, 0x10000, 0xffff_ffff, 0xfffe_ffff]),
        2 => any::<u32>(),
    ];
    let strategy = (
        any::<u32>(),
        mode(),
        flags,
        any::<u32>(),
        any::<u32>(),
        prop::collection::vec(mode(), 1..=MAX_STEPS),
        any::<bool>(),
    )
        .prop_map(
            |(pattern, mode, flags, activation, step, mut requests, repeat)| {
                if repeat {
                    requests[0] = mode;
                    if requests.len() > 1 {
                        requests[1] = mode;
                    }
                }
                if requests.len() > 3 {
                    requests[3] = requests[2];
                }
                Scenario {
                    pattern,
                    mode,
                    flags,
                    activation,
                    step,
                    requests,
                }
            },
        );
    property::compare(
        "Control.dll RVA 0x21090",
        property::seed(0x21090),
        512,
        strategy,
        encode,
        oracle_results,
        execute,
    );
}
