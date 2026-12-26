use super::WeaponModeFields;
use crate::{
    append_effective_control_device, apply_effective_control_override, oracle, property,
    tests::{synthetic_component_control, synthetic_control_record},
};
use fparkan_assets::PreparedControlEffectSection;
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

    let record = |tag, key, ammo, charge, first, count| {
        let mut row = synthetic_control_record(tag, key, ammo, None);
        row.fixed_words[0] = tag;
        row.fixed_words[12] = charge;
        row.fixed_words[43] = count;
        row.values.extend(first..first + count);
        synthetic_component_control(
            0,
            vec![row],
            PreparedControlEffectSection::Parsed(Vec::new()),
        )
    };
    let source = record(2, 3, 0x4060_0000, 0x3fa0_0000, 0u32, get(2));
    let into = record(get(6), 0, get(1), get(0), 4, get(3));
    let mut devices = Vec::new();
    // Like the fixture, install the packet's x87 state only at the INTO boundary.
    let mut initial = X87Stack::EMPTY;
    append_effective_control_device(
        &mut devices,
        0,
        3,
        0,
        0,
        &source,
        &source.typed_records[0],
        &mut crate::control::timeline::isolated_reader(&mut initial),
    )
    .unwrap();
    let [device] = devices.as_mut_slice() else {
        panic!("expected one physical weapon")
    };
    let mut mode_fields = WeaponModeFields {
        flags: 0,
        activation_state: 2,
        prime_value_bits: 0,
        step_word: 0,
    };
    mode_fields.set_mode(device, 0x100).unwrap();
    mode_fields.step_word = 0x1357_9bdf;
    for (index, state) in device
        .factory2_weapon
        .as_mut()
        .unwrap()
        .row_states
        .iter_mut()
        .enumerate()
    {
        *state = 0xff00_0000 | index as u32;
    }
    apply_effective_control_override(
        device,
        None,
        &into.typed_records[0],
        1,
        0,
        &into,
        &mut crate::control::timeline::isolated_reader(&mut stack),
    )
    .unwrap();
    let readout = device.factory2_weapon.as_ref().unwrap();
    let maps = &readout.row_states;
    let ammunition = readout.rounds;
    let route_ok = device.factory_tag == 2
        && device.key == 3
        && device.component_id == 0
        && device.multiplier_bits == Some(0x3f80_0000)
        && device.descriptor == into.typed_records[0]
        && device.factory_provenance.unit_component_index == 0
        && device.descriptor_provenance.unit_component_index == 1;
    assert_eq!(device.weapon_rounds(), u32::try_from(ammunition).ok());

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
            u32::from(route_ok),
        ],
    );
    push_registers(&mut reply, &stack);
    output.copy_from_slice(&reply);
    0
}

fn oracle_command(mode: &str) -> Command {
    let exe = std::env::var_os("FPARKAN_CONTROL_WEAPON_READER_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control_weapon_reader.exe")
        });
    let dll = std::env::var_os("FPARKAN_ORIGINAL_CONTROL_DLL")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy\Control.dll".into());
    let mut command = Command::new(exe);
    command.arg(dll).arg(mode);
    command
}

fn oracle_results(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    oracle::standalone_results(
        oracle_command("--batch"),
        REQUEST_BYTES,
        REPLY_BYTES,
        inputs,
    )
}

fn profile_fields(packet: &mut [u8]) -> u32 {
    use crate::{
        apply_factory2_pair_update, factory2_pair_from_record, tests::set_factory2_pair,
        Factory2PairOutcome,
    };
    let (input, output) = packet.split_at_mut(16);
    let [tag, prior, profile, coefficient] =
        std::array::from_fn(|i| u32::from_le_bytes(input[i * 4..i * 4 + 4].try_into().unwrap()));
    let mut projectile =
        synthetic_component_control(0, vec![], PreparedControlEffectSection::Absent);
    projectile.native_profile_words[24] = profile;
    let Factory2PairOutcome::Value {
        weapon_profile_fc, ..
    } = Factory2PairOutcome::from_projectile(&projectile, None)
    else {
        unreachable!()
    };
    let mut record = synthetic_control_record(tag, 13, 0, None);
    record.fixed_words[0] = tag;
    record.fixed_words[24] = coefficient;
    let control = synthetic_component_control(
        0,
        vec![record.clone()],
        PreparedControlEffectSection::Absent,
    );
    let mut devices = Vec::new();
    let mut stack = X87Stack::EMPTY;
    append_effective_control_device(
        &mut devices,
        0,
        13,
        0,
        0,
        &control,
        &record,
        &mut crate::control::timeline::isolated_reader(&mut stack),
    )
    .unwrap();
    let device = &mut devices[0];
    let initial = device.weapon_profile_fc.unwrap();
    device.weapon_profile_fc = Some(prior);
    let previous = factory2_pair_from_record(&record);
    record.fixed_words[24] = !coefficient;
    apply_factory2_pair_update(device, previous, &record, &mut |_| {
        panic!("empty pair queried")
    });
    let empty = device.weapon_profile_fc.unwrap();
    let previous = factory2_pair_from_record(&record);
    set_factory2_pair(&mut record, b"objects.rlb", b"zz_fparkan_absent_7ec3");
    let mut requests = 0;
    apply_factory2_pair_update(device, previous, &record, &mut |_| {
        requests += 1;
        Factory2PairOutcome::NativeMiss
    });
    assert_eq!(requests, 1);
    let missing = device.weapon_profile_fc.unwrap();
    for (bytes, word) in
        output
            .chunks_exact_mut(4)
            .zip([weapon_profile_fc, initial, empty, missing])
    {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    0
}

#[test]
#[ignore = "requires the 32-bit control_weapon_reader.exe and GOG Control.dll"]
fn native_weapon_profile_source_and_pair_misses() {
    let bits = prop_oneof![
        any::<u32>(),
        proptest::sample::select(vec![0, 4, 0x10, 0xc, u32::MAX])
    ];
    property::compare(
        "Control.dll RVA 0x296f0 / 0x2e580",
        property::seed(0x296f0),
        512,
        (
            prop_oneof![Just(2u32), Just(30u32)],
            bits.clone(),
            bits.clone(),
            bits,
        ),
        |(tag, prior, profile, coefficient)| {
            let mut request = Vec::with_capacity(32);
            push_words(&mut request, &[tag, prior, profile, coefficient]);
            request.resize(32, 0);
            request
        },
        |inputs| oracle::standalone_results(oracle_command("--profile"), 16, 16, inputs),
        profile_fields,
    );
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
