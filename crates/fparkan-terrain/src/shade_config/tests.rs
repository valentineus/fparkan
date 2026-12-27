use super::*;
use crate::oracle;
use proptest::prelude::*;
use std::cell::Cell;
use std::io::{Cursor, Read};
use std::path::PathBuf;
use std::process::Command;

#[path = "../../../../tools/oracle/property.rs"]
mod property;

const CAPACITY: usize = 4096;
const REQUEST: usize = 16 + CAPACITY;
const RESPONSE: usize = 720;

struct FixtureDirectory(PathBuf);

impl FixtureDirectory {
    fn new(label: &str) -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp");
        std::fs::create_dir_all(&base).unwrap();
        let path = base.join(format!(
            "shade-config-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for FixtureDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.0.join("shade.cfg"));
        let _ = std::fs::remove_dir(self.0.join("init"));
        let _ = std::fs::remove_dir(&self.0);
    }
}

fn descriptors() -> [Descriptor; 36] {
    let mut rows = [Descriptor {
        name: [0; 20],
        kind: 0,
        low: 0,
        high: 0,
        flags: 0,
    }; 36];
    settings::init_descriptors(&mut rows);
    rows
}

fn packet(bytes: &[u8], error: u32, errno: u32, doserrno: u32) -> Vec<u8> {
    assert!(bytes.len() <= CAPACITY);
    let mut p = vec![0; REQUEST + RESPONSE];
    for (i, word) in [bytes.len() as u32, error, errno, doserrno]
        .into_iter()
        .enumerate()
    {
        p[i * 4..i * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
    p[16..16 + bytes.len()].copy_from_slice(bytes);
    p
}

fn run(p: &mut [u8]) -> u32 {
    run_mode(p, false)
}

fn run_mode(p: &mut [u8], global: bool) -> u32 {
    let word = |i: usize| u32::from_le_bytes(p[i * 4..i * 4 + 4].try_into().unwrap());
    let size = word(0) as usize;
    let error = word(1);
    let mut errors = ErrorCells {
        errno: word(2),
        doserrno: word(3),
    };
    let bytes = &p[16..16 + size];
    let mut s = Settings {
        vtable: 0xa5a5a5a5,
        values: [0xa5a5a5a5; 36],
        enabled: [0xa5; 36],
    };
    let closes = Cell::new(0u32);
    let mut events = Vec::new();
    let rows = descriptors();
    let open = |name: &[u8], mode: &[u8]| {
        assert_eq!((name, mode), (b"shade.cfg".as_slice(), b"rt".as_slice()));
        if error == 0 {
            Ok(Cursor::new(bytes))
        } else {
            Err(error)
        }
    };
    let close = |_| {
        closes.set(closes.get() + 1);
        None
    };
    let diagnostic = |event| {
        events.push(match event {
            Diagnostic::UnknownParameter => 3,
            Diagnostic::InvalidValue(i) => {
                if rows[i].kind == 0 {
                    1
                } else {
                    2
                }
            }
        })
    };
    let eax = if global {
        initialize_383d0(&mut s, &mut errors, open, close, diagnostic)
    } else {
        load_38450(0x10072c30, &mut s, &mut errors, open, close, diagnostic)
    };
    let mut reads = 0;
    if error == 0 {
        let mut reader = TextReader::new(Cursor::new(bytes));
        let mut line = [0; 200];
        let mut cells = ErrorCells::default();
        loop {
            reads += 1;
            if !reader.gets(&mut line, &mut cells) {
                break;
            }
        }
    }
    let out = &mut p[REQUEST..];
    out.fill(0);
    out[..4].copy_from_slice(&s.vtable.to_le_bytes());
    for (i, value) in s.values.into_iter().enumerate() {
        out[4 + i * 4..8 + i * 4].copy_from_slice(&value.to_le_bytes());
    }
    out[148..184].copy_from_slice(&s.enabled);
    for (i, value) in [
        errors.errno,
        errors.doserrno,
        1,
        reads,
        closes.get(),
        events.len() as u32,
    ]
    .into_iter()
    .chain(events)
    .enumerate()
    {
        out[184 + i * 4..188 + i * 4].copy_from_slice(&value.to_le_bytes());
    }
    out[716..720].copy_from_slice(&eax.to_le_bytes());
    0
}

fn original(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    original_mode(inputs, false)
}

fn original_mode(inputs: &[Vec<u8>], global: bool) -> Vec<(u32, Vec<u8>)> {
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let exe = std::env::var_os("FPARKAN_TERRAIN_SHADE_CONFIG_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/terrain-shade-config.exe")
        });
    let mut command = Command::new(exe);
    command.arg(root.join("Terrain.dll"));
    let dir = FixtureDirectory::new(if global { "global" } else { "direct" });
    command.current_dir(&dir.0);
    if global {
        command.arg("--global");
    }
    oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn eof_leaves_the_destination_unchanged() {
    let mut reader = TextReader::new(Cursor::new(b""));
    let mut line = [0xa5; 200];
    assert!(!reader.gets(&mut line, &mut ErrorCells::default()));
    assert_eq!(line, [0xa5; 200]);
}

#[test]
fn defaults_and_text_boundaries() {
    let mut s = Settings {
        vtable: 0,
        values: [0; 36],
        enabled: [0; 36],
    };
    let mut errors = ErrorCells::default();
    let mut events = Vec::new();
    assert_eq!(
        load_38450(
            0x1234,
            &mut s,
            &mut errors,
            |_, _| {
                Ok(Cursor::new(
        b"ForceSWFog=F\r\nLightingOn=T\r\nMaxShadowsQty= -12tail\nMicroTexScale=0.03\nunknown=1\nRobotDetail=no\n\x1aForceSWFog=T"
    ))
            },
            |_| None,
            |d| events.push(d)
        ),
        0x1234
    );
    assert_eq!(s.vtable, 0x100656f0);
    assert_eq!(
        (s.values[0], s.values[1], s.values[6], s.values[5]),
        (0, 1, (-12i32) as u32, 0x3cf5c28f)
    );
    assert_eq!(s.values[7], 0x3f800000);
    assert_eq!(
        events,
        [Diagnostic::UnknownParameter, Diagnostic::InvalidValue(7)]
    );
    assert_eq!(errors, ErrorCells::default());
}

#[test]
fn partial_read_and_close_preserve_the_last_error() {
    struct Broken(&'static [u8]);
    impl Read for Broken {
        fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
            if self.0.is_empty() {
                return Err(std::io::Error::from_raw_os_error(5));
            }
            let count = out.len().min(self.0.len());
            out[..count].copy_from_slice(&self.0[..count]);
            self.0 = &self.0[count..];
            Ok(count)
        }
    }
    for (close_error, expected) in [(None, (13, 5)), (Some(32), (13, 32))] {
        let mut s = Settings {
            vtable: 0,
            values: [0; 36],
            enabled: [0; 36],
        };
        let mut errors = ErrorCells {
            errno: 1,
            doserrno: 2,
        };
        load_38450(
            0x1234,
            &mut s,
            &mut errors,
            |_, _| Ok(Broken(b"MaxShadowsQty=9")),
            |_| close_error,
            |_| panic!("unexpected diagnostic"),
        );
        assert_eq!(s.values[6], 9);
        assert_eq!((errors.errno, errors.doserrno), expected);
    }
}

#[test]
#[ignore = "requires GOG Terrain.dll and x86 shade configuration oracle"]
fn real_crt_file_matches_text_reader() {
    let dir = FixtureDirectory::new("real");
    std::fs::create_dir(dir.0.join("init")).unwrap();
    let root = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let exe = std::env::var_os("FPARKAN_TERRAIN_SHADE_CONFIG_ORACLE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/oracle/terrain-shade-config.exe")
        });
    let mut long = b"ForceSWFog=T".to_vec();
    long.extend(std::iter::repeat_n(b'x', 400));
    long.extend_from_slice(b"\r\nLightingOn=F\r\n");
    for data in [
        None,
        Some(b"".as_slice()),
        Some(b"ForceSWFog=F\r\nLightingOn=T\r\n"),
        Some(b"MaxShadowsQty=8\rRobotDetail=2\n"),
        Some(b"ForceSWFog=F\x1aLightingOn=F\r\n"),
        Some(long.as_slice()),
    ] {
        let path = dir.0.join("shade.cfg");
        if let Some(bytes) = data {
            std::fs::write(&path, bytes).unwrap();
        } else if path.exists() {
            std::fs::remove_file(&path).unwrap();
        }
        let mut command = Command::new(&exe);
        command
            .arg(root.join("Terrain.dll"))
            .arg("--real")
            .arg(dir.0.canonicalize().unwrap())
            .current_dir(dir.0.join("init"));
        let mut p = packet(
            data.unwrap_or_default(),
            if data.is_none() { 2 } else { 0 },
            0x1234,
            0x5678,
        );
        let (eax, expected) =
            oracle::standalone_results(command, REQUEST, RESPONSE, &[p.clone()]).remove(0);
        assert_eq!(run(&mut p), eax);
        assert_eq!(p, expected, "file {data:?}");
    }
}

