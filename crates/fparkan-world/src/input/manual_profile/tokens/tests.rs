use super::*;
use std::{path::PathBuf, process::Command};

#[path = "../../../../../../tools/oracle/property.rs"]
mod property;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kind {
    Class,
    Command,
    Option,
    Keyboard,
}

impl Kind {
    fn lookup(self, bytes: &[u8]) -> u32 {
        match self {
            Self::Class => manual_device_class_c130(bytes),
            Self::Command => manual_command_d7b0(bytes),
            Self::Option => manual_option_d600(bytes),
            Self::Keyboard => keyboard_scan_c280(bytes),
        }
    }

    fn unknown(self) -> u32 {
        if self == Self::Keyboard {
            u32::MAX
        } else {
            0
        }
    }
    fn word(self) -> u32 {
        match self {
            Self::Class => 0,
            Self::Command => 1,
            Self::Option => 2,
            Self::Keyboard => 3,
        }
    }
    fn from_word(word: u32) -> Self {
        match word {
            0 => Self::Class,
            1 => Self::Command,
            2 => Self::Option,
            3 => Self::Keyboard,
            _ => panic!("invalid kind"),
        }
    }
}

// Independent named vectors from the checked native vocabulary.
fn known() -> Vec<(Kind, &'static str, u32)> {
    let mut result = Vec::new();
    for (kind, entries) in [
        (
            Kind::Class,
            &[
                ("CICLS_TURRET", 1),
                ("CICLS_MULTIGUN", 2),
                ("CICLS_SIMPLE", 3),
                ("CICLS_CAMERA", 4),
                ("CICLS_ENGINE", 5),
                ("CICLS_RADAR", 8),
                ("CICLS_FIGHTSHIELD", 9),
                ("CICLS_DETECTSHIELD", 10),
                ("CICLS_ELEVATOR", 11),
                ("CICLS_DOOR", 12),
                ("CICLS_COMPUTER", 13),
                ("CICLS_REPAIRSYS", 15),
                ("CICLS_POWERSTOR", 19),
            ][..],
        ),
        (
            Kind::Command,
            &[
                ("MCMD_DUMMY", 0),
                ("MCMD_STATE", 1),
                ("MCMD_ROTATE_X", 2),
                ("MCMD_ROTATE_Y", 3),
                ("MCMD_ROTATE_Z", 4),
                ("MCMD_ANGLE_X", 5),
                ("MCMD_ANGLE_Y", 6),
                ("MCMD_FORWARD", 7),
                ("MCMD_BACK", 8),
                ("MCMD_LEFT", 9),
                ("MCMD_RIGHT", 10),
                ("MCMD_UP", 11),
                ("MCMD_DOWN", 12),
                ("MCMD_SELECT", 13),
                ("MCMD_SELECT_NEXT", 14),
                ("MCMD_TABLE", 15),
                ("MCMD_ANGLE_Z", 16),
                ("MCMD_MISSILE", 17),
                ("MCMD_FIRE_ALL", 18),
                ("MCMD_WALK_F", 19),
                ("MCMD_WALK_B", 20),
                ("MCMD_LOCK", 21),
            ][..],
        ),
        (
            Kind::Option,
            &[
                ("CIS_SWITCHOFF", 0),
                ("CIS_SWITCHON", 0x20),
                ("CIS_SWITCH_INV", 0x40),
                ("CIS_CONTINUEFIGHT", 0x100),
                ("CIS_SINGLEFIGHT", 0x200),
                ("CIS_GROUPFIGHT", 0x400),
                ("CIS_TURRETCONTROL", 0x100),
                ("CIS_MANUALCONTROL", 0x200),
                ("CIS_INFRARED_ON", 0x1000),
                ("CIS_INFRARED_OFF", 0x2000),
                ("CIS_INFRARED_INV", 0x4000),
                ("CIS_ANGLETRACE", 0x100),
                ("CIS_MANUALTRACE", 0x200),
                ("CIS_POINTTRACE", 0x400),
                ("MAN_WRAP", 0),
                ("MAN_NOTWRAP", 1),
                ("CIS_CHAMELEON_INV", 0x4000),
            ][..],
        ),
    ] {
        result.extend(entries.iter().map(|&(name, value)| (kind, name, value)));
    }
    for (first, names) in [
        (0x02, "SCAN_W_1 SCAN_W_2 SCAN_W_3 SCAN_W_4 SCAN_W_5 SCAN_W_6 SCAN_W_7 SCAN_W_8 SCAN_W_9 SCAN_W_0"),
        (0x10, "SCAN_Q SCAN_W SCAN_E SCAN_R SCAN_T SCAN_Y SCAN_U SCAN_I SCAN_O SCAN_P"),
        (0x1e, "SCAN_A SCAN_S SCAN_D SCAN_F SCAN_G SCAN_H SCAN_J SCAN_K SCAN_L"),
        (0x2c, "SCAN_Z SCAN_X SCAN_C SCAN_V SCAN_B SCAN_N SCAN_M"),
        (0x3b, "SCAN_F1 SCAN_F2 SCAN_F3 SCAN_F4 SCAN_F5 SCAN_F6 SCAN_F7 SCAN_F8 SCAN_F9 SCAN_F10"),
        (0x47, "SCAN_G_7 SCAN_G_8 SCAN_G_9 SCAN_G_SUB SCAN_G_4 SCAN_G_5 SCAN_G_6 SCAN_G_PLUS SCAN_G_1 SCAN_G_2 SCAN_G_3 SCAN_G_0"),
    ] {
        result.extend(names.split_ascii_whitespace().enumerate().map(|(i, name)| (Kind::Keyboard, name, first + i as u32)));
    }
    for (name, value) in [
        ("SCAN_NULL", 0),
        ("SCAN_ESC", 1),
        ("SCAN_W_SUB", 0x0c),
        ("SCAN_W_PLUS", 0x0d),
        ("SCAN_BS", 0x0e),
        ("SCAN_TAB", 0x0f),
        ("SCAN_LBRACKET", 0x1a),
        ("SCAN_RBRACKET", 0x1b),
        ("SCAN_W_ENTER", 0x1c),
        ("SCAN_LCTRL", 0x1d),
        ("SCAN_SEMIDOT", 0x27),
        ("SCAN_QUOTE", 0x28),
        ("SCAN_TILDA", 0x29),
        ("SCAN_LSHIFT", 0x2a),
        ("SCAN_BSLASH", 0x2b),
        ("SCAN_COMMA", 0x33),
        ("SCAN_DOT", 0x34),
        ("SCAN_SLASH", 0x35),
        ("SCAN_RSHIFT", 0x36),
        ("SCAN_G_ASTERISK", 0x37),
        ("SCAN_BLANK", 0x39),
        ("SCAN_CAPS", 0x3a),
        ("SCAN_PAUSE", 0x45),
        ("SCAN_SLOCK", 0x46),
        ("SCAN_W_DEL", 0x53),
        ("SCAN_F11", 0x57),
        ("SCAN_F12", 0x58),
        ("SCAN_G_ENTER", 0x11c),
        ("SCAN_RCTRL", 0x11d),
        ("SCAN_G_SLASH", 0x135),
        ("SCAN_NUMLOCK", 0x145),
        ("SCAN_G_HOME", 0x147),
        ("SCAN_G_UP", 0x148),
        ("SCAN_G_PGUP", 0x149),
        ("SCAN_G_LEFT", 0x14b),
        ("SCAN_G_RIGHT", 0x14d),
        ("SCAN_G_END", 0x14f),
        ("SCAN_G_DOWN", 0x150),
        ("SCAN_G_PGDN", 0x151),
        ("SCAN_G_INS", 0x152),
        ("SCAN_G_DEL", 0x153),
    ] {
        result.push((Kind::Keyboard, name, value));
    }
    result
}

