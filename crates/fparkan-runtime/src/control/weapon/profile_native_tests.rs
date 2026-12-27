use crate::{
    apply_factory2_pair_update, factory2_pair_from_record, oracle, property,
    tests::{
        set_factory2_pair, synthetic_component_control, synthetic_control_record,
        synthetic_effective_control_device,
    },
    Factory2PairOutcome,
};
use fparkan_assets::PreparedControlEffectSection;
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const REQUEST_BYTES: usize = 31 * 4;
const REPLY_BYTES: usize = 3 * 4;

fn outcome(words: [u32; 27]) -> Factory2PairOutcome {
    let mut projectile =
        synthetic_component_control(0, Vec::new(), PreparedControlEffectSection::Absent);
    projectile.native_profile_words = words;
    Factory2PairOutcome::from_projectile(&projectile, None)
}

fn execute(packet: &mut [u8]) -> u32 {
    let (input, output) = packet.split_at_mut(REQUEST_BYTES);
    let get = |i: usize| u32::from_le_bytes(input[i * 4..i * 4 + 4].try_into().unwrap());
    let words = std::array::from_fn(get);
    let mut device = synthetic_effective_control_device(2, 2, 0, None, None);
    device.weapon_motion_94_98 = Some([get(27), get(28)]);
    device.weapon_profile_fc = Some(get(29));
    let mut current = synthetic_control_record(2, 0, 0, None);
    set_factory2_pair(&mut current, b"objects.rlb", b"first");
    let mut replacement = current.clone();
    set_factory2_pair(&mut replacement, b"objects.rlb", b"second");
    let mut calls = 0;
    apply_factory2_pair_update(
        &mut device,
        factory2_pair_from_record(&current),
        &replacement,
        &mut |_| {
            calls += 1;
            if get(30) != 0 {
                Factory2PairOutcome::NativeMiss
            } else {
                outcome(words)
            }
        },
    );
    assert_eq!(calls, 1);
    let [speed, factor] = device.weapon_motion_94_98.unwrap();
    let weapon_profile_fc = device.weapon_profile_fc.unwrap();
    for (bytes, word) in output
        .chunks_exact_mut(4)
        .zip([speed, factor, weapon_profile_fc])
    {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    0
}

fn oracle_command() -> Command {
    let exe = std::env::var_os("FPARKAN_CONTROL_WEAPON_PROFILE_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control_weapon_profile.exe")
        });
    let dll = std::env::var_os("FPARKAN_ORIGINAL_CONTROL_DLL")
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy\Control.dll".into());
    let mut command = Command::new(exe);
    command.arg(dll);
    command
}

fn packet(words: &[u32], settings: [u32; 4]) -> Vec<u8> {
    assert_eq!(words.len(), 27);
    let mut packet = Vec::with_capacity(REQUEST_BYTES + REPLY_BYTES);
    for word in words.iter().chain(&settings) {
        packet.extend(word.to_le_bytes());
    }
    packet.resize(REQUEST_BYTES + REPLY_BYTES, 0);
    packet
}

#[test]
#[ignore = "requires target/oracle/control_weapon_profile.exe and GOG Control.dll"]
fn native_weapon_motion_profile_load() {
    // Include signed zero in the integer test and an unsuccessful world factory.
    let mut fixed = Vec::new();
    for speed in [0, 0x8000_0000, 0x7f80_1234] {
        for flag in [0, 0x8000_0000] {
            for miss in [0, 1] {
                let mut words = [0; 27];
                words[7] = speed;
                words[21] = flag;
                words[24] = 0x1234_5678;
                fixed.push(packet(
                    &words,
                    [0x1122_3344, 0x5566_7788, 0xdead_beef, miss],
                ));
            }
        }
    }
    let expected = oracle::standalone_results(oracle_command(), REQUEST_BYTES, REPLY_BYTES, &fixed);
    for (input, (eax, original)) in fixed.iter().zip(expected) {
        let mut actual = input.clone();
        assert_eq!((execute(&mut actual), actual), (eax, original));
    }

    let bits = prop_oneof![
        any::<u32>(),
        proptest::sample::select(vec![
            0,
            1,
            0x8000_0000,
            0x7f80_0000,
            0x7fc0_1234,
            0x7f80_1234,
            u32::MAX,
        ])
    ];
    property::compare(
        "Control.dll RVA 0x296f0 / BULL 0x31af0",
        property::seed(0x296f0),
        1024,
        (
            proptest::collection::vec(bits.clone(), 27),
            bits.clone(),
            bits.clone(),
            bits,
            prop_oneof![3 => Just(false), 1 => Just(true)],
        ),
        |(words, prior_speed, prior_factor, prior_fc, miss)| {
            packet(
                &words,
                [prior_speed, prior_factor, prior_fc, u32::from(miss)],
            )
        },
        |inputs| oracle::standalone_results(oracle_command(), REQUEST_BYTES, REPLY_BYTES, inputs),
        execute,
    );
}

#[test]
fn weapon_motion_pair_preserves_raw_speed_and_tracks_the_owner() {
    for factory in [2, 30] {
        let mut device = synthetic_effective_control_device(factory, factory, 0, None, None);
        let mut current = synthetic_control_record(factory, 0, 0, None);
        set_factory2_pair(&mut current, b"objects.rlb", b"first");
        let mut replacement = current.clone();
        set_factory2_pair(&mut replacement, b"objects.rlb", b"second");
        let mut words = [0; 27];
        words[7] = 0x7f80_1234;
        words[21] = 0x8000_0000;
        words[24] = 0x1234_5678;
        let mut calls = 0;
        apply_factory2_pair_update(
            &mut device,
            factory2_pair_from_record(&current),
            &replacement,
            &mut |_| {
                calls += 1;
                outcome(words)
            },
        );
        assert_eq!(calls, 1);
        assert_eq!(device.weapon_motion_94_98, Some([0x7f80_1234, 0x3f80_0000]));
        assert_eq!(device.weapon_profile_fc, Some(0x1234_5678));

        let mut next = replacement.clone();
        set_factory2_pair(&mut next, b"objects.rlb", b"missing");
        apply_factory2_pair_update(
            &mut device,
            factory2_pair_from_record(&replacement),
            &next,
            &mut |_| Factory2PairOutcome::NativeMiss,
        );
        assert_eq!(device.weapon_motion_94_98, Some([0x7f80_1234, 0x3f80_0000]));
        set_factory2_pair(&mut next, b"objects.rlb", b"unsupported");
        apply_factory2_pair_update(
            &mut device,
            factory2_pair_from_record(&replacement),
            &next,
            &mut |_| Factory2PairOutcome::Unrepresentable,
        );
        assert_eq!(device.weapon_motion_94_98, None);
    }
    let mut words = [0; 27];
    words[7] = 0x8000_0000;
    assert_eq!(
        outcome(words),
        Factory2PairOutcome::Value {
            device174_bits: None,
            weapon_profile_fc: 0,
            weapon_motion_94_98: [0x8000_0000, 0],
        }
    );
}
