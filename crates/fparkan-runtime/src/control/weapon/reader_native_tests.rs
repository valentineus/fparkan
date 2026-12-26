use super::{finish_weapon_record_read, WeaponModeFields};
use crate::{oracle, property, tests::synthetic_effective_control_device};
use fparkan_x87::X87Stack;
use proptest::prelude::*;
use std::path::PathBuf;
use std::process::Command;

const REQUEST_BYTES: usize = 108;
const REPLY_BYTES: usize = 128;

fn push_words(packet: &mut Vec<u8>, words: &[u32]) {
    for word in words {
        packet.extend(word.to_le_bytes());
    }
}

fn push_registers(packet: &mut Vec<u8>, stack: &X87Stack) {
    for register in &stack.st {
        packet.extend(register);
    }
}

fn encode(
    (charge, ammunition, prior_rows, added_rows, occupied, sticky, current_tag): (
        u32,
        u32,
        u32,
        u32,
        u8,
        u16,
        u32,
    ),
) -> Vec<u8> {
    let mut stack = X87Stack::EMPTY;
    for index in 0..occupied {
        stack.fild_m32(i32::from(index) + 1);
    }
    stack.status |= sticky & 0x473f;
    let mut packet = Vec::with_capacity(REQUEST_BYTES + REPLY_BYTES);
    push_words(
        &mut packet,
        &[
            charge,
            ammunition,
            prior_rows,
            added_rows,
            u32::from(stack.status),
            u32::from(stack.tags),
            current_tag,
        ],
    );
    push_registers(&mut packet, &stack);
    assert_eq!(packet.len(), REQUEST_BYTES);
    packet.resize(REQUEST_BYTES + REPLY_BYTES, 0);
    packet
}

fn execute(packet: &mut [u8]) -> u32 {
    let (input, output) = packet.split_at_mut(REQUEST_BYTES);
    let get =
        |index: usize| u32::from_le_bytes(input[index * 4..index * 4 + 4].try_into().unwrap());
    let mut stack = X87Stack::EMPTY;
    stack.status = get(4) as u16;
    stack.tags = get(5) as u16;
    for (register, bytes) in stack.st.iter_mut().zip(input[28..].chunks_exact(10)) {
        register.copy_from_slice(bytes);
    }

    let mut device = synthetic_effective_control_device(2, get(6), get(1), None, None);
    device.native_word_50_bits = Some(0x100);
    device.coefficient_bits.as_mut().unwrap()[1] = get(0);
    device.weapon_charge_bits = Some(0x3fa0_0000);
    device.weapon_rounds = Some(4);
    let mode_fields = WeaponModeFields {
        flags: 0x0001_0000,
        activation_state: 3,
        prime_value_bits: 0,
        step_word: 0x1357_9bdf,
    };
    let prior_rows = get(2) as usize;
    let total_rows = prior_rows + get(3) as usize;
    let mut maps = vec![0xff00_0000; prior_rows];
    let ammunition = finish_weapon_record_read(&mut device, total_rows, &mut maps, &mut stack)
        .expect("prepared factory-2 fields");
    assert_eq!(device.weapon_rounds, u32::try_from(ammunition).ok());

    let mut reply = Vec::with_capacity(REPLY_BYTES);
    push_words(
        &mut reply,
        &[
            device.weapon_charge_bits.unwrap(),
            ammunition as u32,
            device.native_word_50_bits.unwrap(),
            mode_fields.flags,
            mode_fields.activation_state,
            mode_fields.prime_value_bits,
            mode_fields.step_word,
            maps.len() as u32,
            u32::from(maps.iter().all(|&state| state == 0)),
            u32::from(stack.status),
            u32::from(stack.tags),
            1,
        ],
    );
    push_registers(&mut reply, &stack);
    output.copy_from_slice(&reply);
    0
}

fn oracle_results(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_WEAPON_READER_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control_weapon_reader.exe")
        });
    let dll = std::env::var_os("FPARKAN_ORIGINAL_CONTROL_DLL")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy\Control.dll".into());
    let mut command = Command::new(exe);
    command.arg(dll).arg("--batch");
    oracle::standalone_results(command, REQUEST_BYTES, REPLY_BYTES, inputs)
}

#[test]
#[ignore = "requires target/oracle/control_weapon_reader.exe and the original 32-bit GOG Control.dll"]
fn native_weapon_reader_matches_prepared_numeric_state_and_x87() {
    let special = vec![
        0,
        0x8000_0000,
        1,
        0x8000_0001,
        0x007f_ffff,
        0x0080_0000,
        0x3eff_ffff,
        0x3f00_0000,
        0x3f00_0001,
        0xbf80_0000,
        0x4020_0000,
        0x405f_ffff,
        0x4060_0000,
        0x4eff_ffff,
        0x4f00_0000,
        0xcf00_0000,
        0xcf00_0001,
        0x7f80_0000,
        0xff80_0000,
        0x7fc0_1234,
        0x7f80_1234,
        0xff80_1234,
    ];
    let raw_float = || prop_oneof![2 => any::<u32>(), 3 => prop::sample::select(special.clone())];
    let strategy = (
        raw_float(),
        raw_float(),
        0u32..=4,
        0u32..=4,
        0u8..=6,
        any::<u16>(),
        prop_oneof![Just(2u32), Just(19u32)],
    );
    property::compare(
        "Control.dll RVA 0x29650",
        property::seed(0x29650),
        512,
        strategy,
        encode,
        oracle_results,
        execute,
    );
}
