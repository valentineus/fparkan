use super::*;
use crate::{oracle, property};
use proptest::prelude::*;
use std::{path::PathBuf, process::Command};

const DEVICE: usize = 0x11c;
const REQUEST: usize = DEVICE + 64;
const RESPONSE: usize = 4 + DEVICE + 4;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn packet(first: &[u8], second: &[u8], pattern: u8) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, byte) in bytes[..DEVICE].iter_mut().enumerate() {
        *byte = pattern.wrapping_add((i as u8).wrapping_mul(37));
    }
    put(&mut bytes, 0x3c, 0);
    bytes[0xdc..0xe0].copy_from_slice(b"Foo\0");
    bytes[0xfc..0x100].copy_from_slice(b"Bar\0");
    bytes[DEVICE..DEVICE + first.len()].copy_from_slice(first);
    bytes[DEVICE + 32..DEVICE + 32 + second.len()].copy_from_slice(second);
    bytes
}

fn run(bytes: &mut [u8]) -> u32 {
    let mut d = Tag9EffectAttachment::<u32> {
        manager: None,
        names: [
            bytes[0xdc..0xfc].try_into().unwrap(),
            bytes[0xfc..0x11c].try_into().unwrap(),
        ],
        instance_ids: std::array::from_fn(|i| word(bytes, 0xcc + 4 * i)),
    };
    let mut flags = word(bytes, 0x34);
    let mut calls = 0;
    set_tag9_effect_pair_25600(
        &mut d,
        &mut flags,
        &bytes[DEVICE..DEVICE + 32],
        &bytes[DEVICE + 32..REQUEST],
        |_| {
            calls += 1;
            Ok::<_, ()>(())
        },
    )
    .unwrap();
    let input = bytes[..DEVICE].to_vec();
    let out = &mut bytes[REQUEST + 4..];
    out[..DEVICE].copy_from_slice(&input);
    put(out, 0x34, flags);
    out[0xdc..0xfc].copy_from_slice(&d.names[0]);
    out[0xfc..0x11c].copy_from_slice(&d.names[1]);
    put(out, DEVICE, calls);
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_CONTROL_ACTIVATION_DEVICES_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/control-pose-activation/control-activation-devices.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\GOG Games\Parkan - Iron Strategy".into());
    let mut command = Command::new(exe);
    command.arg(root.join("AniMesh.dll")).arg("pair");
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
#[ignore = "requires the 32-bit activation devices oracle and GOG DLLs"]
fn pair_fixed_matches_original() {
    let inputs = [
        packet(b"Foo\0", b"Bar\0", 0x45),
        packet(b"fOO\0", b"bAR\0", 0xff),
        packet(b"\0", b"Bar\0", 0),
        packet(b"Foo\0", b"Other\0", 0x80),
        packet(b"0123456789012345678901234567890\0", b"\0", 0x55),
    ];
    for (input, (status, expected)) in inputs.iter().zip(original(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run(&mut actual), status);
        assert_eq!(actual, expected);
    }
}

#[test]
#[ignore = "requires the 32-bit activation devices oracle and GOG DLLs"]
fn pair_generated_matches_original() {
    let name = prop_oneof![
        3 => Just(b"Foo".to_vec()),
        3 => Just(b"bAR".to_vec()),
        2 => Just(Vec::new()),
        4 => prop::collection::vec(1_u8..=u8::MAX, 0..32),
    ];
    property::compare(
        "Control.dll RVA 0x25600",
        property::seed(0x25600),
        256,
        (name.clone(), name, any::<u8>()),
        |(mut first, mut second, pattern)| {
            first.push(0);
            second.push(0);
            packet(&first, &second, pattern)
        },
        original,
        run,
    );
}

fn device() -> Tag9EffectAttachment<u32> {
    let mut names = [[0xa5; 32]; 2];
    names[0][..4].copy_from_slice(b"Foo\0");
    names[1][..4].copy_from_slice(b"Bar\0");
    Tag9EffectAttachment {
        manager: Some(7),
        names,
        instance_ids: [1, 2, u32::MAX],
    }
}

#[test]
fn case_only_change_keeps_the_original_bytes_and_skips_refresh() {
    let mut d = device();
    let before = d.clone();
    let mut flags = 0x8000_0001;
    set_tag9_effect_pair_25600(&mut d, &mut flags, b"fOO\0ignored", b"bAR\0", |_| {
        panic!("unchanged pair refreshed");
        #[allow(unreachable_code)]
        Ok::<_, ()>(())
    })
    .unwrap();
    assert_eq!(d, before);
    assert_eq!(flags, 0x8000_0001);
}

#[test]
fn change_copies_only_through_nul_and_flags_after_refresh() {
    let mut d = device();
    let mut flags = 0x8000_0001;
    let mut calls = 0;
    set_tag9_effect_pair_25600(&mut d, &mut flags, b"Long\0", b"\0", |d| {
        calls += 1;
        assert_eq!(&d.names[0][..5], b"Long\0");
        assert_eq!(d.names[0][5], 0xa5);
        assert_eq!(d.names[1][0], 0);
        assert_eq!(d.names[1][1], b'a');
        Ok::<_, ()>(())
    })
    .unwrap();
    assert_eq!(calls, 1);
    assert_eq!(flags, 0x8040_0001);
}

#[test]
fn failed_refresh_keeps_names_and_original_flags() {
    let mut d = device();
    let mut flags = 0x1234;
    assert_eq!(
        set_tag9_effect_pair_25600(&mut d, &mut flags, b"X\0", b"Y\0", |_| Err(9)),
        Err(Tag9PairError::Refresh(9))
    );
    assert_eq!(&d.names[0][..2], b"X\0");
    assert_eq!(&d.names[1][..2], b"Y\0");
    assert_eq!(flags, 0x1234);
}

#[test]
fn invalid_inputs_fail_before_mutation() {
    let mut d = device();
    let before = d.clone();
    let mut flags = 0x1234;
    let mut too_long = [b'x'; 33];
    too_long[32] = 0;
    for (first, second, index, rva, reason) in [
        (
            &b"bad"[..],
            &b"ok\0"[..],
            0,
            0x25618,
            Tag9NameError::Unterminated,
        ),
        (
            &b"ok\0"[..],
            &b"bad"[..],
            1,
            0x25647,
            Tag9NameError::Unterminated,
        ),
        (
            &too_long[..],
            &b"ok\0"[..],
            0,
            0x2562b,
            Tag9NameError::TooLong,
        ),
        (
            &b"ok\0"[..],
            &too_long[..],
            1,
            0x2565a,
            Tag9NameError::TooLong,
        ),
    ] {
        assert_eq!(
            set_tag9_effect_pair_25600(&mut d, &mut flags, first, second, |_| Ok::<_, ()>(())),
            Err(Tag9PairError::Input { index, rva, reason })
        );
        assert_eq!(d, before);
        assert_eq!(flags, 0x1234);
    }
}