#[test]
#[ignore = "requires GOG Terrain.dll and x86 shade configuration oracle"]
fn fixed_vectors_match_original() {
    let mut inputs = Vec::new();
    for error in [0, 2, 3, 5, 32, 87] {
        for bytes in [
            b"".as_slice(),
            b"ForceSWFog=T\r\nLightingOn=F\n",
            b"MaxShadowsQty= -12tail\nRobotDetail=1.25\nMicroTexScale=.03\n",
            b"RobotDetail=abc\nMaxShadowsQty=+\nUnknown=1\n",
            b"ForceSWFog=t\nForceSWFog= T\nForceSWFog=True\n",
            b" RobotDetail=1\nrobotdetail=2\nRobotDetail=1e-40\n",
            b"ForceSWFog=F\x1aForceSWFog=T\n",
            b"MicroTexScale=1e999\nMicroTexScale=-0\n",
        ] {
            inputs.push(packet(bytes, error, 0x12345678, 0x87654321));
        }
        let mut long = b"ForceSWFog=T".to_vec();
        long.extend(std::iter::repeat_n(b'x', 399));
        long.extend_from_slice(b"\nLightingOn=F\n");
        inputs.push(packet(&long, error, 0, 0));
    }
    for row in descriptors() {
        let name = &row.name[..row.name.iter().position(|&byte| byte == 0).unwrap()];
        for value in [
            b"".as_slice(),
            b"T",
            b"True",
            b"t",
            b" F",
            b"0",
            b"-0",
            b"+",
            b"  42suffix",
            b"-2147483649",
            b"4294967296",
            b".5",
            b"1e-45",
            b"1e39",
            b"1e+",
            b"nan",
            b"inf",
            b"0x12",
            b"1.234567890123456789012345",
        ] {
            let mut bytes = name.to_vec();
            bytes.push(b'=');
            bytes.extend_from_slice(value);
            bytes.push(b'\n');
            inputs.push(packet(&bytes, 0, 0x12345678, 0x87654321));
        }
    }
    for global in [false, true] {
        for (i, (mut p, (eax, expected))) in inputs
            .iter()
            .cloned()
            .zip(original_mode(&inputs, global))
            .enumerate()
        {
            assert_eq!(run_mode(&mut p, global), eax);
            assert_eq!(p, expected, "global {global}, case {i}");
        }
    }
}

#[test]
#[ignore = "requires GOG Terrain.dll and x86 shade configuration oracle"]
fn generated_vectors_match_original() {
    let value = prop_oneof![
        Just("T".to_owned()),
        Just("F".to_owned()),
        Just("  -12tail".to_owned()),
        Just("1e-40".to_owned()),
        Just("1e999".to_owned()),
        Just("".to_owned()),
        Just("0.1234567890123456789".to_owned()),
        any::<i32>().prop_map(|n| n.to_string()),
    ];
    property::compare(
        "Terrain.dll RVA 0x38450 shade.cfg",
        property::seed(0x38450),
        1024,
        (
            prop::collection::vec((0usize..36, value), 0..9),
            any::<u32>(),
            any::<u32>(),
        ),
        |(rows, errno, doserrno)| {
            let desc = descriptors();
            let mut bytes = Vec::new();
            for (i, value) in rows {
                let name = &desc[i].name;
                bytes.extend_from_slice(&name[..name.iter().position(|&b| b == 0).unwrap()]);
                bytes.push(b'=');
                bytes.extend_from_slice(value.as_bytes());
                bytes.extend_from_slice(b"\r\n");
            }
            packet(&bytes, 0, errno, doserrno)
        },
        original,
        run,
    );
}
