use super::*;
use std::{path::PathBuf, process::Command};

#[path = "../../../../../../tools/oracle/property.rs"]
mod property;

fn known() -> Vec<(Vec<u8>, u32)> {
    let mut names = vec![(b"SCAN_NULL".to_vec(), 0)];
    for button in 1..=32 {
        names.push((format!("SCAN_JOY{button}").into_bytes(), 0x204 + button - 1));
    }
    for (index, axis) in ["X", "Y", "Z", "R_X", "R_Y", "R_Z"].into_iter().enumerate() {
        names.push((
            format!("SCAN_JOY_{axis}").into_bytes(),
            0x24e + index as u32,
        ));
    }
    for hat in 1..=4 {
        for sector in 0..8 {
            let degrees = 45 * sector;
            names.push((
                format!("SCAN_JPOV{hat}_{degrees}").into_bytes(),
                0x226 + 10 * (hat - 1) + sector,
            ));
        }
    }
    assert_eq!(names.len(), 71);
    names
}

fn invalid() -> Vec<Vec<u8>> {
    [
        b"".as_slice(),
        b"NULL",
        b"SCAN_",
        b"SCAN_JOY0",
        b"SCAN_JOY00",
        b"SCAN_JOY01",
        b"SCAN_JOY33",
        b"SCAN_JOY32x",
        b"SCAN_JOY+1",
        b"SCAN_JOY-1",
        b"SCAN_JOY001",
        b"SCAN_JOY_X ",
        b" SCAN_JOY1",
        b"SCAN_JOY1\t",
        b"SCAN_JOY1\r\n",
        b"SCAN_JX",
        b"SCAN_JOY_R_W",
        b"SCAN_JPOV0_0",
        b"SCAN_JPOV5_0",
        b"SCAN_JPOV01_0",
        b"SCAN_JPOV1_00",
        b"SCAN_JPOV1_045",
        b"SCAN_JPOV1_360",
        b"SCAN_JPOV1_44",
        b"SCAN_JPOV1_-45",
        b"SCAN_JPOV1_45x",
        b"SCAN_JPOV1_",
        b"\0SCAN_NULL",
        b"\x8f\xa0",
        b"SCAN_JOY\xc0",
        b"\xcf\xf3\xf1\xf2\xee",
        b"SCAN_JOY1\xc0",
        b"SCAN_JPOV1_\xb2",
        b"\xd0\x9f\xd0\xb0",
    ]
    .into_iter()
    .map(<[u8]>::to_vec)
    .collect()
}

#[test]
fn all_names_and_c_string_boundaries() {
    for (name, value) in known() {
        assert_eq!(joystick_scan_cdb0(&name), value, "{name:02x?}");
        assert_eq!(joystick_scan_cdb0(&name.to_ascii_lowercase()), value);
        let mut mixed = name.clone();
        for (i, byte) in mixed.iter_mut().enumerate() {
            if i % 2 == 0 {
                byte.make_ascii_lowercase();
            }
        }
        mixed.extend_from_slice(b"\0ignored\xff");
        assert_eq!(joystick_scan_cdb0(&mixed), value);
        for bytes in [
            [b" ", name.as_slice()].concat(),
            [name.as_slice(), b" "].concat(),
        ] {
            assert_eq!(joystick_scan_cdb0(&bytes), u32::MAX, "{bytes:02x?}");
        }
    }
    for bytes in invalid() {
        assert_eq!(joystick_scan_cdb0(&bytes), u32::MAX, "{bytes:02x?}");
    }
    assert_eq!(joystick_scan_cdb0(b"SCAN_JOY1\0junk"), 0x204);
    assert_eq!(joystick_scan_cdb0(b"SCAN_JOY\0X"), u32::MAX);
}

const REQUEST: usize = 136;
const RESPONSE: usize = 4;

fn packet(bytes: Vec<u8>) -> Vec<u8> {
    assert!(bytes.len() <= 128);
    let mut result = vec![0; REQUEST + RESPONSE];
    result[..4].copy_from_slice(&4u32.to_le_bytes());
    result[4..8].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
    result[8..8 + bytes.len()].copy_from_slice(&bytes);
    result
}

fn run_packet(packet: &mut [u8]) -> u32 {
    let length = u32::from_le_bytes(packet[4..8].try_into().unwrap()) as usize;
    let value = joystick_scan_cdb0(&packet[8..8 + length]);
    packet[REQUEST..].copy_from_slice(&value.to_le_bytes());
    0
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_WORLD3D_MANUAL_PROFILE_TOKENS_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/world3d_manual_profile_tokens.exe")
        });
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut command = Command::new(exe);
    command.current_dir(&root).arg(root.join("World3D.dll"));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
#[ignore = "requires the x86 profile token oracle and original GOG World3D.dll"]
fn names_and_rejections_match_original() {
    let mut cases = invalid();
    for (name, _) in known() {
        cases.extend([
            name.clone(),
            name.to_ascii_lowercase(),
            [name.as_slice(), b"\0suffix"].concat(),
            [name.as_slice(), b" "].concat(),
            [b" ", name.as_slice()].concat(),
        ]);
    }
    let inputs: Vec<_> = cases.into_iter().map(packet).collect();
    for (input, (status, expected)) in inputs.iter().zip(native(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run_packet(&mut actual), status);
        assert_eq!(actual, expected, "{input:02x?}");
    }
}

#[test]
#[ignore = "requires the x86 profile token oracle and original GOG World3D.dll"]
fn generated_matches_original() {
    use proptest::{collection, prelude::*, sample};
    let named =
        (sample::select(known()), any::<u8>(), 0u8..6).prop_map(|((mut name, _), byte, style)| {
            match style {
                0 => name.make_ascii_lowercase(),
                1 => name.push(byte),
                2 => name.insert(0, byte),
                3 => name.extend([0, byte]),
                4 => name.truncate(usize::from(byte) % (name.len() + 1)),
                _ => {
                    let index = usize::from(byte) % name.len();
                    name[index] = byte;
                }
            }
            name
        });
    let raw = collection::vec(any::<u8>(), 0..=128);
    let strategy = prop_oneof![4 => named, 1 => raw];
    for seed in [property::seed(0xcdb0), 26] {
        property::compare(
            "World3D.dll RVA 0xcdb0 joystick scan",
            seed,
            1024,
            strategy.clone(),
            packet,
            native,
            run_packet,
        );
    }
}
