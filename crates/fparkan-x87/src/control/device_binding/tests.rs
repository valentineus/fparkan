use super::bind_device_21990;
use crate::oracle;
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST: usize = 21 * 4;
const RESPONSE: usize = 20 * 4;

fn words(bytes: &[u8]) -> [u32; 21] {
    std::array::from_fn(|i| u32::from_le_bytes(bytes[4 * i..4 * i + 4].try_into().unwrap()))
}

fn run(packet: &mut [u8]) -> u32 {
    let input = words(&packet[..REQUEST]);
    let mut device: [u32; 18] = input[..18].try_into().unwrap();
    let (eax, edx) = bind_device_21990(&mut device, input[18], input[19], input[20]);
    let output = &mut packet[REQUEST..];
    for (slot, value) in output
        .chunks_exact_mut(4)
        .zip([eax, edx].into_iter().chain(device))
    {
        slot.copy_from_slice(&value.to_le_bytes());
    }
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/control-device-binding.exe");
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("Control.dll"));
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn stores_owner_links_in_native_order() {
    let mut receiver = [0xa5a5_a5a5; 18];
    let result = bind_device_21990(&mut receiver, 0, 0x1234_5678, u32::MAX);
    let mut expected = [0xa5a5_a5a5; 18];
    expected[15] = 0;
    expected[17] = 0x1234_5678;
    expected[16] = u32::MAX;
    assert_eq!(receiver, expected);
    assert_eq!(result, (u32::MAX, 0x1234_5678));
}

#[test]
#[ignore = "requires the x86 control-device-binding.exe and GOG Control.dll"]
fn device_links_match_original() {
    for seed in [crate::property::seed(0x21990), 1, u64::MAX] {
        crate::property::compare(
            "Control.dll RVA 0x21990",
            seed,
            1024,
            (
                proptest::array::uniform18(any::<u32>()),
                proptest::array::uniform3(any::<u32>()),
            ),
            |(receiver, links)| {
                let mut packet = vec![0; REQUEST + RESPONSE];
                for (slot, value) in packet[..REQUEST]
                    .chunks_exact_mut(4)
                    .zip(receiver.into_iter().chain(links))
                {
                    slot.copy_from_slice(&value.to_le_bytes());
                }
                packet
            },
            original,
            run,
        );
    }
}
