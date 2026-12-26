use super::*;
use proptest::prelude::*;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

#[path = "../../../../../../tools/oracle/property.rs"]
mod property;

const PROFILE_BYTES: usize = 0xc7a4;
const REQUEST: usize = 40;
const RESPONSE: usize = 4 + PROFILE_BYTES;

struct Step<'a> {
    name: &'a str,
    file: &'a [u8],
    joysticks: i32,
}

fn step<'a>(name: &'a str, file: &'a [u8], joysticks: i32) -> Step<'a> {
    Step {
        name,
        file,
        joysticks,
    }
}

fn gog_root() -> PathBuf {
    std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"))
}

fn request(name: &str, joysticks: i32) -> Vec<u8> {
    let name = name.as_bytes();
    assert!((1..=31).contains(&name.len()));
    assert!(!name.iter().any(|b| matches!(b, 0 | b'/' | b'\\' | b':')));
    let mut bytes = vec![0; REQUEST + RESPONSE];
    bytes[..4].copy_from_slice(&joysticks.to_le_bytes());
    bytes[4..8].copy_from_slice(&(name.len() as u32).to_le_bytes());
    bytes[8..8 + name.len()].copy_from_slice(name);
    bytes
}

fn native(cwd: &Path, steps: &[Step<'_>]) -> Vec<(u32, Vec<u8>)> {
    let inputs: Vec<_> = steps.iter().map(|s| request(s.name, s.joysticks)).collect();
    run_oracle(cwd, &inputs)
}

fn run_oracle(cwd: &Path, inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let exe = std::env::var_os("FPARKAN_WORLD3D_MANUAL_PROFILE_LOAD_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/world3d_manual_profile_load.exe")
        });
    let mut command = Command::new(exe);
    command.current_dir(cwd).arg(gog_root().join("World3D.dll"));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn compare_sequence(cwd: &Path, steps: &[Step<'_>]) {
    let replies = native(cwd, steps);
    let mut table = ManualProfileTable::default();
    for (index, (step, (oracle_eax, bytes))) in steps.iter().zip(replies).enumerate() {
        assert_eq!(oracle_eax, 0);
        assert_eq!(word(&bytes, REQUEST), 0, "native step {index}");
        let result = table.load_b4d0(step.name.as_bytes(), step.file, step.joysticks);
        assert!(result.is_ok(), "Rust rejected step {index}, {}", step.name);
        let words = table.words();
        assert_eq!(words.len(), PROFILE_BYTES / 4);
        for (i, &actual) in words.iter().enumerate() {
            let expected = word(&bytes, REQUEST + 4 + i * 4);
            assert_eq!(
                actual,
                expected,
                "step {index}, {}, profile+{:#x}",
                step.name,
                i * 4
            );
        }
    }
}

struct TempFiles {
    directory: PathBuf,
    files: Vec<PathBuf>,
}

impl TempFiles {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let parent = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
        fs::create_dir_all(&parent).unwrap();
        let parent = fs::canonicalize(parent).unwrap();
        loop {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let directory = parent.join(format!("manual-profile-load-{}-{id}", std::process::id()));
            match fs::create_dir(&directory) {
                Ok(()) => {
                    return Self {
                        directory,
                        files: Vec::new(),
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("cannot create test directory: {error}"),
            }
        }
    }

    fn write(&mut self, name: &str, bytes: &[u8]) {
        assert!((1..32).contains(&name.len()));
        assert!(name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-')));
        let path = self.directory.join(name);
        assert_eq!(path.parent(), Some(self.directory.as_path()));
        if self.files.contains(&path) {
            assert_eq!(fs::read(path).unwrap(), bytes);
            return;
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .unwrap();
        self.files.push(path);
        file.write_all(bytes).unwrap();
    }
}

impl Drop for TempFiles {
    fn drop(&mut self) {
        for path in &self.files {
            if fs::canonicalize(path).is_ok_and(|p| p.parent() == Some(self.directory.as_path())) {
                let _ = fs::remove_file(path);
            }
        }
        let _ = fs::remove_dir(&self.directory);
    }
}

fn mixed() -> Vec<u8> {
    let pairs = [
        ("KEY", "W_1", "W_5"),
        ("MOUSE", "W_2", "W_5"),
        ("JOY", "W_2", "W_5"),
        ("JOY", "JOY1", "JOY_X"),
        ("KEY", "NULL", "W_5"),
        ("MOUSE", "NULL", "W_5"),
        ("JOY", "NULL", "W_5"),
        ("KEY", "W_2", "W_5"),
        ("MOUSE", "W_1", "W_5"),
        ("JOY", "W_1", "W_5"),
        ("KEY", "RMOUSE", "RMOUSE"),
        ("MOUSE", "RMOUSE", "RMOUSE"),
        ("JOY", "RMOUSE", "RMOUSE"),
        ("KEY", "JOY1", "JOY1"),
        ("MOUSE", "JOY1", "JOY1"),
        ("JOY", "JOY1", "JOY1"),
        ("KEY", "NULL", "MOUSE_X"),
        ("MOUSE", "NULL", "MOUSE_X"),
        ("JOY", "NULL", "MOUSE_X"),
        ("JOY", "NULL", "JOY_X"),
        ("JOY", "NULL", "JOY_R_Y"),
        ("JOY", "NULL", "NO_DEVICE"),
    ];
    pairs
        .into_iter()
        .map(|(device, modifier, scan)| {
            format!(
            "{device} SCAN_{modifier} SCAN_{scan} 1 CICLS_MULTIGUN MCMD_SELECT 1.0 1 MAN_WRAP 0.0 7"
        )
        })
        .collect::<Vec<_>>()
        .join("\r\n")
        .into_bytes()
}

const CLEAN: &[u8] =
    b"KEY SCAN_NULL SCAN_W_2 1 CICLS_MULTIGUN MCMD_SELECT 2.5 11 MAN_WRAP 0.125 23\r\n";
const SPLIT: &[u8] = b"// \xcf\xf3\xf1\xf1\xea\xe8\xe9\r\nKEY SCAN_NULL SCAN_W_1 1 CICLS_MULTIGUN\r\n MCMD_SELECT 1.25 2 MAN_NOTWRAP .25 731\r\n key scan_null SCAN_W_2 1 CICLS_MULTIGUN\r\n MCMD_SELECT 1 3 MAN_WRAP -.0 941 extraignored\r\n";
const NUMERIC: &[u8] = b"KEY SCAN_NULL SCAN_W_1 1 CICLS_MULTIGUN MCMD_SELECT 2.5 11 MAN_WRAP .125 7\r\nKEY SCAN_NULL SCAN_W_2 1 CICLS_MULTIGUN MCMD_SELECT 1d2 99 MAN_WRAP 0.5 5\r\nKEY SCAN_NULL SCAN_W_3 1 CICLS_MULTIGUN MCMD_SELECT 1e+ 33 MAN_WRAP 0.25 17\r\n";
const MODIFIER_ORDER: &[u8] =
    b"KEY SCAN_NULL SCAN_W_1 1 CICLS_MULTIGUN MCMD_SELECT 0.5 1 MAN_WRAP 0 0\r\n\
KEY SCAN_LSHIFT SCAN_W_2 1 CICLS_MULTIGUN MCMD_SELECT 0.5 2 MAN_WRAP 0 0\r\n\
MOUSE SCAN_LSHIFT SCAN_MOUSE_X 1 CICLS_TURRET MCMD_ANGLE_X 0.5 1 MAN_WRAP 0 0\r\n";

fn record_type_width(length: usize) -> Vec<u8> {
    let mut file = vec![b'/'; length];
    file.extend_from_slice(
        b"\r\nMOUSE SCAN_NULL SCAN_MOUSE_X 1 CICLS_TURRET MCMD_ANGLE_X 0.5 1 MAN_WRAP 0 0\r\n",
    );
    file
}

#[test]
fn record_type_width_matches_native_boundaries() {
    for length in [115, 116, 127] {
        let mut table = ManualProfileTable::default();
        assert_eq!(
            table.load_b4d0(b"width.tbl", &record_type_width(length), 0),
            Ok(()),
            "length {length}"
        );
        assert_eq!(table_word(&table, 0x24), 0);
        assert_eq!(table_word(&table, 0x4428), 1);
        assert_eq!(table_word(&table, 0x442c + 0x6c), 0x3f00_0000);
    }
    let mut table = ManualProfileTable::default();
    assert_eq!(
        table.load_b4d0(b"width.tbl", &record_type_width(128), 0),
        Err(ManualProfileError::InputFieldTooLong {
            field: "record type",
            bytes: 128
        })
    );
}

#[test]
fn modifier_c080_null_returns_without_reading_count() {
    let mut table = ManualProfileTable::default();
    table.words[MOD_COUNT] = u32::MAX;
    let before = table.words().to_vec();
    assert_eq!(table.register_modifier_c080(0, row_at(1, 0)), Ok(()));
    assert_eq!(table.words(), before);
}

#[test]
fn modifier_c080_publishes_new_count_after_link() {
    let mut table = ManualProfileTable::default();
    table.words[MOD_LENGTH] = LINK_CAPACITY as u32;
    table.words[MOD_STATE] = 0xfeed_beef;
    assert_eq!(
        table.register_modifier_c080(0x2a, row_at(1, 0)),
        Err(ManualProfileError::ModifierLinksExhausted(0x2a))
    );
    assert_eq!(table.words[MOD_COUNT], 0);
    assert_eq!(table.words[MOD_CODE], 0x2a);
    assert_eq!(table.words[MOD_STATE], 0);
    assert_eq!(table.words[MOD_LENGTH], LINK_CAPACITY as u32);
}

#[test]
fn modifier_c080_orders_direct_links() {
    let mut table = ManualProfileTable::default();
    table.load_b4d0(b"modifier.tbl", MODIFIER_ORDER, 0).unwrap();
    assert_eq!(table.words[MOD_COUNT], 1);
    assert_eq!(table.words[MOD_CODE], 0x2a);
    assert_eq!(table.words[MOD_STATE], 0);
    assert_eq!(table.words[MOD_LENGTH], 2);
    assert_eq!(
        &table.words[MOD_LINKS..MOD_LINKS + 2],
        &[(row_at(0, 1) * 4) as u32, (row_at(1, 0) * 4) as u32]
    );
    assert_eq!(table.words[row_at(0, 0) + EXCLUDED_COUNT], 0);
}

fn table_word(table: &ManualProfileTable, offset: usize) -> u32 {
    assert_eq!(offset % 4, 0);
    table.words()[offset / 4]
}

#[test]
fn fixed_scanning_and_reload_words() {
    let mut table = ManualProfileTable::default();
    assert!(table.load_b4d0(b"numeric.tbl", NUMERIC, 0).is_ok());
    assert_eq!(table_word(&table, 0x24), 3);
    let row = |index: usize, field: usize| 0x28 + 0x88 * index + field;
    for (index, gain, ordinal, baseline, duration) in [
        (0, 0x4020_0000, 11, 0x3e00_0000, 7),
        (1, 0x3f80_0000, 11, 0x3e00_0000, 7),
        (2, 0x3f80_0000, 33, 0x3e80_0000, 17),
    ] {
        for (field, expected) in [
            (0x6c, gain),
            (0x70, ordinal),
            (0x78, baseline),
            (0x7c, duration),
        ] {
            assert_eq!(table_word(&table, row(index, field)), expected);
        }
    }
    assert!(table.load_b4d0(b"split.tbl", SPLIT, 0).is_ok());
    assert_eq!(table_word(&table, 0x24), 2);
    assert_eq!(table_word(&table, row(0, 0x6c)), 0x3fa0_0000);
    assert_eq!(table_word(&table, row(0, 0x74)), 1);
    assert_eq!(table_word(&table, row(1, 0x78)), 0x8000_0000);

    let mixed = mixed();
    assert!(table.load_b4d0(b"mixed-bindings.tbl", &mixed, 1).is_ok());
    assert_eq!(table_word(&table, 0x662c), 10);
    let stale_link = table_word(&table, 0x88d4);
    let stale_row = table_word(&table, row(1, 0x58));
    assert_ne!(stale_link, 0);
    assert_eq!(stale_row, 2);
    assert!(table.load_b4d0(b"clean.tbl", CLEAN, 0).is_ok());
    assert_eq!(table_word(&table, 0x24), 1);
    assert_eq!(table_word(&table, 0x4428), 0);
    assert_eq!(table_word(&table, 0x662c), 0);
    assert_eq!(table_word(&table, 0x8830), 0);
    assert_eq!(table_word(&table, 0x88d4), stale_link);
    assert_eq!(table_word(&table, row(1, 0x58)), stale_row);
    let after_clean = table.words().to_vec();
    assert!(table.load_b4d0(b"clean.tbl", CLEAN, 0).is_ok());
    assert_eq!(table.words(), after_clean);
}

#[test]
#[ignore = "requires x86 profile loader oracle and original GOG tables"]
fn stock_reload_matches_original() {
    let root = gog_root();
    let hero = fs::read(root.join("hero.tbl")).unwrap();
    let m1 = fs::read(root.join("m1.tbl")).unwrap();
    let m2 = fs::read(root.join("m2.tbl")).unwrap();
    compare_sequence(
        &root,
        &[
            step("hero.tbl", &hero, 0),
            step("m1.tbl", &m1, 0),
            step("m2.tbl", &m2, 0),
            step("m1.tbl", &m1, 0),
            step("hero.tbl", &hero, 0),
        ],
    );
}

#[test]
#[ignore = "requires x86 profile loader oracle and original GOG World3D.dll"]
fn synthetic_reload_matches_original() {
    let mixed = mixed();
    let widths = [115, 116, 127].map(record_type_width);
    let mut files = TempFiles::new();
    for (name, bytes) in [
        ("mixed-bindings.tbl", mixed.as_slice()),
        ("clean.tbl", CLEAN),
        ("split.tbl", SPLIT),
        ("numeric.tbl", NUMERIC),
        ("modifier.tbl", MODIFIER_ORDER),
    ] {
        files.write(name, bytes);
    }
    for (name, bytes) in ["width-115.tbl", "width-116.tbl", "width-127.tbl"]
        .into_iter()
        .zip(&widths)
    {
        files.write(name, bytes);
    }
    for count in [0, 1] {
        compare_sequence(
            &files.directory,
            &[
                step("mixed-bindings.tbl", &mixed, count),
                step("clean.tbl", CLEAN, count),
                step("clean.tbl", CLEAN, count),
                step("split.tbl", SPLIT, count),
                step("numeric.tbl", NUMERIC, count),
                step("modifier.tbl", MODIFIER_ORDER, count),
                step("clean.tbl", CLEAN, count),
            ],
        );
        compare_sequence(
            &files.directory,
            &[
                step("width-115.tbl", &widths[0], count),
                step("width-116.tbl", &widths[1], count),
                step("width-127.tbl", &widths[2], count),
            ],
        );
    }
    compare_sequence(
        &files.directory,
        &[
            step("mixed-bindings.tbl", &mixed, 0),
            step("mixed-bindings.tbl", &mixed, 1),
            step("clean.tbl", CLEAN, 0),
            step("mixed-bindings.tbl", &mixed, 1),
        ],
    );
}

const GENERATED_SOURCE: usize = 2048;
const GENERATED_FILE: usize = 8 + GENERATED_SOURCE;
const GENERATED_REQUEST: usize = 2 * GENERATED_FILE;

fn generated_file() -> impl Strategy<Value = (Vec<u8>, i32)> + Clone {
    use proptest::sample::select;
    let row = (
        select(vec!["KEY", "key", "MOUSE", "JOY"]),
        select(vec!["NULL", "W_1", "LSHIFT", "RMOUSE", "JOY1", "INVALID"]),
        select(vec![
            "NULL",
            "W_1",
            "MOUSE_X",
            "MOUSE_Y",
            "JOY_X",
            "JPOV4_315",
            "INVALID",
        ]),
        select(vec!["0", "1", "2", "4294967297"]),
        select(vec![
            "CICLS_MULTIGUN",
            "CICLS_CAMERA",
            "CICLS_TURRET",
            "INVALID",
        ]),
        select(vec!["MCMD_SELECT", "MCMD_ANGLE_X", "MCMD_STATE", "INVALID"]),
        select(vec!["-0.0", ".5e-38", "1e+", "0.500000029802322387695313"]),
        select(vec!["-1", "0", "2", "MAN_WRAP", "MAN_NOTWRAP", "12x"]),
        any::<bool>(),
    );
    (
        proptest::collection::vec(row, 1..=12),
        -1i32..=2,
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(|(rows, joy, partial, control_eof)| {
            let mut file = Vec::new();
            for (index, (kind, modifier, scan, edge, class, command, gain, option, split)) in
                rows.into_iter().enumerate()
            {
                let gap = if split { "\r\n\t" } else { " " };
                let gain = if partial && index == 1 { "1d2" } else { gain };
                write!(
                    file,
                    "{kind} SCAN_{modifier} SCAN_{scan} {edge} {class}{gap}{command} {gain} 2 {option} .125 7\r\n"
                )
                .unwrap();
            }
            if control_eof {
                file.extend_from_slice(b"\x1a\r\nKEY ignored");
            }
            (file, joy)
        })
}

fn generated_packet((first, reload): ((Vec<u8>, i32), (Vec<u8>, i32))) -> Vec<u8> {
    let mut packet = vec![0; GENERATED_REQUEST + 2 * RESPONSE];
    for (slot, (contents, joystick)) in packet[..GENERATED_REQUEST]
        .chunks_exact_mut(GENERATED_FILE)
        .zip([first, reload])
    {
        assert!(contents.len() <= GENERATED_SOURCE);
        slot[..4].copy_from_slice(&joystick.to_le_bytes());
        slot[4..8].copy_from_slice(&(contents.len() as u32).to_le_bytes());
        slot[8..8 + contents.len()].copy_from_slice(&contents);
    }
    packet
}

fn generated_input(slot: &[u8]) -> (String, &[u8], i32) {
    let joystick = word(slot, 0) as i32;
    let content = &slot[8..8 + word(slot, 4) as usize];
    let digest = fparkan_binary::sha256_hex(&fparkan_binary::sha256(content));
    (format!("case-{}.tbl", &digest[..16]), content, joystick)
}

fn generated_original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let mut files = TempFiles::new();
    let mut requests = Vec::with_capacity(inputs.len() * 2);
    for packet in inputs {
        for (index, slot) in packet[..GENERATED_REQUEST]
            .chunks_exact(GENERATED_FILE)
            .enumerate()
        {
            let (name, content, joystick) = generated_input(slot);
            files.write(&name, content);
            let mut packet = request(&name, joystick);
            if index == 0 {
                packet[7] |= 0x80;
            }
            requests.push(packet);
        }
    }
    let replies = run_oracle(&files.directory, &requests);
    inputs
        .iter()
        .zip(replies.chunks_exact(2))
        .map(|(request, replies)| {
            let mut packet = request.clone();
            for (slot, (status, reply)) in packet[GENERATED_REQUEST..]
                .chunks_exact_mut(RESPONSE)
                .zip(replies)
            {
                assert_eq!(*status, 0);
                slot.copy_from_slice(&reply[REQUEST..]);
            }
            (0, packet)
        })
        .collect()
}

fn generated_rust(packet: &mut [u8]) -> u32 {
    let (request, reply) = packet.split_at_mut(GENERATED_REQUEST);
    let mut table = ManualProfileTable::default();
    for (input, response) in request
        .chunks_exact(GENERATED_FILE)
        .zip(reply.chunks_exact_mut(RESPONSE))
    {
        let (name, content, joystick) = generated_input(input);
        table.load_b4d0(name.as_bytes(), content, joystick).unwrap();
        response[..4].fill(0);
        for (slot, &word) in response[4..].chunks_exact_mut(4).zip(table.words()) {
            slot.copy_from_slice(&word.to_le_bytes());
        }
    }
    0
}

#[test]
#[ignore = "requires x86 profile loader oracle and original GOG World3D.dll"]
fn generated_reload_matches_original() {
    let strategy = (generated_file(), generated_file());
    for seed in [property::seed(0xb4d0), 0, 26, u64::MAX] {
        property::compare(
            "World3D.dll RVA 0xb4d0, load and reload profile",
            seed,
            128,
            strategy.clone(),
            generated_packet,
            generated_original,
            generated_rust,
        );
    }
}