#[test]
fn all_named_values_and_c_string_boundaries() {
    let names = known();
    for (kind, count) in [
        (Kind::Class, 13),
        (Kind::Command, 22),
        (Kind::Option, 17),
        (Kind::Keyboard, 99),
    ] {
        assert_eq!(names.iter().filter(|entry| entry.0 == kind).count(), count);
    }
    for (kind, name, value) in names {
        assert_eq!(kind.lookup(name.as_bytes()), value, "{name}");
        assert_eq!(
            kind.lookup(name.to_ascii_lowercase().as_bytes()),
            value,
            "{name}"
        );
        let mut mixed = name.as_bytes().to_vec();
        for (index, byte) in mixed.iter_mut().enumerate() {
            if index % 2 == 0 {
                byte.make_ascii_lowercase();
            }
        }
        mixed.extend_from_slice(b"\0ignored\xff");
        assert_eq!(kind.lookup(&mixed), value, "{name}");
        let mut spaced = name.as_bytes().to_vec();
        spaced.push(b' ');
        assert_eq!(kind.lookup(&spaced), kind.unknown(), "{name}");
    }
    for kind in [Kind::Class, Kind::Command, Kind::Option, Kind::Keyboard] {
        for bytes in [
            &b""[..],
            b"?",
            b" \t",
            b"\0SCAN_NULL",
            b"\xc0\xff",
            b"\xd0\x9f\xd0\xb0",
            b"\x8f\xa0",
        ] {
            assert_eq!(kind.lookup(bytes), kind.unknown(), "{kind:?} {bytes:?}");
        }
    }
    assert_eq!(keyboard_scan_c280(b"SCAN_NULL\0more"), 0);
    assert_eq!(keyboard_scan_c280(b"SCAN_W_1"), 2);
    assert_eq!(keyboard_scan_c280(b"SCAN_W_2"), 3);
    assert_eq!(keyboard_scan_c280(b"SCAN_W_3"), 4);
    assert_eq!(keyboard_scan_c280(b"SCAN_RCTRL"), 0x11d);
    for (bytes, value) in [
        (&b"1"[..], 1),
        (b" \t\n\x0b\x0c\r-12tail", 12u32.wrapping_neg()),
        (b"+2147483648", 0x8000_0000),
        (b"-2147483649", 0x7fff_ffff),
        (b"4294967295", u32::MAX),
        (b"4294967296", 0),
        (b"999999999999999999999", 0xde9f_ffff),
        (b"12\0ignored", 12),
        (b"0x10", 0),
        (b"- 1", 0),
    ] {
        assert_eq!(manual_option_d600(bytes), value, "{bytes:?}");
    }
}

#[derive(Clone, Debug)]
struct Case {
    kind: Kind,
    bytes: Vec<u8>,
}

const REQUEST: usize = 136;
const RESPONSE: usize = 4;

fn encode(case: Case) -> Vec<u8> {
    assert!(case.bytes.len() <= 128);
    let mut packet = vec![0; REQUEST + RESPONSE];
    packet[..4].copy_from_slice(&case.kind.word().to_le_bytes());
    packet[4..8].copy_from_slice(&(case.bytes.len() as u32).to_le_bytes());
    packet[8..8 + case.bytes.len()].copy_from_slice(&case.bytes);
    packet
}

fn run_packet(packet: &mut [u8]) -> u32 {
    let kind = Kind::from_word(u32::from_le_bytes(packet[..4].try_into().unwrap()));
    let len = u32::from_le_bytes(packet[4..8].try_into().unwrap()) as usize;
    assert!(len <= 128);
    let result = kind.lookup(&packet[8..8 + len]);
    packet[REQUEST..].copy_from_slice(&result.to_le_bytes());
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

fn compare(cases: Vec<Case>) {
    let inputs: Vec<_> = cases.into_iter().map(encode).collect();
    for (input, (eax, expected)) in inputs.iter().zip(native(&inputs)) {
        let mut actual = input.clone();
        assert_eq!(run_packet(&mut actual), eax);
        assert_eq!(actual, expected);
    }
}

#[test]
#[ignore = "requires the x86 profile token oracle and original GOG World3D.dll"]
fn known_and_boundary_cases_match_original() {
    let mut cases = Vec::new();
    for (kind, name, _) in known() {
        for bytes in [
            name.as_bytes().to_vec(),
            name.to_ascii_lowercase().into_bytes(),
            [name.as_bytes(), b"\0suffix"].concat(),
            [name.as_bytes(), b" "].concat(),
            [b" ", name.as_bytes()].concat(),
        ] {
            cases.push(Case { kind, bytes });
        }
    }
    for kind in [Kind::Class, Kind::Command, Kind::Option, Kind::Keyboard] {
        for bytes in [
            b"".to_vec(),
            b"\0SCAN_NULL".to_vec(),
            b"\x80\xff\xc0".to_vec(),
            b"\xd0\x9f\xd0\xb0".to_vec(),
            b"\x8f\xa0".to_vec(),
            b"\t\r\n".to_vec(),
            b"1".to_vec(),
            b" \t\n\x0b\x0c\r-12tail".to_vec(),
            b"+2147483648".to_vec(),
            b"-2147483649".to_vec(),
            b"4294967295".to_vec(),
            b"4294967296".to_vec(),
            b"999999999999999999999".to_vec(),
            b"12\0ignored".to_vec(),
            vec![b'A'; 128],
        ] {
            cases.push(Case { kind, bytes });
        }
    }
    compare(cases);
}

#[test]
#[ignore = "requires original GOG TBL files and the x86 profile token oracle"]
fn stock_key_rows_match_original() {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let mut cases = Vec::new();
    for (file, key_count, scans) in [("hero.tbl", 26, 22), ("m1.tbl", 31, 25), ("m2.tbl", 35, 27)] {
        let bytes = std::fs::read(root.join(file)).unwrap();
        assert!(bytes.is_ascii());
        for (i, &byte) in bytes.iter().enumerate() {
            if byte == b'\n' {
                assert!(i > 0 && bytes[i - 1] == b'\r');
            }
        }
        let mut count = 0;
        let mut scan_names = std::collections::BTreeSet::new();
        for line in bytes.split(|&b| b == b'\n') {
            let end = line
                .windows(2)
                .position(|part| part == b"//")
                .unwrap_or(line.len());
            let fields: Vec<_> = line[..end]
                .split(|byte| byte.is_ascii_whitespace())
                .filter(|field| !field.is_empty())
                .collect();
            if fields
                .first()
                .is_none_or(|field| !field.eq_ignore_ascii_case(b"KEY"))
            {
                continue;
            }
            assert_eq!(fields.len(), 11, "{file}");
            count += 1;
            for field in &fields[1..3] {
                scan_names.insert(field.to_ascii_uppercase());
            }
            for (kind, field) in [
                (Kind::Keyboard, fields[1]),
                (Kind::Keyboard, fields[2]),
                (Kind::Class, fields[4]),
                (Kind::Command, fields[5]),
                (Kind::Option, fields[8]),
            ] {
                cases.push(Case {
                    kind,
                    bytes: field.to_vec(),
                });
            }
        }
        assert_eq!((count, scan_names.len()), (key_count, scans), "{file}");
    }
    compare(cases);
}

#[test]
#[ignore = "requires the x86 profile token oracle and original GOG World3D.dll"]
fn generated_matches_original() {
    use proptest::{collection, prelude::*, sample};
    let selected: Vec<_> = known()
        .into_iter()
        .map(|(kind, name, _)| (kind, name))
        .collect();
    let named = (sample::select(selected), 0u8..7, any::<u8>())
        .prop_map(|((kind, name), style, byte)| {
            let mut bytes = name.as_bytes().to_vec();
            match style {
                0 => bytes.make_ascii_lowercase(),
                1 => {
                    for (i, b) in bytes.iter_mut().enumerate() {
                        if i % 2 == 0 {
                            b.make_ascii_lowercase();
                        }
                    }
                }
                2 => bytes.extend([0, byte]),
                3 => bytes.push(byte),
                4 => bytes.insert(0, byte),
                5 => {
                    let n = usize::from(byte) % (bytes.len() + 1);
                    bytes.truncate(n);
                }
                _ => bytes.make_ascii_uppercase(),
            }
            Case { kind, bytes }
        })
        .boxed();
    let kind = sample::select(vec![
        Kind::Class,
        Kind::Command,
        Kind::Option,
        Kind::Keyboard,
    ]);
    let raw = (kind, collection::vec(any::<u8>(), 0..=128))
        .prop_map(|(kind, bytes)| Case { kind, bytes });
    let strategy = prop_oneof![4 => named, 1 => raw.boxed()].boxed();
    for seed in [property::seed(0xc130), 0] {
        property::compare(
            "World3D.dll profile token leaves",
            seed,
            1024,
            strategy.clone(),
            encode,
            native,
            run_packet,
        );
    }
}
